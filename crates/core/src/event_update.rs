//! Changing an event.

use crate::{
    event::Event,
    event_draft::{EventEdit, EventEntry, EventProblem, EventVisibility},
    event_schedule_factory::EventScheduleFactory,
    household::BusyId,
    local_time::LocalTime,
};

/// Brings a decision into an existing event.
#[derive(Debug)]
pub struct EventUpdate;

impl EventUpdate {
    /// Brings in what differs between the two drafts. Everything else stays
    /// as it is by now. A change of time is for all of its days. `busy_id`
    /// counts only if the event needs a block and has none.
    pub fn apply(
        entry: EventEntry,
        edit: &EventEdit,
        busy_id: BusyId,
    ) -> Result<EventEntry, EventProblem> {
        let EventEdit { before, after } = edit;
        let mut event = entry.event;
        if before.title != after.title {
            event.title.clone_from(&after.title);
        }
        if before.place != after.place {
            event.place.clone_from(&after.place);
        }
        if (&before.time, &before.rhythm) != (&after.time, &after.rhythm) {
            (event.time, event.recurrence) =
                EventScheduleFactory::create(&after.time, after.rhythm.as_ref())?;
        }
        event
            .person_ids
            .retain(|id| !before.person_ids.contains(id) || after.person_ids.contains(id));
        let added = after.person_ids.difference(&before.person_ids);
        event.person_ids.extend(added);
        event.busy_id = match after.visibility {
            EventVisibility::BusyOnly => event.busy_id.or(Some(busy_id)),
            EventVisibility::Shared | EventVisibility::Private => None,
        };
        if before.busy_reason != after.busy_reason {
            event.busy_reason = after.busy_reason;
        }
        Ok(EventEntry {
            event,
            visibility: after.visibility,
        })
    }

    /// The event in the trash. Everything else stays, so that it can come
    /// back. One that is there already stays as it is.
    pub fn trash(entry: EventEntry, local_time: &LocalTime) -> EventEntry {
        EventEntry {
            event: Event {
                trashed_at: entry.event.trashed_at.or(Some(local_time.now)),
                ..entry.event
            },
            ..entry
        }
    }

    /// The old block is gone, and nobody shall see that the new one is of the
    /// same event. One that is not in the trash keeps its block.
    pub fn restore(entry: EventEntry, busy_id: BusyId) -> EventEntry {
        if entry.event.trashed_at.is_none() {
            return entry;
        }
        EventEntry {
            event: Event {
                trashed_at: None,
                busy_id: entry.event.busy_id.and(Some(busy_id)),
                ..entry.event
            },
            ..entry
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use jiff::civil::date;

    use super::*;
    use crate::{
        event::{BusyReason, test_data::*},
        event_draft::{EventDraft, EventRhythmDraft},
        household::{MemberId, Timestamp},
        task::Rhythm,
        task_draft::RhythmDraft,
    };

    const NEW_BLOCK: BusyId = BusyId::from_bytes([8; 16]);

    fn persons(numbers: &[u8]) -> BTreeSet<MemberId> {
        let numbers = numbers.iter();
        numbers
            .map(|number| MemberId::from_bytes([*number; 16]))
            .collect()
    }

    fn draft(visibility: EventVisibility) -> EventDraft {
        EventDraft {
            title: "Gymnastics".into(),
            place: Some("Gym".into()),
            time: afternoon(DAY),
            rhythm: None,
            person_ids: persons(&[3]),
            visibility,
            busy_reason: BusyReason::BusyOnly,
        }
    }

    fn entry(visibility: EventVisibility) -> EventEntry {
        let is_busy = visibility == EventVisibility::BusyOnly;
        let event = full_event();
        EventEntry {
            event: Event {
                busy_id: event.busy_id.filter(|_| is_busy),
                ..event
            },
            visibility,
        }
    }

    fn apply(before: EventDraft, after: EventDraft) -> EventEntry {
        let entry = entry(before.visibility);
        EventUpdate::apply(entry, &EventEdit { before, after }, NEW_BLOCK).unwrap()
    }

    #[test]
    fn only_what_the_form_changed_is_changed() {
        const BUSY: EventVisibility = EventVisibility::BusyOnly;
        // Somebody else changed everything since the form was opened.
        let shown = EventDraft {
            title: "Old".into(),
            place: None,
            time: afternoon(date(2020, 1, 1)),
            person_ids: persons(&[7]),
            ..draft(BUSY)
        };
        assert_eq!(apply(shown.clone(), shown.clone()), entry(BUSY));
        let after = EventDraft {
            title: "Judo".into(),
            place: Some("Park".into()),
            time: whole_days(DAY, DAY),
            person_ids: persons(&[4]),
            busy_reason: BusyReason::Title,
            ..draft(BUSY)
        };
        let expected = Event {
            title: "Judo".into(),
            place: Some("Park".into()),
            time: whole_days(DAY, DAY),
            recurrence: None,
            person_ids: persons(&[3, 4]),
            busy_reason: BusyReason::Title,
            ..full_event()
        };
        assert_eq!(apply(shown, after).event, expected);
        let without = EventDraft {
            place: None,
            person_ids: persons(&[]),
            ..draft(BUSY)
        };
        let changed = apply(draft(BUSY), without).event;
        assert_eq!((changed.place, changed.person_ids), (None, persons(&[])));
    }

    #[test]
    fn a_rhythm_can_be_added_and_must_begin() {
        let weekly = |last_date| EventDraft {
            rhythm: Some(EventRhythmDraft {
                rhythm: RhythmDraft {
                    every: 1,
                    rhythm: Rhythm::Weeks {
                        weekdays: vec![DAY.weekday()],
                    },
                },
                last_date,
            }),
            ..draft(EventVisibility::Shared)
        };
        let changed = apply(draft(EventVisibility::Shared), weekly(None));
        assert_eq!(changed.event.recurrence, Some(every_tuesday(None)));
        let edit = EventEdit {
            before: draft(EventVisibility::Shared),
            after: weekly(Some(date(2027, 1, 4))),
        };
        let refused = EventUpdate::apply(entry(EventVisibility::Shared), &edit, NEW_BLOCK);
        assert_eq!(refused, Err(EventProblem::LastDateBeforeStart));
    }

    #[test]
    fn an_event_has_a_block_only_while_others_see_that_i_am_busy() {
        use EventVisibility::{BusyOnly, Private, Shared};
        let old = full_event().busy_id;
        for (before, after, expected) in [
            (BusyOnly, BusyOnly, old),
            (Shared, BusyOnly, Some(NEW_BLOCK)),
            (Private, BusyOnly, Some(NEW_BLOCK)),
            (BusyOnly, Private, None),
            (BusyOnly, Shared, None),
            (Shared, Private, None),
        ] {
            let changed = apply(draft(before), draft(after));
            assert_eq!(changed.visibility, after);
            assert_eq!(changed.event.busy_id, expected);
        }
    }

    #[test]
    fn an_event_comes_back_from_the_trash_with_another_block() {
        let local_time = LocalTime {
            now: Timestamp { unix_millis: 9 },
            today: DAY,
            time_zone: "UTC".into(),
        };
        for visibility in [EventVisibility::BusyOnly, EventVisibility::Private] {
            let before = entry(visibility);
            let trashed = EventUpdate::trash(before.clone(), &local_time);
            assert_eq!(trashed.event.trashed_at, Some(local_time.now));
            let restored = EventUpdate::restore(trashed, NEW_BLOCK);
            let busy_id = before.event.busy_id.map(|_| NEW_BLOCK);
            let expected = EventEntry {
                event: Event {
                    busy_id,
                    ..before.event
                },
                visibility,
            };
            assert_eq!(restored, expected);
        }
    }

    #[test]
    fn a_second_tap_on_delete_or_restore_changes_nothing() {
        let at = |unix_millis| LocalTime {
            now: Timestamp { unix_millis },
            today: DAY,
            time_zone: "UTC".into(),
        };
        let active = entry(EventVisibility::BusyOnly);
        assert_eq!(EventUpdate::restore(active.clone(), NEW_BLOCK), active);
        let trashed = EventUpdate::trash(active, &at(9));
        assert_eq!(EventUpdate::trash(trashed.clone(), &at(10)), trashed);
    }
}
