//! Turns what a page sends about a task into a draft, and back.

use std::collections::BTreeSet;

use jiff::civil::Weekday;
use mentalibra_core::{
    household::{MemberId, NextStepId, ResponsibilityId},
    next_step::{NextStep, TaskTemplate},
    task::{Recurrence, Rhythm},
    task_draft::{RhythmDraft, TaskAssignment, TaskDraft, TaskDueDraft},
    task_occurrence::{LocalDue, TaskOccurrence},
};

use crate::dialog::{
    AssignmentInput, DueInput, NextStepInput, NextTaskInput, RhythmInput, RhythmUnit, TaskInput,
};

/// Spaces around the texts are left out. The page hands back identifiers it was given.
/// Anything else names nobody.
impl From<TaskInput> for TaskDraft {
    fn from(input: TaskInput) -> Self {
        // Always in the same order, whoever was tapped first.
        let person_ids = input.person_ids.iter();
        let person_ids: BTreeSet<_> = person_ids.filter_map(|id| MemberId::parse(id)).collect();
        Self {
            title: input.title.trim().to_owned(),
            visibility: input.visibility,
            responsibility_id: input
                .responsibility_id
                .and_then(|id| ResponsibilityId::parse(&id)),
            notes: input.notes.trim().to_owned(),
            assignee: input.assignee.and_then(|id| MemberId::parse(&id)),
            person_ids: person_ids.into_iter().collect(),
            due: input.due.map(Into::into),
            question: input.question.and_then(Into::into),
            next_steps: to_steps(input.next_steps),
        }
    }
}

/// `None` if it names somebody who cannot be: the page only hands back what it
/// was given. Spaces around the note are left out.
impl From<AssignmentInput> for Option<TaskAssignment> {
    fn from(input: AssignmentInput) -> Self {
        let assignee = input.assignee.as_deref().map(MemberId::parse);
        (assignee != Some(None)).then(|| TaskAssignment {
            number: input.key.number,
            assignee: assignee.flatten(),
            scope: input.scope,
            note: input.note.trim().to_owned(),
            is_urgent: input.is_urgent,
        })
    }
}

/// What the form begins with. Whoever takes care of it only this time is left
/// out.
impl From<&TaskOccurrence> for TaskInput {
    fn from(occurrence: &TaskOccurrence) -> Self {
        let TaskOccurrence { entry, due, .. } = occurrence;
        let task = &entry.task;
        let recurrence = task.due.as_ref().and_then(|due| due.recurrence.as_ref());
        Self {
            title: task.title.clone(),
            visibility: entry.visibility,
            responsibility_id: task.responsibility_id.map(|id| id.to_string()),
            notes: task.notes.clone(),
            assignee: task.assignee.map(|assignee| assignee.to_string()),
            person_ids: task.person_ids.iter().map(ToString::to_string).collect(),
            due: due.map(|LocalDue { date, time }| DueInput {
                date,
                time,
                rhythm: recurrence.map(Into::into),
            }),
            question: task.question.as_ref().map(Into::into),
            next_steps: to_inputs(&task.next_steps),
        }
    }
}

pub(crate) fn to_steps(inputs: Vec<NextStepInput>) -> Vec<NextStep> {
    inputs.into_iter().map(Into::into).collect()
}

pub(crate) fn to_inputs(steps: &[NextStep]) -> Vec<NextStepInput> {
    steps.iter().map(Into::into).collect()
}

/// A new step has no name yet: whoever saves it draws one.
impl From<NextStepInput> for NextStep {
    fn from(input: NextStepInput) -> Self {
        let template = match input {
            NextStepInput::CreateTask(template) => template,
            NextStepInput::EndSeries => return Self::EndSeries,
            NextStepInput::EndGroup => return Self::EndGroup,
        };
        let step_id = template.step_id.and_then(|id| NextStepId::parse(&id));
        Self::CreateTask(TaskTemplate {
            step_id: step_id.unwrap_or(NextStepId::from_bytes([0; 16])),
            title: template.title.trim().to_owned(),
            after_days: template.after_days,
            repeat_every_days: template.repeat_every_days,
            ends_after_days: template.ends_after_days,
            question: template.question.and_then(Into::into),
            next_steps: to_steps(template.next_steps),
        })
    }
}

impl From<&NextStep> for NextStepInput {
    fn from(step: &NextStep) -> Self {
        let template = match step {
            NextStep::CreateTask(template) => template,
            NextStep::EndSeries => return Self::EndSeries,
            NextStep::EndGroup => return Self::EndGroup,
        };
        Self::CreateTask(NextTaskInput {
            step_id: Some(template.step_id.to_string()),
            title: template.title.clone(),
            after_days: template.after_days,
            repeat_every_days: template.repeat_every_days,
            ends_after_days: template.ends_after_days,
            question: template.question.as_ref().map(Into::into),
            next_steps: to_inputs(&template.next_steps),
        })
    }
}

impl From<DueInput> for TaskDueDraft {
    fn from(input: DueInput) -> Self {
        Self {
            date: input.date,
            time: input.time,
            rhythm: input.rhythm.map(Into::into),
        }
    }
}

/// The same weekdays always come in the same order, whatever was tapped first.
impl From<RhythmInput> for RhythmDraft {
    fn from(input: RhythmInput) -> Self {
        let mut weekdays = input.weekdays;
        weekdays.sort_unstable();
        weekdays.dedup();
        let weekdays = weekdays.into_iter();
        Self {
            every: input.every,
            rhythm: match input.unit {
                RhythmUnit::Days => Rhythm::Days,
                RhythmUnit::Weeks => Rhythm::Weeks {
                    weekdays: weekdays
                        .filter_map(|day| Weekday::from_monday_one_offset(day).ok())
                        .collect(),
                },
                RhythmUnit::Months => Rhythm::Months,
                RhythmUnit::Years => Rhythm::Years,
            },
        }
    }
}

impl From<&Recurrence> for RhythmInput {
    fn from(recurrence: &Recurrence) -> Self {
        let (unit, weekdays) = match &recurrence.rhythm {
            Rhythm::Days => (RhythmUnit::Days, Vec::new()),
            Rhythm::Weeks { weekdays } => {
                let days = weekdays.iter().map(|day| day.to_monday_one_offset());
                let mut days: Vec<_> = days.collect();
                days.sort_unstable();
                (RhythmUnit::Weeks, days)
            }
            Rhythm::Months => (RhythmUnit::Months, Vec::new()),
            Rhythm::Years => (RhythmUnit::Years, Vec::new()),
        };
        Self {
            every: recurrence.every.get(),
            unit,
            weekdays,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use jiff::civil::date;

    use super::*;

    #[test]
    fn a_rhythm_comes_back_from_the_form_as_it_went_there() {
        let weekdays = |days: &[Weekday]| Rhythm::Weeks {
            weekdays: days.to_vec(),
        };
        let sorted = [Weekday::Monday, Weekday::Thursday, Weekday::Sunday];
        let [monday, thursday, sunday] = sorted;
        for (rhythm, expected) in [
            (Rhythm::Days, Rhythm::Days),
            (weekdays(&[thursday, sunday, monday]), weekdays(&sorted)),
            (Rhythm::Months, Rhythm::Months),
            (Rhythm::Years, Rhythm::Years),
        ] {
            let recurrence = Recurrence {
                start: date(2026, 12, 25),
                every: NonZeroU16::new(3).unwrap(),
                rhythm,
            };
            let draft = RhythmDraft::from(RhythmInput::from(&recurrence));
            assert_eq!(draft.every, 3);
            assert_eq!(draft.rhythm, expected);
        }
    }

    #[test]
    fn weekdays_that_do_not_exist_are_left_out() {
        let input = RhythmInput {
            every: 1,
            unit: RhythmUnit::Weeks,
            weekdays: vec![8, 7, 0, 7],
        };
        let sunday = Rhythm::Weeks {
            weekdays: vec![Weekday::Sunday],
        };
        assert_eq!(RhythmDraft::from(input).rhythm, sunday);
    }
}
