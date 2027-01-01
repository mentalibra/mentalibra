//! Leaving a task alone for a while.

use jiff::{ToSpan, civil::Date};

use crate::{follow_up::TaskPause, task_occurrence::TaskOccurrence};

/// Creates pauses.
#[derive(Debug)]
pub struct TaskPauseFactory;

impl TaskPauseFactory {
    /// Counting begins anew in so many days. `None` only beyond the year 9999.
    pub fn create(occurrence: &TaskOccurrence, days: u16, today: Date) -> Option<TaskPause> {
        Some(TaskPause {
            task_id: occurrence.entry.task.task_id,
            number: occurrence.number,
            until: today.checked_add(i64::from(days).days()).ok()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::reminder::test_data::{TODAY, task};

    #[test]
    fn a_pause_lasts_so_many_days_for_this_occurrence() {
        let mut occurrence = task("Paper", TODAY, None);
        occurrence.number = 4;
        let expected = TaskPause {
            task_id: occurrence.entry.task.task_id,
            number: 4,
            until: date(2027, 1, 8),
        };
        let create = |today| TaskPauseFactory::create(&occurrence, 3, today);
        assert_eq!(create(TODAY), Some(expected));
        assert_eq!(create(Date::MAX), None);
    }
}
