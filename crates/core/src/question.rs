//! A question that a task asks: plain data without behaviour.

use crate::{household::MemberId, next_step::NextStep, size::SizeKind};

/// Doing the task means answering this. What it asks stands in the title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Question {
    YesNo {
        on_yes: Vec<NextStep>,
        on_no: Vec<NextStep>,
    },
    /// Whether a size still fits. Only for shared tasks: everybody can see
    /// sizes.
    Size {
        person_id: MemberId,
        kind: SizeKind,
        /// `{value}` in a title there stands for the new size.
        on_new: Vec<NextStep>,
    },
}

/// What somebody said. It is kept in the completion, together with what
/// followed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    SizeFits,
    /// Whose size of what it is stays with the answer, also if somebody
    /// changes the question.
    NewSize {
        person_id: MemberId,
        kind: SizeKind,
        value: String,
    },
}

#[cfg(test)]
pub(crate) mod test_data {
    use super::*;
    use crate::{next_step::test_data::template, size::test_data::draft};

    /// Whether the shoes still fit, and if not, somebody buys some.
    pub fn shoes_fit() -> Question {
        Question::Size {
            person_id: draft().person_id,
            kind: draft().kind,
            on_new: vec![NextStep::CreateTask(template(6, "Buy shoes in {value}", 3))],
        }
    }

    pub fn new_size(value: &str) -> Answer {
        Answer::NewSize {
            person_id: draft().person_id,
            kind: draft().kind,
            value: value.to_owned(),
        }
    }

    /// Whether it is sold. Then all is over, otherwise it gets cheaper.
    pub fn sold() -> Question {
        Question::YesNo {
            on_yes: vec![NextStep::EndGroup],
            on_no: vec![NextStep::CreateTask(template(7, "Lower the price", 0))],
        }
    }
}
