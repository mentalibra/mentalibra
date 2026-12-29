//! Creating a completion.

use jiff::civil::Date;

use crate::{
    household::{DeviceId, MemberId},
    local_time::LocalTime,
    task::Completion,
};

/// Creates the record that an occurrence of a task is done.
#[derive(Debug)]
pub struct CompletionFactory;

impl CompletionFactory {
    /// Whatever was answered and what follows is added by whoever knows it.
    ///
    /// `day_there` is today in the time zone of the task, if it has one.
    /// Otherwise the day of this device counts.
    pub fn create(
        number: u32,
        due: Option<Date>,
        local_time: &LocalTime,
        day_there: Option<Date>,
        completed_by: MemberId,
        device_id: DeviceId,
    ) -> Completion {
        Completion {
            number,
            device_id,
            due,
            at: local_time.now,
            on: day_there.unwrap_or(local_time.today),
            completed_by,
            answer: None,
            next_steps: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::household::Timestamp;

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
        let create =
            |day| CompletionFactory::create(3, Some(due), &local_time, day, member_id, device_id);
        let expected = Completion {
            answer: None,
            next_steps: Vec::new(),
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
