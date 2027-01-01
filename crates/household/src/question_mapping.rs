//! Turns what a page sends about a question into the question, and back.

use mentalibra_core::{
    household::MemberId,
    question::{Answer, Question},
};

use crate::{
    dialog::{AnswerInput, AnswerValue, QuestionInput},
    size_draft_mapping::trim_kind,
    task_draft_mapping::{to_inputs, to_steps},
};

/// `None` if it asks about nobody: the page only hands back identifiers it was
/// given.
impl From<QuestionInput> for Option<Question> {
    fn from(input: QuestionInput) -> Self {
        Some(match input {
            QuestionInput::YesNo { on_yes, on_no } => Question::YesNo {
                on_yes: to_steps(on_yes),
                on_no: to_steps(on_no),
            },
            QuestionInput::Size {
                person_id,
                size,
                on_new,
            } => Question::Size {
                person_id: MemberId::parse(&person_id)?,
                kind: trim_kind(size),
                on_new: to_steps(on_new),
            },
        })
    }
}

impl From<&Question> for QuestionInput {
    fn from(question: &Question) -> Self {
        match question {
            Question::YesNo { on_yes, on_no } => Self::YesNo {
                on_yes: to_inputs(on_yes),
                on_no: to_inputs(on_no),
            },
            Question::Size {
                person_id,
                kind,
                on_new,
            } => Self::Size {
                person_id: person_id.to_string(),
                size: kind.clone(),
                on_new: to_inputs(on_new),
            },
        }
    }
}

/// The question the page showed and the answer to it. `None` if they do not
/// belong together.
impl From<AnswerInput> for Option<(Question, Answer)> {
    fn from(input: AnswerInput) -> Self {
        let question = Option::<Question>::from(input.shown)?;
        let answer = match (input.answer, &question) {
            (AnswerValue::Yes, _) => Answer::Yes,
            (AnswerValue::No, _) => Answer::No,
            (AnswerValue::SizeFits, _) => Answer::SizeFits,
            (
                AnswerValue::NewSize(value),
                Question::Size {
                    person_id, kind, ..
                },
            ) => Answer::NewSize {
                person_id: *person_id,
                kind: kind.clone(),
                value: value.trim().to_owned(),
            },
            (AnswerValue::NewSize(_), Question::YesNo { .. }) => return None,
        };
        Some((question, answer))
    }
}

impl From<&Answer> for AnswerValue {
    fn from(answer: &Answer) -> Self {
        match answer {
            Answer::Yes => Self::Yes,
            Answer::No => Self::No,
            Answer::SizeFits => Self::SizeFits,
            Answer::NewSize { value, .. } => Self::NewSize(value.clone()),
        }
    }
}
