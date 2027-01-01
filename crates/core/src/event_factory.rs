//! Creating an event.

use std::collections::BTreeSet;

use crate::{
    event::{Event, EventSource},
    event_draft::{EventDraft, EventEntry, EventProblem, EventVisibility},
    event_schedule_factory::EventScheduleFactory,
    household::{BusyId, EventId},
    local_time::LocalTime,
};

/// Creates an event from a checked draft.
#[derive(Debug)]
pub struct EventFactory;

impl EventFactory {
    /// `busy_id` counts only if the others are to know that I am busy.
    pub fn create(
        draft: EventDraft,
        event_id: EventId,
        busy_id: BusyId,
        local_time: &LocalTime,
    ) -> Result<EventEntry, EventProblem> {
        let (time, recurrence) = EventScheduleFactory::create(&draft.time, draft.rhythm.as_ref())?;
        let is_busy = draft.visibility == EventVisibility::BusyOnly;
        Ok(EventEntry {
            event: Event {
                event_id,
                source: EventSource::Mentalibra,
                busy_reason: draft.busy_reason,
                title: draft.title,
                place: draft.place,
                time,
                recurrence,
                excluded_days: BTreeSet::new(),
                series: None,
                continues: None,
                person_ids: draft.person_ids,
                busy_id: is_busy.then_some(busy_id),
                created_at: local_time.now,
                trashed_at: None,
            },
            visibility: draft.visibility,
        })
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{
        event::{BusyReason, test_data::*},
        event_draft::EventRhythmDraft,
        household::{MemberId, Timestamp},
        task::Rhythm,
        task_draft::RhythmDraft,
    };

    #[test]
    fn a_new_event_is_as_typed_and_has_a_block_only_if_it_needs_one() {
        let (event_id, busy_id) = (EventId::from_bytes([1; 16]), BusyId::from_bytes([9; 16]));
        let local_time = LocalTime {
            now: Timestamp { unix_millis: 7 },
            today: DAY,
            time_zone: "Europe/Berlin".into(),
        };
        let create = |visibility, last_date| {
            let draft = EventDraft {
                title: "Gymnastics".into(),
                place: Some("Gym".into()),
                time: afternoon(DAY),
                rhythm: Some(EventRhythmDraft {
                    rhythm: RhythmDraft {
                        every: 1,
                        rhythm: Rhythm::Weeks {
                            weekdays: vec![DAY.weekday()],
                        },
                    },
                    last_date,
                }),
                person_ids: BTreeSet::from([MemberId::from_bytes([3; 16])]),
                visibility,
                busy_reason: BusyReason::Title,
            };
            EventFactory::create(draft, event_id, busy_id, &local_time)
        };
        for visibility in [
            EventVisibility::Shared,
            EventVisibility::BusyOnly,
            EventVisibility::Private,
        ] {
            let is_busy = visibility == EventVisibility::BusyOnly;
            let expected = EventEntry {
                event: Event {
                    excluded_days: BTreeSet::new(),
                    series: None,
                    continues: None,
                    busy_id: is_busy.then_some(busy_id),
                    busy_reason: BusyReason::Title,
                    ..full_event()
                },
                visibility,
            };
            assert_eq!(create(visibility, Some(date(2027, 6, 29))), Ok(expected));
        }
        let too_early = create(EventVisibility::Shared, Some(date(2027, 1, 4)));
        assert_eq!(too_early, Err(EventProblem::LastDateBeforeStart));
    }
}
