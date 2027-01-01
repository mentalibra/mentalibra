//! The events this device can see.

use std::collections::BTreeMap;

use mentalibra_core::{
    busy_block_document_mapper::BusyBlockDocumentMapper,
    busy_block_factory::BusyBlockFactory,
    event::{BusyBlock, SeriesPlan},
    event_document_mapper::EventDocumentMapper,
    event_draft::{
        EventEditProblem, EventEntry, EventProblem, EventVisibility, SeriesChange, SeriesEntries,
    },
    event_entries::EventEntries,
    event_placement::EventPlacement,
    event_rules::EventRules,
    event_symbol_document_mapper::EventSymbolDocumentMapper,
    household::{EventId, MemberId},
    series_plan_document_mapper::SeriesPlanDocumentMapper,
    series_schedule::SeriesSchedule,
    visibility::Visibility,
    week_plan::PlanSymbol,
};
use mentalibra_store::{keys::KeyedArea, save_error::SaveError};
use serde::Serialize;

use crate::{
    area_changes::AreaChanges,
    area_selection::{AreaSelection, VisibleArea},
    open_areas::OpenAreas,
    session::Session,
};

/// How saving a new event ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveEventOutcome {
    Saved,
    /// The event is saved, but the others do not see yet that I am busy.
    /// Saving it once more brings that.
    BlockMissing,
    /// Nothing changed, not even a block. The app PIN opens the private area.
    PrivateAreaLocked,
}

/// How changing an existing event ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ChangeEventOutcome {
    Saved,
    /// It is gone, private and locked by now, or no longer as the page shows
    /// it.
    Missing,
}

/// How editing an event ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum EditEventOutcome {
    Saved,
    Invalid(EventProblem),
    /// It is gone, or no longer as the page shows it.
    Missing,
    /// The page asks for the app PIN and tries again.
    PrivateAreaLocked,
}

/// Keeps every event in the area that belongs to its visibility, and a block
/// in the family area only for those that are to have one.
#[derive(Debug, Clone)]
pub struct HouseholdEvents {
    session: Session,
    area_changes: AreaChanges,
}

impl HouseholdEvents {
    pub const fn new(session: Session, area_changes: AreaChanges) -> Self {
        Self {
            session,
            area_changes,
        }
    }

    /// Saves a new event of mine.
    pub fn save(&self, entry: &EventEntry, me: MemberId) -> Result<SaveEventOutcome, SaveError> {
        let event_id = entry.event.event_id;
        let area = area_of(entry.visibility);
        let is_saved = self.area_changes.save_new_all(
            |open| place(AreaSelection::list(open), area, entry, me),
            |saved| EventDocumentMapper::find(saved, event_id, area).is_some(),
        )?;
        if !is_saved {
            return Ok(SaveEventOutcome::PrivateAreaLocked);
        }
        let wanted = BusyBlockFactory::create(entry, me);
        Ok(if wanted.is_none_or(|block| self.has_block(&block)) {
            SaveEventOutcome::Saved
        } else {
            SaveEventOutcome::BlockMissing
        })
    }

    /// Finds an event and saves what `change` makes of it, in the area it is
    /// in. It is missing if it is no longer in the area the page showed.
    pub fn change(
        &self,
        event_id: EventId,
        area: Visibility,
        me: MemberId,
        change: impl FnOnce(SeriesEntries) -> SeriesChange,
    ) -> Result<ChangeEventOutcome, SaveError> {
        let change = |entries: SeriesEntries| {
            if EventRules::is_own(&entries.section) {
                Ok(change(entries))
            } else {
                Err(EventEditProblem::OutOfDate)
            }
        };
        let outcome = self.change_series(event_id, area, me, change)?;
        Ok(if outcome == EditEventOutcome::Saved {
            ChangeEventOutcome::Saved
        } else {
            ChangeEventOutcome::Missing
        })
    }

    /// Changes an event together with what belongs to the same series, all of
    /// it in the area the page showed, and in one step.
    pub fn change_series(
        &self,
        event_id: EventId,
        area: Visibility,
        me: MemberId,
        change: impl FnOnce(SeriesEntries) -> Result<SeriesChange, EventEditProblem>,
    ) -> Result<EditEventOutcome, SaveError> {
        self.save_change(event_id, &[area], |areas, entries| {
            if area_of(entries.section.visibility) != area {
                return Err(EventEditProblem::OutOfDate);
            }
            let changed = change(entries)?;
            let is_here = |entry: &EventEntry| area_of(entry.visibility) == area;
            if !changed.entries.iter().all(is_here) {
                return Err(EventEditProblem::OutOfDate);
            }
            place_series(areas, area, &changed, me).ok_or(EventEditProblem::OutOfDate)
        })
    }

    /// Saves what `change` makes of an event, also if that belongs into the
    /// other area. `visibilities` are those before and after. An event that
    /// changes the area leaves its series.
    pub fn edit(
        &self,
        event_id: EventId,
        visibilities: [EventVisibility; 2],
        me: MemberId,
        change: impl FnOnce(&SeriesEntries) -> Result<(EventEntry, SeriesPlan), EventEditProblem>,
    ) -> Result<EditEventOutcome, SaveError> {
        self.save_change(event_id, &visibilities.map(area_of), |areas, entries| {
            let area = area_of(entries.section.visibility);
            let (section, plan) = change(&entries)?;
            let steps = if area == area_of(section.visibility) {
                let entries = vec![section];
                place_series(areas, area, &SeriesChange { entries, plan }, me)
            } else {
                let is_first = plan.event_id == section.event.event_id;
                let left = is_first.then_some(entries.further_sections);
                let left = left.into_iter().flatten();
                let entries = left.map(|later| SeriesSchedule::detach(&later, &plan));
                let entries = entries.collect();
                let section = SeriesSchedule::detach(&section, &plan);
                let left = SeriesChange { entries, plan };
                write_series(areas, area, &left).and_then(|areas| place(areas, area, &section, me))
            };
            steps.ok_or(EventEditProblem::OutOfDate)
        })
    }

    /// Finds an event with its series, and saves the areas that `change`
    /// lists.
    ///
    /// Nothing can change the event in between. All of it is saved before
    /// anything else happens, even if the private area is locked meanwhile.
    fn save_change(
        &self,
        event_id: EventId,
        needed: &[Visibility],
        change: impl FnOnce(Vec<VisibleArea>, SeriesEntries) -> Result<Vec<KeyedArea>, EventEditProblem>,
    ) -> Result<EditEventOutcome, SaveError> {
        let mut refused = EditEventOutcome::Missing;
        let is_saved = self.area_changes.save_and_commit_all(|open| {
            let areas = AreaSelection::list(open);
            if needed.contains(&Visibility::Private) && !OpenAreas::has_private(&areas) {
                refused = EditEventOutcome::PrivateAreaLocked;
                return None;
            }
            // What an earlier move left behind is not what the page showed.
            let (areas, mut steps) = OpenAreas::finish_moves(areas, EventPlacement::finish);
            let entries = find_series(&areas, event_id)?;
            match change(areas, entries) {
                Ok(changed) => steps.extend(changed),
                Err(EventEditProblem::OutOfDate) => return None,
                Err(EventEditProblem::Invalid(problem)) => {
                    refused = EditEventOutcome::Invalid(problem);
                    return None;
                }
            }
            Some(steps)
        })?;
        Ok(if is_saved {
            EditEventOutcome::Saved
        } else {
            refused
        })
    }

    /// Removes old copies of moved events, and blocks that no event of mine
    /// has any more. Waits until the private area is open.
    pub fn finish_moves(&self) -> Result<(), SaveError> {
        self.area_changes.save_and_commit_all(|open| {
            let areas = AreaSelection::list(open);
            let (_, steps) = OpenAreas::finish_moves(areas, EventPlacement::finish);
            (!steps.is_empty()).then_some(steps)
        })?;
        Ok(())
    }

    /// Every event of the family area and the open private one.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn list(&self) -> Vec<EventEntry> {
        Self::list_from(&AreaSelection::list(self.session.read_open_household()))
    }

    /// The pictures of shared events.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn list_symbols(&self) -> BTreeMap<EventId, PlanSymbol> {
        let family = self.session.read_open_household().into_family_area();
        EventSymbolDocumentMapper::list(&family.document)
    }

    /// Gives a shared event another picture, or none. Also one of a calendar
    /// somebody has subscribed to: the picture stays in the household.
    pub fn set_symbol(
        &self,
        event_id: EventId,
        symbol: Option<&PlanSymbol>,
    ) -> Result<ChangeEventOutcome, SaveError> {
        let is_saved = self.area_changes.save_and_commit(|open| {
            let mut family = open.into_family_area();
            EventDocumentMapper::find(&family.document, event_id, Visibility::Shared)?;
            family.document = EventSymbolDocumentMapper::write(family.document, event_id, symbol);
            Some(family)
        })?;
        Ok(if is_saved {
            ChangeEventOutcome::Saved
        } else {
            ChangeEventOutcome::Missing
        })
    }

    /// Every event of these areas once, on the days that its series leaves it.
    /// Only for showing: what is saved comes from [`Self::change_series`].
    pub fn list_from(areas: &[VisibleArea]) -> Vec<EventEntry> {
        let entries = areas.iter().flat_map(|VisibleArea { area, visibility }| {
            let entries = EventDocumentMapper::list(&area.document, *visibility);
            let series = entries.iter().map(|entry| &entry.event);
            let series = series.filter(|event| event.recurrence.is_some());
            let series = series.map(SeriesSchedule::find_first);
            // A plan counts only in its own area. Other members can write any
            // identifier into the family area.
            let plans = SeriesPlanDocumentMapper::read_all(&area.document, series);
            SeriesSchedule::resolve_all(entries, &plans)
        });
        EventEntries::remove_duplicates(entries.collect())
    }

    /// Of all members, mine included.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn list_busy_blocks(&self) -> Vec<BusyBlock> {
        let family = self.session.read_open_household().into_family_area();
        BusyBlockDocumentMapper::list(&family.document)
    }

    fn has_block(&self, block: &BusyBlock) -> bool {
        // The app may have been locked meanwhile. The family area stays open.
        let open = self.session.read_syncable_household();
        open.is_some_and(|open| {
            let family = open.into_family_area().document;
            BusyBlockDocumentMapper::list(&family).contains(block)
        })
    }
}

const fn area_of(visibility: EventVisibility) -> Visibility {
    match visibility {
        EventVisibility::Shared => Visibility::Shared,
        EventVisibility::BusyOnly | EventVisibility::Private => Visibility::Private,
    }
}

/// The event as it is stored, with everything in the same area that belongs to
/// its series.
fn find_series(areas: &[VisibleArea], event_id: EventId) -> Option<SeriesEntries> {
    let stored = areas.iter().flat_map(|VisibleArea { area, visibility }| {
        EventDocumentMapper::list(&area.document, *visibility)
    });
    let mut entries = EventEntries::remove_duplicates(stored.collect());
    let section = EventEntries::find(entries.clone(), event_id)?;
    let area = area_of(section.visibility);
    let VisibleArea { area: keyed, .. } = areas.iter().find(|open| open.visibility == area)?;
    let first = SeriesSchedule::find_first(&section.event);
    let plan = SeriesPlanDocumentMapper::read(&keyed.document, first);
    entries.retain(|entry| area_of(entry.visibility) == area);
    let is_day = |entry: &EventEntry| {
        let link = entry.event.series;
        link.is_some_and(|link| link.event_id == first)
    };
    let goes_on = |entry: &EventEntry| {
        let link = entry.event.continues;
        link.is_some_and(|link| link.event_id == first)
    };
    Some(SeriesEntries {
        plan,
        further_sections: entries.iter().filter(|it| goes_on(it)).cloned().collect(),
        changed_days: entries.into_iter().filter(is_day).collect(),
        section,
    })
}

/// The areas to save, in this order, so that the event and its block end up
/// where they belong. `None` while the area is closed.
fn place(
    areas: Vec<VisibleArea>,
    from: Visibility,
    entry: &EventEntry,
    me: MemberId,
) -> Option<Vec<KeyedArea>> {
    let to = area_of(entry.visibility);
    let block = BusyBlockFactory::create(entry, me);
    if from == to {
        return place_all(areas, to, &[(entry.clone(), block)]);
    }
    let areas = OpenAreas::from_list(areas)?;
    let steps = match to {
        Visibility::Shared => EventPlacement::to_family(&areas.documents, entry),
        Visibility::Private => EventPlacement::to_private(&areas.documents, entry, block.as_ref()),
    };
    Some(areas.with_keys(steps))
}

/// The areas with the plan and these events of a series. Not their blocks.
fn write_series(
    mut areas: Vec<VisibleArea>,
    area: Visibility,
    SeriesChange { entries, plan }: &SeriesChange,
) -> Option<Vec<VisibleArea>> {
    let open = areas.iter_mut().find(|open| open.visibility == area)?;
    let document = open.area.document.clone();
    let document = SeriesPlanDocumentMapper::write(document, plan);
    let entries = entries.iter().map(|entry| with_plan(entry, plan));
    open.area.document = entries.fold(document, |document, entry| {
        EventDocumentMapper::write(document, &entry)
    });
    Some(areas)
}

/// The first event of a series keeps the excluded days of all of them.
fn with_plan(entry: &EventEntry, plan: &SeriesPlan) -> EventEntry {
    let mut entry = entry.clone();
    if entry.event.event_id == plan.event_id {
        entry.event.excluded_days.clone_from(&plan.excluded_days);
    }
    entry
}

/// The areas to save so that all of the change is in this one, and each event
/// that needs a block has one with the days that the plan leaves it.
fn place_series(
    mut areas: Vec<VisibleArea>,
    area: Visibility,
    change: &SeriesChange,
    me: MemberId,
) -> Option<Vec<KeyedArea>> {
    let SeriesChange { entries, plan } = change;
    let open = areas.iter_mut().find(|open| open.visibility == area)?;
    open.area.document = SeriesPlanDocumentMapper::write(open.area.document.clone(), plan);
    let with_block = |entry| {
        let resolved = SeriesSchedule::resolve(entry, plan);
        let block = resolved.and_then(|resolved| BusyBlockFactory::create(&resolved, me));
        (with_plan(entry, plan), block)
    };
    place_all(
        areas,
        area,
        &entries.iter().map(with_block).collect::<Vec<_>>(),
    )
}

/// The same for several events that stay in their area, each with its block.
fn place_all(
    areas: Vec<VisibleArea>,
    area: Visibility,
    entries: &[(EventEntry, Option<BusyBlock>)],
) -> Option<Vec<KeyedArea>> {
    if area == Visibility::Shared {
        let KeyedArea { document, key } = AreaSelection::choose(areas, area)?;
        let document = entries.iter().fold(document, |document, (entry, _)| {
            EventDocumentMapper::write(document, entry)
        });
        return Some(vec![KeyedArea { document, key }]);
    }
    let areas = OpenAreas::from_list(areas)?;
    let entries = entries.iter().map(|(entry, block)| (entry, block.as_ref()));
    let entries: Vec<_> = entries.collect();
    Some(areas.with_keys(EventPlacement::keep_private(&areas.documents, &entries)))
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, fs, path::PathBuf};

    use jiff::civil::date;
    use mentalibra_core::{
        event::{BusyReason, Event, EventSource, EventTime},
        household::{AreaId, BusyId, Timestamp},
    };
    use mentalibra_store::{area_store::AreaStore, household_file_provider::HouseholdFileProvider};

    use super::*;
    use crate::{setup_interactors::test_data::*, sync_notices::SyncNotices};

    use EventVisibility::{BusyOnly, Private, Shared};

    const ME: MemberId = MemberId::from_bytes([2; 16]);
    const EVENT: EventId = EventId::from_bytes([7; 16]);

    struct Fixture {
        device: TestDevice,
        session: Session,
        events: HouseholdEvents,
    }

    /// A founded household, open in the session.
    fn founded() -> Fixture {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        let areas = AreaStore::new(HouseholdFileProvider::new(device.folder.path()));
        let notices = SyncNotices::default();
        let changes = AreaChanges::new(session.clone(), areas, unheard_queue(), notices);
        Fixture {
            events: HouseholdEvents::new(session.clone(), changes),
            device,
            session,
        }
    }

    fn entry(visibility: EventVisibility, block: u8) -> EventEntry {
        EventEntry {
            event: Event {
                event_id: EVENT,
                source: EventSource::Mentalibra,
                title: "Judo".into(),
                place: None,
                time: EventTime::AllDay {
                    first_day: date(2027, 1, 5),
                    last_day: date(2027, 1, 5),
                },
                recurrence: None,
                excluded_days: BTreeSet::new(),
                series: None,
                continues: None,
                person_ids: BTreeSet::new(),
                busy_id: (visibility == BusyOnly).then_some(BusyId::from_bytes([block; 16])),
                busy_reason: BusyReason::BusyOnly,
                created_at: Timestamp { unix_millis: 1 },
                trashed_at: None,
            },
            visibility,
        }
    }

    impl Fixture {
        fn family(&self) -> AreaId {
            self.session.read_locked_keyring().family_key.area_id
        }

        fn private(&self) -> AreaId {
            let keyring = self.session.read_locked_keyring();
            keyring.personal_key_wrapped.area_id
        }

        fn file(&self, area_id: AreaId) -> PathBuf {
            let areas = self.device.folder.path().join("areas");
            areas.join(format!("{area_id}.area"))
        }

        /// Runs `action` while the file of the area cannot be replaced.
        fn while_unwritable<T>(&self, area_id: AreaId, action: impl FnOnce() -> T) -> T {
            let (file, aside) = (self.file(area_id), self.device.folder.path().join("aside"));
            fs::rename(&file, &aside).unwrap();
            fs::create_dir_all(file.join("in the way")).unwrap();
            let result = action();
            fs::remove_dir_all(&file).unwrap();
            fs::rename(&aside, &file).unwrap();
            result
        }

        fn edit(
            &self,
            from: EventVisibility,
            to: &EventEntry,
        ) -> Result<EditEventOutcome, SaveError> {
            let visibilities = [from, to.visibility];
            self.events.edit(EVENT, visibilities, ME, |entries| {
                Ok((to.clone(), entries.plan.clone()))
            })
        }

        fn list_block_ids(&self) -> Vec<BusyId> {
            let blocks = self.events.list_busy_blocks().into_iter();
            blocks.map(|block| block.busy_id).collect()
        }

        fn assert_saved(&self, entry: &EventEntry) {
            assert_eq!(self.events.list(), std::slice::from_ref(entry));
            let expected: Vec<_> = entry.event.busy_id.into_iter().collect();
            assert_eq!(self.list_block_ids(), expected);
            assert!(
                self.events
                    .list_busy_blocks()
                    .iter()
                    .all(|block| block.member_id == ME)
            );
        }
    }

    #[test]
    fn a_private_event_never_touches_the_family_area() {
        let fixture = founded();
        let family = fixture.file(fixture.family());
        let before = fs::read(&family).unwrap();
        let entry = entry(Private, 0);
        let saved = fixture.events.save(&entry, ME).unwrap();
        assert_eq!(saved, SaveEventOutcome::Saved);
        assert_eq!(fs::read(&family).unwrap(), before);
        fixture.assert_saved(&entry);
    }

    #[test]
    fn a_block_that_could_not_be_saved_is_reported_and_comes_with_the_next_edit() {
        let fixture = founded();
        let event = entry(BusyOnly, 5);
        let saved = fixture.while_unwritable(fixture.family(), || fixture.events.save(&event, ME));
        assert_eq!(saved.unwrap(), SaveEventOutcome::BlockMissing);
        assert_eq!(fixture.events.list(), std::slice::from_ref(&event));
        assert_eq!(fixture.list_block_ids(), []);
        // Nothing brings it back on its own.
        fixture.events.finish_moves().unwrap();
        assert_eq!(fixture.list_block_ids(), []);
        fixture.edit(BusyOnly, &event).unwrap();
        fixture.assert_saved(&event);
    }

    #[test]
    fn an_event_that_cannot_be_saved_leaves_no_block() {
        let fixture = founded();
        let event = entry(BusyOnly, 5);
        let failed =
            fixture.while_unwritable(fixture.private(), || fixture.events.save(&event, ME));
        assert!(failed.is_err());
        assert_eq!(fixture.events.list(), []);
        assert_eq!(fixture.list_block_ids(), []);
        assert_eq!(
            fixture.events.save(&event, ME).unwrap(),
            SaveEventOutcome::Saved
        );
        fixture.assert_saved(&event);
    }

    #[test]
    fn an_edit_that_was_cut_short_is_finished_by_trying_again_or_later() {
        for from in [Shared, BusyOnly] {
            for to in [Shared, BusyOnly, Private] {
                if from == to {
                    continue;
                }
                for tries_again in [true, false] {
                    let fixture = founded();
                    fixture.events.save(&entry(from, 5), ME).unwrap();
                    let new = entry(to, 6);
                    let failed =
                        fixture.while_unwritable(fixture.family(), || fixture.edit(from, &new));
                    assert!(failed.is_err());
                    // Nothing more is seen of it than before or after.
                    assert_eq!(fixture.events.list().len(), 1);
                    if tries_again {
                        let saved = fixture.edit(from, &new).unwrap();
                        assert_eq!(saved, EditEventOutcome::Saved);
                        fixture.assert_saved(&new);
                    } else {
                        fixture.events.finish_moves().unwrap();
                        let known = fixture.events.list()[0].event.busy_id;
                        assert!(fixture.list_block_ids().iter().all(|id| Some(*id) == known));
                    }
                }
            }
        }
    }

    #[test]
    fn a_shared_event_can_be_changed_while_the_private_area_is_closed() {
        let fixture = founded();
        fixture.session.forget_private_area();
        let event = entry(Shared, 0);
        fixture.events.save(&event, ME).unwrap();
        let renamed = EventEntry {
            event: Event {
                title: "Karate".into(),
                ..event.event.clone()
            },
            ..event
        };
        assert_eq!(
            fixture.edit(Shared, &renamed).unwrap(),
            EditEventOutcome::Saved
        );
        fixture.assert_saved(&renamed);
        let area = |area| {
            let change = |SeriesEntries { section, plan, .. }| SeriesChange {
                entries: vec![section],
                plan,
            };
            fixture.events.change(EVENT, area, ME, change).unwrap()
        };
        assert_eq!(area(Visibility::Shared), ChangeEventOutcome::Saved);
        // A tap on a private one does not reach it.
        assert_eq!(area(Visibility::Private), ChangeEventOutcome::Missing);
    }

    #[test]
    fn a_refused_edit_saves_nothing() {
        let fixture = founded();
        let event = entry(BusyOnly, 5);
        fixture.events.save(&event, ME).unwrap();
        let before = fs::read(fixture.file(fixture.private())).unwrap();
        for (problem, expected) in [
            (EventEditProblem::OutOfDate, EditEventOutcome::Missing),
            (
                EventEditProblem::Invalid(EventProblem::TitleMissing),
                EditEventOutcome::Invalid(EventProblem::TitleMissing),
            ),
        ] {
            let refused = fixture
                .events
                .edit(EVENT, [BusyOnly, Private], ME, |_| Err(problem));
            assert_eq!(refused.unwrap(), expected);
        }
        assert_eq!(fs::read(fixture.file(fixture.private())).unwrap(), before);
        fixture.assert_saved(&event);
    }
}
