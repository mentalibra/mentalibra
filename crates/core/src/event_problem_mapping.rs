//! Turns why there is no date into what the page tells about an event.

use crate::{event_draft::EventProblem, task::RecurrenceProblem};

impl From<RecurrenceProblem> for EventProblem {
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
            (RecurrenceProblem::NoWeekday, EventProblem::NoWeekday),
            (
                RecurrenceProblem::EndOfCalendar,
                EventProblem::DateOutOfRange,
            ),
        ] {
            assert_eq!(EventProblem::from(problem), expected);
        }
    }
}
