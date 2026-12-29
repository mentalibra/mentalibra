//! The stored form of what is kept about a task that follows another one.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    completion_codec::CompletionCodec,
    event_time_codec::{from_json, to_json},
    household::{AssignmentId, MemberId, ResponsibilityId, TaskId},
    next_step::{NextStep, StepAfterCompletion, TaskOrigin},
    next_step_codec::{StoredTemplate, decode_template, encode_template},
    next_step_rules::NextStepRules,
    question::Question,
    question_codec::{QuestionCodec, encode_question, replace_in_answer, replace_in_steps},
    task::{Substitute, Task, TaskDue},
    task_assignment_codec::TaskAssignmentCodec,
    task_due_codec::TaskDueCodec,
};

/// Far more than any of it needs. Another device can write anything.
const MOST_BYTES: usize = 100_000;

/// Somebody took the question away.
const NO_QUESTION: &str = "null";

/// Writes each part as one JSON text at the root: two devices can change the
/// same task before either of them has stored anything about it.
#[derive(Debug)]
pub(crate) struct NextTaskCodec;

/// Who takes care of a task.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredAssignment {
    responsibility_id: Option<String>,
    assignment_id: Option<String>,
    assignee: Option<String>,
    substitute: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredOrigin {
    task_id: String,
    completion_key: String,
    completion: String,
    template: StoredTemplate,
    responsibility_id: Option<String>,
    assignee: Option<String>,
    persons: BTreeSet<String>,
}

impl NextTaskCodec {
    pub fn encode_persons(person_ids: &BTreeSet<MemberId>) -> String {
        to_json(&encode_ids(person_ids))
    }

    pub fn decode_persons(text: &str) -> Option<BTreeSet<MemberId>> {
        decode_ids(&from_json(text)?)
    }

    pub fn encode_due(due: Option<&TaskDue>) -> String {
        let fields = due.map(|due| TaskDueCodec::encode(due).into_iter());
        to_json(&fields.map(Iterator::collect::<BTreeMap<_, _>>))
    }

    /// `None` if it cannot be read, `Some(None)` if there is no date.
    pub fn decode_due(text: &str) -> Option<Option<TaskDue>> {
        let fields: Option<BTreeMap<String, String>> = from_json(text)?;
        match fields {
            Some(fields) => TaskDueCodec::decode(&fields).map(Some),
            None => Some(None),
        }
    }

    pub fn encode_question(question: Option<&Question>) -> String {
        to_json(&question.map(encode_question))
    }

    /// `None` if it cannot be read, `Some(None)` if nothing is asked.
    pub fn decode_question(text: &str) -> Option<Option<Question>> {
        if text == NO_QUESTION {
            return Some(None);
        }
        QuestionCodec::decode(text).map(Some)
    }

    pub fn encode_assignment(task: &Task) -> String {
        to_json(&StoredAssignment {
            responsibility_id: task.responsibility_id.map(|id| id.to_string()),
            assignment_id: task.assignment_id.map(|id| id.to_string()),
            assignee: task.assignee.map(|id| id.to_string()),
            substitute: task
                .substitute
                .as_ref()
                .map(TaskAssignmentCodec::encode_substitute),
        })
    }

    /// The task with whoever takes care of it by now. Nobody does if it cannot
    /// be read, not whoever had it before.
    pub fn assign(task: Task, text: &str) -> Task {
        let decoded = decode_assignment(text);
        let (responsibility_id, assignment_id, assignee, substitute) = decoded.unwrap_or_default();
        Task {
            responsibility_id,
            assignment_id,
            assignee,
            substitute,
            ..task
        }
    }

    pub fn encode_origin(step: &StepAfterCompletion) -> String {
        to_json(&StoredOrigin {
            task_id: step.origin.task_id.to_string(),
            completion_key: CompletionCodec::encode_key(&step.completion),
            completion: CompletionCodec::encode(&step.completion),
            template: encode_template(&step.template),
            responsibility_id: step.responsibility_id.map(|id| id.to_string()),
            assignee: step.assignee.map(|id| id.to_string()),
            persons: encode_ids(&step.person_ids),
        })
    }

    pub fn decode_origin(text: &str) -> Option<StepAfterCompletion> {
        if text.len() > MOST_BYTES {
            return None;
        }
        let stored: StoredOrigin = from_json(text)?;
        let completion = CompletionCodec::decode(&stored.completion_key, &stored.completion)?;
        let template = decode_template(stored.template)?;
        NextStepRules::check(&[NextStep::CreateTask(template.clone())]).ok()?;
        Some(StepAfterCompletion {
            origin: TaskOrigin {
                task_id: TaskId::parse(&stored.task_id)?,
                number: completion.number,
            },
            template,
            completion,
            responsibility_id: parse(stored.responsibility_id, ResponsibilityId::parse)?,
            assignee: parse(stored.assignee, MemberId::parse)?,
            person_ids: decode_ids(&stored.persons)?,
        })
    }

    /// The same persons, assignment or origin with another member in place of
    /// the former one.
    pub fn replace_member(text: &str, former: MemberId, new: MemberId) -> Option<String> {
        let replace = |id: &mut MemberId| {
            if *id == former {
                *id = new;
            }
        };
        let replace_all = |ids: BTreeSet<MemberId>| -> BTreeSet<MemberId> {
            let ids = ids.into_iter();
            ids.map(|id| if id == former { new } else { id }).collect()
        };
        if let Some(persons) = Self::decode_persons(text) {
            return Some(Self::encode_persons(&replace_all(persons)));
        }
        if let Some(mut step) = Self::decode_origin(text) {
            step.assignee.iter_mut().for_each(replace);
            replace(&mut step.completion.completed_by);
            step.person_ids = replace_all(step.person_ids);
            replace_in_steps(&mut step.completion.next_steps, former, new);
            if let Some(answer) = &mut step.completion.answer {
                replace_in_answer(answer, former, new);
            }
            let mut steps = [NextStep::CreateTask(step.template)];
            replace_in_steps(&mut steps, former, new);
            let [NextStep::CreateTask(template)] = steps else {
                return None;
            };
            step.template = template;
            return Some(Self::encode_origin(&step));
        }
        let mut stored: StoredAssignment = from_json(text)?;
        if stored.assignee == Some(former.to_string()) {
            stored.assignee = Some(new.to_string());
        }
        let substitute = stored.substitute;
        stored.substitute = substitute.map(|text| {
            let replaced = TaskAssignmentCodec::replace_member(&text, former, new);
            replaced.unwrap_or(text)
        });
        Some(to_json(&stored))
    }
}

type Assignment = (
    Option<ResponsibilityId>,
    Option<AssignmentId>,
    Option<MemberId>,
    Option<Substitute>,
);

fn decode_assignment(text: &str) -> Option<Assignment> {
    let stored: StoredAssignment = from_json(text)?;
    let decode_substitute = TaskAssignmentCodec::decode_substitute;
    Some((
        parse(stored.responsibility_id, ResponsibilityId::parse)?,
        parse(stored.assignment_id, AssignmentId::parse)?,
        parse(stored.assignee, MemberId::parse)?,
        parse(stored.substitute, decode_substitute)?,
    ))
}

/// `None` if there is something that cannot be read.
fn parse<T>(text: Option<String>, parse: impl Fn(&str) -> Option<T>) -> Option<Option<T>> {
    match text {
        Some(text) => parse(&text).map(Some),
        None => Some(None),
    }
}

fn encode_ids(ids: &BTreeSet<MemberId>) -> BTreeSet<String> {
    ids.iter().map(ToString::to_string).collect()
}

fn decode_ids(ids: &BTreeSet<String>) -> Option<BTreeSet<MemberId>> {
    ids.iter().map(|id| MemberId::parse(id)).collect()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{
        next_step::test_data::template, task::test_data::completion,
        task_draft::test_data::task_entry, visibility::Visibility,
    };

    #[test]
    fn an_origin_is_read_up_to_the_longest_text() {
        let step = StepAfterCompletion {
            origin: TaskOrigin {
                task_id: TaskId::from_bytes([7; 16]),
                number: 3,
            },
            template: template(1, "Sold?", 7),
            completion: completion(3, date(2026, 12, 24)),
            responsibility_id: None,
            assignee: None,
            person_ids: BTreeSet::new(),
        };
        let text = NextTaskCodec::encode_origin(&step);
        let padded = |length: usize| format!("{text}{}", " ".repeat(length - text.len()));
        let longest = NextTaskCodec::decode_origin(&padded(MOST_BYTES));
        assert_eq!(longest, Some(step));
        assert_eq!(NextTaskCodec::decode_origin(&padded(MOST_BYTES + 1)), None);
    }

    #[test]
    fn whoever_has_it_by_now_takes_the_place_of_everybody_before() {
        let mut before = task_entry(1, Visibility::Shared).task;
        before.responsibility_id = Some(ResponsibilityId::from_bytes([5; 16]));
        let mut taken = before.clone();
        taken.responsibility_id = None;
        taken.assignee = Some(MemberId::from_bytes([1; 16]));
        let text = NextTaskCodec::encode_assignment(&taken);
        assert_eq!(NextTaskCodec::assign(before.clone(), &text), taken);
        taken.assignee = None;
        assert_eq!(NextTaskCodec::assign(before, "odd"), taken);
    }
}
