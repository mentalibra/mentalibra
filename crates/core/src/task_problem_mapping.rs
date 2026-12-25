//! Turns why there is no date into what the page tells about a task.

use crate::{task::RecurrenceProblem, task_draft::TaskProblem};

impl From<RecurrenceProblem> for TaskProblem {
    fn from(problem: RecurrenceProblem) -> Self {
        match problem {
            RecurrenceProblem::NoWeekday => Self::NoWeekday,
            RecurrenceProblem::EndOfCalendar => Self::DateOutOfRange,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_problem_has_its_own_message() {
        for (problem, expected) in [
            (RecurrenceProblem::NoWeekday, TaskProblem::NoWeekday),
            (
                RecurrenceProblem::EndOfCalendar,
                TaskProblem::DateOutOfRange,
            ),
        ] {
            assert_eq!(TaskProblem::from(problem), expected);
        }
    }
}
