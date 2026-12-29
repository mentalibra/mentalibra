//! Creating a completion.

use jiff::civil::Date;

use crate::{
    household::{DeviceId, MemberId},
    local_time::LocalTime,
    next_step::NextStep,
    task::Completion,
};

/// Creates the record that an occurrence of a task is done.
#[derive(Debug)]
pub struct CompletionFactory;

impl CompletionFactory {
    /// `day_there` is today in the time zone of the task, if it has one.
    /// Otherwise the day of this device counts.
    pub fn create(
        number: u32,
        due: Option<Date>,
        local_time: &LocalTime,
        day_there: Option<Date>,
        completed_by: MemberId,
        device_id: DeviceId,
        next_steps: Vec<NextStep>,
    ) -> Completion {
        Completion {
            number,
            device_id,
            due,
            at: local_time.now,
            on: day_there.unwrap_or(local_time.today),
            completed_by,
            next_steps,
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::household::Timestamp;
    use crate::next_step::test_data::after_listing;

    #[test]
    fn the_day_of_the_task_comes_before_the_day_of_the_device() {
        let local_time = LocalTime {
            now: Timestamp { unix_millis: 5 },
            today: date(2026, 12, 23),
            time_zone: "Europe/Berlin".into(),
        };
        let due = date(2026, 12, 20);
        let member_id = MemberId::from_bytes([1; 16]);
        let device_id = DeviceId::from_bytes([2; 16]);
        let steps = after_listing();
        let create = |day| {
            let steps = steps.clone();
            CompletionFactory::create(3, Some(due), &local_time, day, member_id, device_id, steps)
        };
        let expected = Completion {
            next_steps: after_listing(),
            number: 3,
            device_id,
            due: Some(due),
            at: Timestamp { unix_millis: 5 },
            on: date(2026, 12, 22),
            completed_by: member_id,
        };
        assert_eq!(create(Some(date(2026, 12, 22))), expected);
        let on = date(2026, 12, 23);
        assert_eq!(create(None), Completion { on, ..expected });
    }
}
