//! Identifiers of tasks that several devices work out on their own.

use sha2::{Digest, Sha256};

use crate::{
    household::{NextStepId, TaskId},
    next_step::TaskOrigin,
};

const NEXT_TASK_CONTEXT: &[u8] = b"mentalibra/next-task/1";

/// Works identifiers out instead of drawing them, so that every device gets
/// the same one for the same task.
#[derive(Debug)]
pub(crate) struct TaskIdentifiers;

impl TaskIdentifiers {
    /// Without any date: another device may have moved the task before.
    pub fn from_origin(origin: TaskOrigin, step_id: NextStepId) -> TaskId {
        let mut hash = Sha256::new();
        hash.update(NEXT_TASK_CONTEXT);
        // Each part has a fixed length.
        hash.update(origin.task_id.to_bytes());
        hash.update(origin.number.to_be_bytes());
        hash.update(step_id.to_bytes());
        let hash: [u8; 32] = hash.finalize().into();
        let (start, _) = hash.split_first_chunk().expect("32 bytes hold 16");
        TaskId::from_bytes(*start)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn whatever_differs_gets_another_identifier_and_the_same_never_does() {
        let find = |task: u8, number, step: u8| {
            let task_id = TaskId::from_bytes([task; 16]);
            let step_id = NextStepId::from_bytes([step; 16]);
            TaskIdentifiers::from_origin(TaskOrigin { task_id, number }, step_id)
        };
        let all = [find(1, 1, 1), find(2, 1, 1), find(1, 2, 1), find(1, 1, 2)];
        assert_eq!(BTreeSet::from(all).len(), all.len());
        // Never changes: what was changed about a task is kept under it.
        assert_eq!(
            find(1, 1, 1).to_string(),
            "cfa32006a3e6e5e485408ca9dde1ecbf"
        );
    }
}
