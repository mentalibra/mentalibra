//! Keeping an event, and the block that stands for it, in the right areas.

use std::collections::BTreeSet;

use automerge::{ROOT, ReadDoc, transaction::Transactable};

use crate::{
    area_schema as schema,
    busy_block_document_mapper::BusyBlockDocumentMapper,
    document_fields::{commit, values},
    entry_fields::EntryFields,
    event::BusyBlock,
    event_document_mapper::EventDocumentMapper,
    event_draft::EventEntry,
    event_symbol_document_mapper::EventSymbolDocumentMapper,
    household::{AreaDocument, BusyId, EventId},
    task_move::MovedAreas,
    visibility::Visibility,
};

/// Lists what is to be saved, in which order, so that an event is in one area
/// and has a block only while others are to know that somebody is busy.
///
/// The two areas are two files, and saving can stop between them. So the
/// event is saved first: a missing block comes back when the event is saved
/// again, but a block without an event would stay forever. What is still to
/// be removed is written into the private area, which no other member can
/// change.
#[derive(Debug)]
pub struct EventPlacement;

impl EventPlacement {
    /// Saves events that are and stay only in the private area, in one step
    /// and each with its block.
    pub fn keep_private(
        areas: &MovedAreas,
        entries: &[(&EventEntry, Option<&BusyBlock>)],
    ) -> Vec<AreaDocument> {
        let MovedAreas {
            mut family,
            mut private,
        } = areas.clone();
        for (entry, block) in entries {
            private = write_private(private, entry);
            family = write_block(family, *block);
        }
        finish_after(areas, private, family)
    }

    /// Moves an event from the family area into the private one, with
    /// everything that is stored about it, and brings it up to date there.
    pub fn to_private(
        areas: &MovedAreas,
        entry: &EventEntry,
        block: Option<&BusyBlock>,
    ) -> Vec<AreaDocument> {
        let MovedAreas {
            mut family,
            private,
        } = areas.clone();
        let event_id = entry.event.event_id;
        let prefix = schema::event_prefix(event_id);
        let mut private = forget(private, event_id);
        let mut fields = EntryFields::read(&family.document, &prefix);
        // In the family area these could come from anybody.
        fields.retain(|field, _| !is_only_private(field));
        fields.insert(
            schema::MOVED_FROM.into(),
            join(&find_origins(&family, event_id)).into(),
        );
        let fields = fields
            .into_iter()
            .map(|(field, value)| (field, Some(value)));
        EntryFields::write(&mut private.document, &prefix, fields);
        EntryFields::remove(&mut family.document, &prefix);
        // A picture would still say what kind of event it is.
        let family = EventSymbolDocumentMapper::write(family, event_id, None);
        finish_after(
            areas,
            write_private(private, entry),
            write_block(family, block),
        )
    }

    /// The same the other way round. The family gets only what this app knows
    /// and showed: its area keeps everything that ever was in it.
    ///
    /// The private area is saved first: it says where the event went.
    pub fn to_family(areas: &MovedAreas, entry: &EventEntry) -> Vec<AreaDocument> {
        let MovedAreas {
            mut family,
            mut private,
        } = areas.clone();
        let event_id = entry.event.event_id;
        let prefix = schema::event_prefix(event_id);
        EntryFields::remove(&mut family.document, &prefix);
        // The family does not know the series. Its identifier would tell which
        // blocks belong to it.
        let mut entry = entry.clone();
        entry.event.series = None;
        let family = EventDocumentMapper::write(family, &entry);
        let mark = join(&find_origins(&family, event_id));
        let mark = [(schema::MOVED_TO.into(), Some(mark.into()))];
        EntryFields::write(&mut private.document, &prefix, mark);
        finish_after(areas, private, family)
    }

    /// The areas without what earlier steps left behind: the old copy of an
    /// event whose new one has arrived, and blocks that no event has any more.
    /// Leaves out an area that stays as it is.
    ///
    /// Never adds a block that is missing: this device may not know yet what
    /// another one of mine did.
    pub fn finish(areas: &MovedAreas) -> Vec<AreaDocument> {
        let mut finished = areas.clone();
        for id in EntryFields::list_ids(&areas.private.document, schema::EVENT) {
            if let Some(event_id) = EventId::parse(&id) {
                finished = finish_event(finished, event_id);
            }
        }
        let MovedAreas { family, private } = finished;
        let mut changed = Vec::new();
        if has_changed(&areas.private, &private) {
            changed.push(commit(private));
        }
        if has_changed(&areas.family, &family) {
            changed.push(commit(family));
        }
        changed
    }
}

/// Lists the areas to save, after what is left behind was removed. The private
/// area comes first, and once more if the event has left it.
fn finish_after(
    before: &MovedAreas,
    private: AreaDocument,
    family: AreaDocument,
) -> Vec<AreaDocument> {
    // Each is saved on its own, and may be synced before the next one is.
    let private = commit(private);
    let mut is_family_new = has_changed(&before.family, &family);
    let mut areas = MovedAreas {
        family: commit(family),
        private: private.clone(),
    };
    let mut last_step = None;
    for area in EventPlacement::finish(&areas) {
        if area.area_id == private.area_id {
            last_step = Some(area);
        } else {
            is_family_new = true;
            areas.family = area;
        }
    }
    let family = is_family_new.then_some(areas.family);
    [private]
        .into_iter()
        .chain(family)
        .chain(last_step)
        .collect()
}

fn finish_event(areas: MovedAreas, event_id: EventId) -> MovedAreas {
    let MovedAreas {
        mut family,
        mut private,
    } = areas;
    let prefix = schema::event_prefix(event_id);
    let named_blocks = find_blocks(&private, event_id);
    let moved_from = find_marks(&private, event_id, schema::MOVED_FROM);
    let moved_to = find_marks(&private, event_id, schema::MOVED_TO);
    // Another own device may have made it private again since.
    let is_old = find_arrived(&family, event_id)
        .is_some_and(|arrived| moved_to.contains(&arrived) && !moved_from.contains(&arrived));
    if is_old {
        private = forget(private, event_id);
    }
    let current = EventDocumentMapper::find(&private, event_id, Visibility::Private);
    if current.is_some() {
        let origins = find_origins(&family, event_id);
        // Without any, it is what somebody changed while it was moved. One
        // that is not known was shared again by another own device.
        if origins.is_subset(&moved_from) {
            EntryFields::remove(&mut family.document, &prefix);
        }
    }
    let wanted = current
        .filter(|entry| entry.event.trashed_at.is_none())
        .and_then(|entry| entry.event.busy_id);
    for busy_id in named_blocks {
        if Some(busy_id) != wanted {
            family = BusyBlockDocumentMapper::remove(family, busy_id);
        }
    }
    MovedAreas { family, private }
}

fn write_block(family: AreaDocument, block: Option<&BusyBlock>) -> AreaDocument {
    match block {
        Some(block) => BusyBlockDocumentMapper::write(family, block),
        None => family,
    }
}

/// Also notes which blocks the event had. One of them can still arrive from
/// another own device.
fn write_private(private: AreaDocument, entry: &EventEntry) -> AreaDocument {
    let event = &entry.event;
    let mut former = find_blocks(&private, event.event_id);
    former.retain(|busy_id| Some(*busy_id) != event.busy_id);
    let mut private = note_blocks(private, event.event_id, &former);
    let prefix = schema::event_prefix(event.event_id);
    let mut fields = EntryFields::read(&private.document, &prefix);
    if let Some(stored) = EventDocumentMapper::find(&private, event.event_id, Visibility::Private) {
        // Whoever changes it here wants to keep it here, even if it was on its
        // way to the family. Another own device may be removing it just now.
        // So all of it is written anew and stays as a whole.
        if stored != *entry && fields.remove(schema::MOVED_TO).is_some() {
            let gone = (schema::MOVED_TO.to_owned(), None);
            let kept = fields.into_iter();
            let kept = kept.map(|(field, value)| (field, Some(value)));
            EntryFields::write(&mut private.document, &prefix, kept.chain([gone]));
        }
        // Whoever changes the time says once more who may know of it: another
        // own device may let others see the old one at the same time.
        let old = (&stored.event.time, &stored.event.recurrence);
        if old != (&event.time, &event.recurrence) {
            let gone = (schema::VISIBILITY.to_owned(), None);
            EntryFields::write(&mut private.document, &prefix, [gone]);
        }
    }
    EventDocumentMapper::write(private, entry)
}

/// The private area without the event. Only the blocks it had stay noted.
fn forget(private: AreaDocument, event_id: EventId) -> AreaDocument {
    let blocks = find_blocks(&private, event_id);
    let mut private = note_blocks(private, event_id, &blocks);
    let prefix = schema::event_prefix(event_id);
    let fields = EntryFields::read(&private.document, &prefix).into_keys();
    let gone = fields.filter(|field| !field.starts_with(schema::FORMER_BUSY));
    EntryFields::write(
        &mut private.document,
        &prefix,
        gone.map(|field| (field, None)),
    );
    private
}

fn note_blocks(
    mut private: AreaDocument,
    event_id: EventId,
    blocks: &BTreeSet<BusyId>,
) -> AreaDocument {
    let prefix = schema::event_prefix(event_id);
    let stored = EntryFields::read(&private.document, &prefix);
    let marks = blocks
        .iter()
        .map(|busy_id| format!("{}{busy_id}", schema::FORMER_BUSY))
        .filter(|field| !stored.contains_key(field))
        .map(|field| (field, Some(true.into())));
    EntryFields::write(&mut private.document, &prefix, marks);
    private
}

/// Every block the event has or had, also those of another own device that
/// lost against this one.
fn find_blocks(private: &AreaDocument, event_id: EventId) -> BTreeSet<BusyId> {
    let fields = EntryFields::read(&private.document, &schema::event_prefix(event_id));
    let former = fields
        .keys()
        .filter_map(|field| BusyId::parse(field.strip_prefix(schema::FORMER_BUSY)?));
    let key = format!("{}{}", schema::event_prefix(event_id), schema::BUSY_ID);
    let current = values(&private.document, &ROOT, &key)
        .filter_map(|(value, _)| BusyId::parse(&value.into_string().ok()?));
    former.chain(current).collect()
}

/// Whether a member may not write the field into the family area.
fn is_only_private(field: &str) -> bool {
    let marks = [schema::MOVED_FROM, schema::MOVED_TO];
    marks.contains(&field)
        || [schema::BUSY_ID, schema::VISIBILITY, schema::BUSY_REASON].contains(&field)
        || field.starts_with(schema::FORMER_BUSY)
}

/// Names the times the event was put into the family area. Such a name is
/// never used again. Several only if own devices moved it at the same time.
fn find_origins(family: &AreaDocument, event_id: EventId) -> BTreeSet<String> {
    let key = created_at_key(event_id);
    values(&family.document, &ROOT, &key)
        .map(|(_, name)| name.to_string())
        .collect()
}

/// The same, but only what the family really sees. Another member may have
/// made it unreadable, have put another one in front of it, or have deleted
/// the one that was there before.
fn find_arrived(family: &AreaDocument, event_id: EventId) -> Option<String> {
    EventDocumentMapper::find(family, event_id, Visibility::Shared)
        .filter(|entry| entry.event.trashed_at.is_none())?;
    let shown = family.document.get(ROOT, created_at_key(event_id));
    let (_, name) = shown.ok()??;
    Some(name.to_string())
}

fn created_at_key(event_id: EventId) -> String {
    format!("{}{}", schema::event_prefix(event_id), schema::CREATED_AT)
}

/// Those of all own devices.
fn find_marks(private: &AreaDocument, event_id: EventId, mark: &str) -> BTreeSet<String> {
    let key = format!("{}{mark}", schema::event_prefix(event_id));
    values(&private.document, &ROOT, &key)
        .filter_map(|(value, _)| value.into_string().ok())
        .flat_map(|names| names.split(' ').map(str::to_owned).collect::<Vec<_>>())
        .collect()
}

fn join(names: &BTreeSet<String>) -> String {
    names
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(" ")
}

fn has_changed(before: &AreaDocument, after: &AreaDocument) -> bool {
    before.document.pending_ops() != after.document.pending_ops()
}

#[cfg(test)]
mod tests {
    use automerge::{AutoCommit, ScalarValue};
    use jiff::civil::date;

    use super::*;
    use crate::{
        busy_block_factory::BusyBlockFactory,
        event::{Event, test_data::*},
        event_draft::EventVisibility,
        household::{AreaId, MemberId, Timestamp},
        series_update::SeriesUpdate,
        week_plan::PlanSymbol,
    };

    use EventVisibility::{BusyOnly, Private, Shared};

    const ME: MemberId = MemberId::from_bytes([2; 16]);

    fn block_id(number: u8) -> BusyId {
        BusyId::from_bytes([number; 16])
    }

    /// With a block of that number if it is to have one.
    fn entry(visibility: EventVisibility, block: u8) -> EventEntry {
        EventEntry {
            event: Event {
                busy_id: (visibility == BusyOnly).then_some(block_id(block)),
                series: None,
                ..full_event()
            },
            visibility,
        }
    }

    fn titled(title: &str, entry: EventEntry) -> EventEntry {
        EventEntry {
            event: Event {
                title: title.into(),
                ..entry.event
            },
            ..entry
        }
    }

    fn trashed(entry: EventEntry) -> EventEntry {
        EventEntry {
            event: Event {
                trashed_at: Some(Timestamp { unix_millis: 9 }),
                ..entry.event
            },
            ..entry
        }
    }

    fn list_steps(areas: &MovedAreas, entry: &EventEntry) -> Vec<AreaDocument> {
        let id = entry.event.event_id;
        let block = BusyBlockFactory::create(entry, ME);
        let is_shared = EventDocumentMapper::find(&areas.family, id, Visibility::Shared).is_some();
        match (is_shared, entry.visibility) {
            (true, Shared) => vec![EventDocumentMapper::write(areas.family.clone(), entry)],
            (false, Shared) => EventPlacement::to_family(areas, entry),
            (true, _) => EventPlacement::to_private(areas, entry, block.as_ref()),
            (false, _) => EventPlacement::keep_private(areas, &[(entry, block.as_ref())]),
        }
    }

    /// The areas after the steps were saved.
    fn after(areas: &MovedAreas, steps: Vec<AreaDocument>) -> MovedAreas {
        let mut areas = areas.clone();
        for area in steps {
            areas.replace(area);
        }
        areas.family.document.commit();
        areas.private.document.commit();
        areas
    }

    fn place(areas: &MovedAreas, entry: &EventEntry) -> MovedAreas {
        after(areas, list_steps(areas, entry))
    }

    fn finish(areas: &MovedAreas) -> MovedAreas {
        let finished = after(areas, EventPlacement::finish(areas));
        assert!(EventPlacement::finish(&finished).is_empty());
        finished
    }

    /// Starts with the event there.
    fn areas(entry: &EventEntry) -> MovedAreas {
        let area = |number| AreaDocument {
            area_id: AreaId::from_bytes([number; 16]),
            document: AutoCommit::new(),
        };
        let areas = MovedAreas {
            family: area(1),
            private: area(2),
        };
        if entry.visibility == Shared {
            let family = EventDocumentMapper::write(areas.family.clone(), entry);
            return after(&areas, vec![family]);
        }
        place(&areas, entry)
    }

    /// The same areas on another own device.
    fn fork(areas: &mut MovedAreas) -> MovedAreas {
        let fork = |area: &mut AreaDocument| AreaDocument {
            area_id: area.area_id,
            document: area.document.fork(),
        };
        MovedAreas {
            family: fork(&mut areas.family),
            private: fork(&mut areas.private),
        }
    }

    fn receive(to: &mut AreaDocument, from: &mut AreaDocument) {
        to.document.merge(&mut from.document).unwrap();
    }

    /// Both devices know everything the other one did.
    fn sync(one: &mut MovedAreas, other: &mut MovedAreas) {
        receive(&mut one.family, &mut other.family);
        receive(&mut other.family, &mut one.family);
        receive(&mut one.private, &mut other.private);
        receive(&mut other.private, &mut one.private);
    }

    fn shared(areas: &MovedAreas) -> Vec<EventEntry> {
        EventDocumentMapper::list(&areas.family, Visibility::Shared)
    }

    fn hidden(areas: &MovedAreas) -> Vec<EventEntry> {
        EventDocumentMapper::list(&areas.private, Visibility::Private)
    }

    /// The event is where it belongs and nowhere else, and so is its block.
    fn assert_placed(areas: &MovedAreas, entry: &EventEntry) {
        let (expected_shared, expected_hidden): (Vec<_>, Vec<_>) = [entry.clone()]
            .into_iter()
            .partition(|e| e.visibility == Shared);
        assert_eq!(shared(areas), expected_shared);
        assert_eq!(hidden(areas), expected_hidden);
        let blocks: Vec<_> = BusyBlockFactory::create(entry, ME).into_iter().collect();
        assert_eq!(BusyBlockDocumentMapper::list(&areas.family), blocks);
        // Not even parts of anything else.
        let ids = EntryFields::list_ids(&areas.family.document, schema::BUSY);
        assert_eq!(ids.len(), blocks.len());
        let ids = EntryFields::list_ids(&areas.family.document, schema::EVENT);
        assert_eq!(ids.len(), expected_shared.len());
    }

    #[test]
    fn a_picture_does_not_tell_of_a_private_event() {
        let mut entry = entry(Shared, 1);
        let event_id = entry.event.event_id;
        let mut areas = areas(&entry);
        let symbol = PlanSymbol("doctor".into());
        areas.family = EventSymbolDocumentMapper::write(areas.family, event_id, Some(&symbol));
        entry.visibility = Private;
        let areas = after(&areas, EventPlacement::to_private(&areas, &entry, None));
        assert!(EventSymbolDocumentMapper::list(&areas.family).is_empty());
    }

    #[test]
    fn every_change_of_who_sees_it_leaves_one_event_and_at_most_one_block() {
        for from in [Shared, BusyOnly, Private] {
            for to in [Shared, BusyOnly, Private] {
                let old = entry(from, 5);
                let start = areas(&old);
                assert_placed(&start, &old);
                // Whoever was busy before keeps the block.
                let number = if from == BusyOnly { 5 } else { 6 };
                let new = titled("Judo", entry(to, number));
                let moved = place(&start, &new);
                assert_placed(&moved, &new);
                assert!(EventPlacement::finish(&moved).is_empty());
                let back = place(&moved, &entry(from, 7));
                assert_placed(&back, &entry(from, 7));
            }
        }
    }

    #[test]
    fn nothing_is_left_behind_wherever_saving_stops() {
        for from in [Shared, BusyOnly, Private] {
            for to in [Shared, BusyOnly, Private] {
                for new in [entry(to, 6), trashed(entry(to, 6))] {
                    // Nobody can share something that is in the trash.
                    if to == Shared && from != Shared && new.event.trashed_at.is_some() {
                        continue;
                    }
                    let start = areas(&entry(from, 5));
                    let steps = list_steps(&start, &new);
                    for count in 0..=steps.len() {
                        let stopped = after(&start, steps[..count].to_vec());
                        // It is never gone.
                        assert!(shared(&stopped).len() + hidden(&stopped).len() > 0);
                        let mut finished = finish(&stopped);
                        let ids = EntryFields::list_ids(&finished.family.document, schema::BUSY);
                        // Only its own block may be there, or be missing.
                        let known: BTreeSet<_> = hidden(&finished)
                            .iter()
                            .filter(|entry| entry.event.trashed_at.is_none())
                            .filter_map(|entry| Some(entry.event.busy_id?.to_string()))
                            .collect();
                        assert!(ids.is_subset(&known), "{from:?} {to:?} {count}");
                        assert_eq!(shared(&finished).len() + hidden(&finished).len(), 1);
                        finished = place(&finished, &new);
                        assert_placed(&finished, &new);
                    }
                }
            }
        }
    }

    #[test]
    fn a_private_event_is_saved_before_its_block() {
        let start = areas(&entry(Private, 0));
        let ids = |steps: Vec<AreaDocument>| -> Vec<_> {
            steps
                .iter()
                .map(|area| {
                    if area.area_id == start.private.area_id {
                        2
                    } else {
                        1
                    }
                })
                .collect()
        };
        assert_eq!(ids(list_steps(&start, &entry(BusyOnly, 5))), [2, 1]);
        assert_eq!(ids(list_steps(&start, &entry(Shared, 0))), [2, 1, 2]);
        // The family notices nothing of what does not concern it.
        assert_eq!(
            ids(list_steps(&start, &titled("Judo", entry(Private, 0)))),
            [2]
        );
        let start = areas(&entry(BusyOnly, 5));
        assert_eq!(
            ids(list_steps(&start, &titled("Judo", entry(BusyOnly, 5)))),
            [2]
        );
    }

    #[test]
    fn the_history_of_the_family_area_never_mentions_a_private_event() {
        let secret = |visibility, block| {
            let entry = titled("Surprise", entry(visibility, block));
            EventEntry {
                event: Event {
                    place: Some("Hideout".into()),
                    recurrence: None,
                    ..entry.event
                },
                ..entry
            }
        };
        let mut areas = areas(&secret(BusyOnly, 5));
        for entry in [
            secret(Private, 0),
            secret(BusyOnly, 6),
            trashed(secret(BusyOnly, 6)),
            secret(BusyOnly, 7),
        ] {
            areas = finish(&place(&areas, &entry));
        }
        let changes = areas.family.document.get_changes(&[]);
        let history = format!(
            "{:?}",
            changes.iter().map(|c| c.decode()).collect::<Vec<_>>()
        );
        assert!(history.contains("busy:"));
        let event_id = full_event().event_id.to_string();
        let person = full_event().person_ids.first().unwrap().to_string();
        for text in [
            "Surprise", "Hideout", "Europe", "event:", &event_id, &person,
        ] {
            assert!(!history.contains(text), "{text}");
        }
    }

    #[test]
    fn what_a_newer_app_wrote_moves_only_into_the_private_area() {
        let field = |area: &AreaDocument, name: &str| {
            let prefix = schema::event_prefix(full_event().event_id);
            EntryFields::read(&area.document, &prefix).remove(name)
        };
        let mut start = areas(&entry(Shared, 0));
        put(&mut start.family, "color", "green");
        // Another member wants my blocks to be removed or my event to vanish.
        put(&mut start.family, schema::MOVED_TO, "1@00");
        put(&mut start.family, schema::BUSY_ID, block_id(9).to_string());
        put(&mut start.family, schema::BUSY_REASON, "title");
        let former = format!("{}{}", schema::FORMER_BUSY, block_id(9));
        put(&mut start.family, &former, true);
        let moved = place(&start, &entry(Private, 0));
        assert_eq!(field(&moved.private, "color"), Some("green".into()));
        for name in [
            schema::MOVED_TO,
            schema::BUSY_ID,
            schema::BUSY_REASON,
            &former,
        ] {
            assert_eq!(field(&moved.private, name), None);
        }
        let back = place(&moved, &entry(Shared, 0));
        assert_eq!(field(&back.family, "color"), None);
        assert_placed(&back, &entry(Shared, 0));
    }

    fn put(area: &mut AreaDocument, field: &str, value: impl Into<ScalarValue>) {
        let prefix = schema::event_prefix(full_event().event_id);
        let change = [(field.to_owned(), Some(value.into()))];
        EntryFields::write(&mut area.document, &prefix, change);
    }

    #[test]
    fn two_own_devices_that_both_add_a_block_leave_one() {
        for from in [Private, Shared] {
            let mut one = areas(&entry(from, 0));
            let mut other = fork(&mut one);
            one = place(&one, &entry(BusyOnly, 5));
            other = place(&other, &entry(BusyOnly, 6));
            sync(&mut one, &mut other);
            let one = finish(&one);
            let left = hidden(&one).remove(0);
            assert_placed(&one, &left);
            assert_eq!(hidden(&finish(&other)), [left]);
        }
    }

    #[test]
    fn a_block_that_arrives_late_is_removed() {
        // One device shares the event, the other one makes it busy meanwhile.
        let mut one = areas(&entry(Private, 0));
        let mut other = fork(&mut one);
        one = place(&one, &entry(Shared, 0));
        other = place(&other, &entry(BusyOnly, 6));
        // The name of the block is here before the block.
        receive(&mut one.private, &mut other.private);
        one = finish(&one);
        receive(&mut one.family, &mut other.family);
        assert_placed(&finish(&one), &entry(Shared, 0));
    }

    #[test]
    fn a_time_changed_elsewhere_does_not_bring_a_block_back() {
        let later = |entry: EventEntry| EventEntry {
            event: Event {
                time: afternoon(date(2027, 2, 2)),
                recurrence: None,
                ..entry.event
            },
            ..entry
        };
        for gone in [
            entry(Shared, 0),
            entry(Private, 0),
            trashed(entry(BusyOnly, 5)),
        ] {
            let mut one = areas(&entry(BusyOnly, 5));
            let mut other = fork(&mut one);
            one = place(&one, &gone);
            other = place(&other, &later(entry(BusyOnly, 5)));
            sync(&mut one, &mut other);
            let one = finish(&one);
            assert_eq!(
                EntryFields::list_ids(&one.family.document, schema::BUSY).len(),
                0
            );
            assert_eq!(shared(&one).len() + hidden(&one).len(), 1);
        }
    }

    #[test]
    fn what_somebody_changes_while_it_is_made_private_goes_too() {
        let mut one = areas(&entry(Shared, 0));
        let mut other = fork(&mut one);
        one = place(&one, &entry(Private, 0));
        other = place(&other, &titled("Judo", entry(Shared, 0)));
        receive(&mut one.family, &mut other.family);
        assert_placed(&finish(&one), &entry(Private, 0));
    }

    #[test]
    fn an_event_that_was_shared_and_made_private_elsewhere_stays_private() {
        let mut one = areas(&entry(Private, 0));
        let mut other = fork(&mut one);
        // Saving stops before the private copy is removed.
        let steps = list_steps(&one, &entry(Shared, 0));
        one = after(&one, steps[..2].to_vec());
        receive(&mut other.family, &mut one.family);
        other = place(&other, &titled("Judo", entry(Private, 0)));
        receive(&mut one.private, &mut other.private);
        assert_eq!(hidden(&finish(&one)).len(), 1);
        assert_eq!(shared(&finish(&one)), []);
    }

    #[test]
    fn another_member_cannot_make_my_private_event_vanish() {
        let start = areas(&entry(BusyOnly, 5));
        let steps = list_steps(&start, &entry(Shared, 0));
        let mut stopped = after(&start, steps[..2].to_vec());
        // What was shared is unreadable, or another one is in front of it.
        let mut unreadable = stopped.clone();
        put(&mut unreadable.family, schema::TITLE, 1);
        assert_eq!(hidden(&finish(&unreadable)).len(), 1);
        put(&mut stopped.family, schema::CREATED_AT, 1);
        assert_eq!(hidden(&finish(&stopped)).len(), 1);
        // An event that says it is mine, in the family area.
        let mut copied = start.clone();
        copied.family =
            EventDocumentMapper::write(copied.family, &titled("Fake", entry(Shared, 0)));
        assert_eq!(hidden(&finish(&copied)), hidden(&start));
        assert_eq!(shared(&finish(&copied)).len(), 1);
    }

    #[test]
    fn events_nobody_moved_and_blocks_of_others_stay() {
        let mut areas = areas(&entry(Shared, 0));
        let other = BusyBlockFactory::create(&entry(BusyOnly, 9), MemberId::from_bytes([4; 16]));
        areas.family = write_block(areas.family, other.as_ref());
        assert!(EventPlacement::finish(&areas).is_empty());
    }

    #[test]
    fn a_device_that_got_one_step_can_take_the_next() {
        for from in [Shared, BusyOnly, Private] {
            for to in [Shared, BusyOnly, Private] {
                let mut start = areas(&entry(from, 5));
                let mut other = fork(&mut start);
                let new = titled("Judo", entry(to, 6));
                for step in list_steps(&start, &new) {
                    let mut saved = AreaDocument {
                        area_id: step.area_id,
                        document: AutoCommit::load(&step.document.clone().save()).unwrap(),
                    };
                    let is_family = step.area_id == other.family.area_id;
                    let area = if is_family {
                        &mut other.family
                    } else {
                        &mut other.private
                    };
                    receive(area, &mut saved);
                }
                assert_placed(&other, &new);
            }
        }
    }

    #[test]
    fn private_wins_over_busy_when_two_own_devices_decide_at_once() {
        for from in [Shared, Private] {
            for swaps in [true, false] {
                let mut one = areas(&entry(from, 0));
                let mut other = fork(&mut one);
                let mut later = entry(Private, 0);
                later.event.time = afternoon(date(2027, 2, 2));
                if from == Private {
                    // It was busy in between.
                    other = place(&other, &entry(BusyOnly, 7));
                }
                one = place(&one, &entry(BusyOnly, 5));
                other = place(&other, &later);
                if swaps {
                    std::mem::swap(&mut one, &mut other);
                }
                // The names of the blocks arrive after the blocks or before.
                receive(&mut one.family, &mut other.family);
                one = finish(&one);
                receive(&mut one.private, &mut other.private);
                one = finish(&one);
                assert_eq!(hidden(&one).len(), 1);
                assert_eq!(hidden(&one)[0].visibility, Private);
                assert_eq!(BusyBlockDocumentMapper::list(&one.family), []);
                // Later it can be busy again.
                assert_placed(&place(&one, &entry(BusyOnly, 8)), &entry(BusyOnly, 8));
            }
        }
    }

    #[test]
    fn what_another_own_device_shared_at_the_same_time_stays() {
        for saves_all in [true, false] {
            let mut one = areas(&entry(Private, 0));
            let mut other = fork(&mut one);
            one = place(&one, &entry(Shared, 0));
            other = place(&other, &titled("Judo", entry(Shared, 0)));
            let steps = list_steps(&one, &entry(Private, 0));
            let count = if saves_all { steps.len() } else { 1 };
            one = after(&one, steps[..count].to_vec());
            sync(&mut one, &mut other);
            // One was made private again, the other one was not.
            assert_eq!(shared(&finish(&one)).len(), 1);
            assert_eq!(shared(&finish(&one)), shared(&finish(&other)));
        }
    }

    #[test]
    fn a_new_time_of_a_private_event_never_reaches_the_family() {
        for swaps in [true, false] {
            let mut one = areas(&entry(Private, 0));
            let mut other = fork(&mut one);
            let mut later = entry(Private, 0);
            later.event.time = afternoon(date(2027, 2, 2));
            // One shows when I am busy, the other one knows nothing of that.
            one = place(&one, &entry(BusyOnly, 5));
            other = place(&other, &later);
            if swaps {
                std::mem::swap(&mut one, &mut other);
            }
            sync(&mut one, &mut other);
            let found = hidden(&one).remove(0);
            assert_eq!(found.visibility, Private);
            assert_placed(&place(&one, &found), &found);
        }
    }

    #[test]
    fn deleting_what_was_shared_before_does_not_delete_the_private_one() {
        let mut one = areas(&entry(Shared, 0));
        let mut other = fork(&mut one);
        one = place(&one, &entry(Private, 0));
        // Another member still has the old one.
        other = place(&other, &trashed(entry(Shared, 0)));
        let steps = list_steps(&one, &titled("Judo", entry(Shared, 0)));
        one = after(&one, steps[..2].to_vec());
        receive(&mut one.family, &mut other.family);
        assert!(shared(&one)[0].event.trashed_at.is_some());
        assert_eq!(hidden(&finish(&one)).len(), 1);
        // Neither does bringing it back, once I went on with mine.
        let mine = titled("Karate", entry(Private, 0));
        one = finish(&after(
            &one,
            EventPlacement::keep_private(&one, &[(&mine, None)]),
        ));
        let restored = titled("Judo", entry(Shared, 0));
        one.family = commit(EventDocumentMapper::write(one.family, &restored));
        assert_eq!(hidden(&finish(&one)), [mine]);
    }

    /// Shared, but the last step is missing. Nobody but this device knows.
    fn stop_sharing() -> MovedAreas {
        let start = areas(&entry(Private, 0));
        let steps = list_steps(&start, &entry(Shared, 0));
        after(&start, steps[..2].to_vec())
    }

    #[test]
    fn what_i_go_on_with_survives_that_another_own_device_tidies_up() {
        for swaps in [true, false] {
            let mut one = stop_sharing();
            put(&mut one.private, "color", "green");
            one.private.document.commit();
            let mut other = fork(&mut one);
            let mine = titled("Karate", entry(Private, 0));
            one = after(
                &one,
                EventPlacement::keep_private(&one, &[(&mine, None)])[..1].to_vec(),
            );
            // It knows nothing of that yet.
            other = finish(&other);
            assert_eq!(hidden(&other), []);
            if swaps {
                std::mem::swap(&mut one, &mut other);
            }
            receive(&mut one.private, &mut other.private);
            one = finish(&one);
            assert_eq!(hidden(&one), std::slice::from_ref(&mine));
            let prefix = schema::event_prefix(mine.event.event_id);
            let fields = EntryFields::read(&one.private.document, &prefix);
            assert_eq!(fields.get("color"), Some(&"green".into()));
        }
    }

    #[test]
    fn a_late_second_try_that_changes_nothing_does_not_stop_a_move() {
        let mut one = stop_sharing();
        let family = one.family.clone();
        // Another own device gets the private area first.
        one.family = areas(&entry(Private, 0)).family;
        one = place(&one, &entry(Private, 0));
        assert_eq!(hidden(&one).len(), 1);
        one.family = family;
        assert_placed(&finish(&one), &entry(Shared, 0));
    }

    const NEXT: jiff::civil::Date = jiff::civil::date(2027, 1, 19);

    /// This device puts an event with this title in place of a day.
    fn change_day(areas: &MovedAreas, series: &EventEntry, title: &str) -> MovedAreas {
        let now = Timestamp { unix_millis: 99 };
        let copy = SeriesUpdate::copy_day(series, NEXT, now).unwrap();
        let entries = [
            titled(title, copy),
            SeriesUpdate::exclude(series.clone(), NEXT),
        ];
        let blocks = entries.clone().map(|e| BusyBlockFactory::create(&e, ME));
        let [day, rest] = [0, 1].map(|index| (&entries[index], blocks[index].as_ref()));
        after(areas, EventPlacement::keep_private(areas, &[day, rest]))
    }

    #[test]
    fn two_own_devices_that_change_the_same_day_leave_one_event_and_one_block() {
        let series = entry(BusyOnly, 5);
        let mut one = areas(&series);
        let mut other = fork(&mut one);
        one = change_day(&one, &series, "Karate");
        other = change_day(&other, &series, "Karate");
        sync(&mut one, &mut other);
        let one = finish(&one);
        let events = hidden(&one);
        assert_eq!(events.len(), 2);
        assert!(events.iter().any(|entry| entry.event.title == "Karate"));
        assert_eq!(BusyBlockDocumentMapper::list(&one.family).len(), 2);
    }

    #[test]
    fn a_day_that_one_changes_and_another_cancels_stays_changed() {
        let series = entry(BusyOnly, 5);
        let mut one = areas(&series);
        let mut other = fork(&mut one);
        one = change_day(&one, &series, "Karate");
        other = place(&other, &SeriesUpdate::exclude(series.clone(), NEXT));
        sync(&mut one, &mut other);
        let events = hidden(&finish(&one));
        let of_series = |entry: &&EventEntry| entry.event.event_id == series.event.event_id;
        let left = events.iter().find(of_series).unwrap();
        assert!(left.event.excluded_days.contains(&NEXT));
        assert!(events.iter().any(|entry| entry.event.title == "Karate"));
    }

    #[test]
    fn the_family_never_learns_which_private_series_an_event_was_part_of() {
        let part_of_series = |visibility| EventEntry {
            event: full_event(),
            visibility,
        };
        let private = part_of_series(Private);
        assert!(private.event.series.is_some());
        let areas = place(&areas(&private), &part_of_series(Shared));
        assert_eq!(shared(&areas)[0].event.series, None);
        let prefix = schema::event_prefix(private.event.event_id);
        let fields = EntryFields::read(&areas.family.document, &prefix);
        assert!(!fields.contains_key(schema::SERIES));
    }
}
