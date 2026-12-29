//! Identifiers of tasks that several devices work out on their own.

use sha2::{Digest, Sha256};

use crate::{
    household::{EventId, NextStepId, SizeId, TaskId},
    next_step::TaskOrigin,
    question::Answer,
};

const NEXT_TASK_CONTEXT: &[u8] = b"mentalibra/next-task/1";
const GIFT_CONTEXT: &[u8] = b"mentalibra/gift/1";
const SIZE_CONTEXT: &[u8] = b"mentalibra/answered-size/1";

/// Works identifiers out instead of drawing them, so that every device gets
/// the same one for the same task.
#[derive(Debug)]
pub(crate) struct TaskIdentifiers;

impl TaskIdentifiers {
    /// Without any date: another device may have moved the task before.
    /// Another answer leads to another task.
    pub fn from_origin(origin: TaskOrigin, step_id: NextStepId, answer: Option<&Answer>) -> TaskId {
        // Only the last part has no fixed length.
        let step_id = step_id.to_bytes();
        let answer = answer.map(shorten_answer).unwrap_or_default();
        let hash = hash(NEXT_TASK_CONTEXT, origin, &[&step_id, answer.as_bytes()]);
        TaskId::from_bytes(hash)
    }

    /// The task to think of a gift.
    pub fn from_birthday(event_id: EventId) -> TaskId {
        let mut hash = Sha256::new();
        hash.update(GIFT_CONTEXT);
        hash.update(event_id.to_bytes());
        TaskId::from_bytes(shorten(hash))
    }

    /// The size that somebody named when they answered this occurrence.
    pub fn from_answer(origin: TaskOrigin) -> SizeId {
        SizeId::from_bytes(hash(SIZE_CONTEXT, origin, &[]))
    }
}

/// Without whose size it is: that is part of the question, and somebody who
/// comes back after a restore gets another identifier.
fn shorten_answer(answer: &Answer) -> String {
    match answer {
        Answer::Yes => "yes".to_owned(),
        Answer::No => "no".to_owned(),
        Answer::SizeFits => "fits".to_owned(),
        Answer::NewSize { value, .. } => format!("size:{value}"),
    }
}

fn hash(context: &[u8], origin: TaskOrigin, parts: &[&[u8]]) -> [u8; 16] {
    let mut hash = Sha256::new();
    hash.update(context);
    hash.update(origin.task_id.to_bytes());
    hash.update(origin.number.to_be_bytes());
    for part in parts {
        hash.update(part);
    }
    shorten(hash)
}

fn shorten(hash: Sha256) -> [u8; 16] {
    let hash: [u8; 32] = hash.finalize().into();
    let (start, _) = hash.split_first_chunk().expect("32 bytes hold 16");
    *start
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::question::test_data::new_size;

    #[test]
    fn whatever_differs_gets_another_identifier_and_the_same_never_does() {
        let find_answered = |task: u8, number, step: u8, answer| {
            let task_id = TaskId::from_bytes([task; 16]);
            let step_id = NextStepId::from_bytes([step; 16]);
            TaskIdentifiers::from_origin(TaskOrigin { task_id, number }, step_id, answer)
        };
        let sizes = ["31", "32"].map(new_size);
        let find = |task, number, step| find_answered(task, number, step, None);
        let all = [
            find(1, 1, 1),
            find(2, 1, 1),
            find(1, 2, 1),
            find(1, 1, 2),
            find_answered(1, 1, 1, Some(&Answer::Yes)),
            find_answered(1, 1, 1, Some(&Answer::No)),
            find_answered(1, 1, 1, Some(&Answer::SizeFits)),
            find_answered(1, 1, 1, Some(&sizes[0])),
            find_answered(1, 1, 1, Some(&sizes[1])),
        ];
        assert_eq!(BTreeSet::from(all).len(), all.len());
        // Never changes: what was changed about a task is kept under it.
        assert_eq!(
            find(1, 1, 1).to_string(),
            "cfa32006a3e6e5e485408ca9dde1ecbf"
        );
        let size = |task: u8, number| {
            let task_id = TaskId::from_bytes([task; 16]);
            TaskIdentifiers::from_answer(TaskOrigin { task_id, number })
        };
        let all = [size(1, 1), size(2, 1), size(1, 2)];
        assert_eq!(BTreeSet::from(all).len(), all.len());
    }
}
