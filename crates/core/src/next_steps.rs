//! What follows from everything that was done.

use std::collections::BTreeSet;

use crate::{
    completion_rules::CompletionRules,
    next_step::{NextStep, StepAfterCompletion, TaskOrigin},
    question::{Answer, Question},
    task::Task,
    task_draft::TaskEntry,
};

/// Looks at the completions that count, never at the form as it is now:
/// nothing follows that nobody saw when they did the task.
#[derive(Debug)]
pub(crate) struct NextSteps;

impl NextSteps {
    /// What follows from this answer. Nothing does if it belongs to another
    /// question.
    pub fn choose(question: &Question, answer: &Answer) -> Vec<NextStep> {
        let steps = match (question, answer) {
            (Question::YesNo { on_yes, .. }, Answer::Yes) => on_yes,
            (Question::YesNo { on_no, .. }, Answer::No) => on_no,
            (Question::Size { on_new, .. }, Answer::NewSize { .. }) => on_new,
            _ => return Vec::new(),
        };
        steps.clone()
    }

    /// The tasks that follow from this one, for each time it was done.
    pub fn list(task: &Task) -> Vec<StepAfterCompletion> {
        let completions = CompletionRules::select_settled(&task.completions);
        let steps = completions.into_iter().flat_map(|completion| {
            let steps = completion.next_steps.clone().into_iter();
            steps.filter_map(move |step| match step {
                NextStep::CreateTask(template) => Some(StepAfterCompletion {
                    origin: TaskOrigin {
                        task_id: task.task_id,
                        number: completion.number,
                    },
                    template,
                    completion: completion.clone(),
                    responsibility_id: task.responsibility_id,
                    assignee: task.assignee,
                    person_ids: task.person_ids.clone(),
                }),
                NextStep::EndSeries | NextStep::EndGroup => None,
            })
        });
        steps.collect()
    }

    /// The same tasks, with a mark on those that something has ended. Undoing
    /// it takes the mark away.
    pub fn mark_ends(mut entries: Vec<TaskEntry>) -> Vec<TaskEntry> {
        let mut ended_groups: BTreeSet<TaskOrigin> = BTreeSet::new();
        for TaskEntry { task, is_ended, .. } in &mut entries {
            let completions = CompletionRules::select_settled(&task.completions);
            let steps = || completions.iter().flat_map(|it| &it.next_steps);
            if steps().any(|step| *step == NextStep::EndGroup) {
                *is_ended = true;
                ended_groups.extend(task.origin);
            }
            *is_ended |= steps().any(|step| *step == NextStep::EndSeries);
        }
        for TaskEntry { task, is_ended, .. } in &mut entries {
            *is_ended |= task.origin.is_some_and(|it| ended_groups.contains(&it));
        }
        entries
    }
}
