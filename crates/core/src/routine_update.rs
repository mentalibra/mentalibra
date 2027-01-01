//! Changing a routine.

use crate::{
    local_time::LocalTime,
    routine::Routine,
    routine_draft::{RoutineDraft, RoutineEdit},
};

/// Brings a decision into an existing routine.
#[derive(Debug)]
pub struct RoutineUpdate;

impl RoutineUpdate {
    /// `None` if the routine is no longer as the form showed it. After that
    /// nobody is asked about other steps any more: these are the ones.
    pub fn apply(routine: Routine, edit: RoutineEdit) -> Option<Routine> {
        if RoutineDraft::from(&routine) != edit.before {
            return None;
        }
        let after = edit.after;
        Some(Routine {
            title: after.title,
            goal_time: after.goal_time,
            weekdays: after.weekdays,
            steps: after.steps,
            other_steps: Vec::new(),
            member_ids: after.member_ids,
            person_ids: after.person_ids,
            lead_minutes: after.lead_minutes,
            holds_back: after.holds_back,
            paused_until: after.paused_until,
            ..routine
        })
    }

    pub fn trash(routine: Routine, local_time: &LocalTime) -> Routine {
        Routine {
            trashed_at: Some(local_time.now),
            ..routine
        }
    }

    /// Nothing is suggested for a while.
    pub fn decline_suggestion(routine: Routine, local_time: &LocalTime) -> Routine {
        Routine {
            declined_on: Some(local_time.today),
            ..routine
        }
    }

    pub fn restore(routine: Routine) -> Routine {
        Routine {
            trashed_at: None,
            ..routine
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use jiff::civil::{Weekday, date, time};

    use super::*;
    use crate::{
        household::Timestamp,
        routine::test_data::{evening, step},
    };

    fn changed() -> Routine {
        Routine {
            title: "Late evening".into(),
            goal_time: time(21, 0, 0, 0),
            weekdays: vec![Weekday::Friday],
            steps: vec![step(6, "Read", 20)],
            member_ids: evening().person_ids,
            person_ids: BTreeSet::new(),
            lead_minutes: 5,
            holds_back: false,
            paused_until: Some(date(2027, 1, 3)),
            ..evening()
        }
    }

    fn edit(before: &Routine) -> RoutineEdit {
        RoutineEdit {
            routine_id: before.routine_id,
            before: before.into(),
            after: (&changed()).into(),
        }
    }

    #[test]
    fn an_edit_changes_everything_typed_and_answers_which_steps_count() {
        let disputed = Routine {
            other_steps: vec![step(9, "Bathe", 20)],
            ..evening()
        };
        let edit = edit(&disputed);
        assert_eq!(RoutineUpdate::apply(disputed, edit), Some(changed()));
    }

    #[test]
    fn whoever_saw_something_else_changes_nothing() {
        let edit = edit(&evening());
        let moved = Routine {
            goal_time: time(19, 0, 0, 0),
            ..evening()
        };
        assert_eq!(RoutineUpdate::apply(moved, edit), None);
    }

    #[test]
    fn the_trash_keeps_everything() {
        let local_time = LocalTime {
            now: Timestamp { unix_millis: 9 },
            today: date(2026, 12, 28),
            time_zone: "UTC".into(),
        };
        let trashed = RoutineUpdate::trash(evening(), &local_time);
        let expected = Routine {
            trashed_at: Some(local_time.now),
            ..evening()
        };
        assert_eq!(trashed, expected);
        assert_eq!(RoutineUpdate::restore(trashed), evening());
    }

    #[test]
    fn a_declined_suggestion_changes_nothing_the_form_shows() {
        let local_time = LocalTime {
            now: Timestamp { unix_millis: 9 },
            today: date(2026, 12, 28),
            time_zone: "UTC".into(),
        };
        let edit = edit(&evening());
        let declined = RoutineUpdate::decline_suggestion(evening(), &local_time);
        assert_eq!(declined.declined_on, Some(local_time.today));
        let expected = Routine {
            declined_on: declined.declined_on,
            ..changed()
        };
        assert_eq!(RoutineUpdate::apply(declined, edit), Some(expected));
    }
}
