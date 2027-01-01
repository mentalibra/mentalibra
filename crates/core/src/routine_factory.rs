//! Creating a routine.

use crate::{
    household::RoutineId, local_time::LocalTime, routine::Routine, routine_draft::RoutineDraft,
};

/// Creates a routine from a checked draft.
#[derive(Debug)]
pub struct RoutineFactory;

impl RoutineFactory {
    /// It keeps the time zone of this device for good.
    pub fn create(draft: RoutineDraft, routine_id: RoutineId, local_time: &LocalTime) -> Routine {
        Routine {
            routine_id,
            title: draft.title,
            goal_time: draft.goal_time,
            time_zone: local_time.time_zone.clone(),
            weekdays: draft.weekdays,
            steps: draft.steps,
            other_steps: Vec::new(),
            member_ids: draft.member_ids,
            person_ids: draft.person_ids,
            lead_minutes: draft.lead_minutes,
            holds_back: draft.holds_back,
            paused_until: draft.paused_until,
            declined_on: None,
            symbol: None,
            created_at: local_time.now,
            trashed_at: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{household::Timestamp, routine::test_data::evening};

    #[test]
    fn a_new_routine_is_as_typed_and_keeps_the_time_zone() {
        let local_time = LocalTime {
            now: Timestamp { unix_millis: 5 },
            today: date(2026, 12, 28),
            time_zone: "Europe/Lisbon".into(),
        };
        let expected = Routine {
            time_zone: "Europe/Lisbon".into(),
            created_at: local_time.now,
            paused_until: Some(date(2027, 1, 3)),
            symbol: None,
            ..evening()
        };
        let draft = RoutineDraft::from(&expected);
        let created = RoutineFactory::create(draft, expected.routine_id, &local_time);
        assert_eq!(created, expected);
    }
}
