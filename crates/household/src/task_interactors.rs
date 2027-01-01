//! What the task page can do.

use std::path::Path;

use jiff::civil::Date;
use mentalibra_core::{
    answer_rules::{AnswerProblem, AnswerRules},
    due_factory::DueFactory,
    hand_over::HandOverStep,
    household::{DeviceId, OfferId, TaskId, Timestamp},
    local_time::LocalTime,
    membership::Membership,
    next_step_update::NextStepUpdate,
    responsibility::Refusal,
    season::SeasonChoice,
    season_dates::SeasonDates,
    task::Task,
    task_completions::TaskCompletions,
    task_draft::{
        EditProblem, EditStep, TaskAssignment, TaskDraft, TaskEdit, TaskEntry, TaskProblem,
    },
    task_entries::TaskEntries,
    task_factory::TaskFactory,
    task_occurrence::TaskOccurrence,
    task_occurrences::TaskOccurrences,
    task_offer::TaskOffer,
    task_offer_factory::TaskOfferFactory,
    task_offer_rules::TaskOfferRules,
    task_pause_factory::TaskPauseFactory,
    task_rules::TaskRules,
    task_update::TaskUpdate,
    visibility::Visibility,
};
use mentalibra_store::{
    area_store::AreaStore, household_file_provider::HouseholdFileProvider, save_error::SaveError,
    secret_provider::SecretProvider,
};
use serde::Serialize;

use crate::{
    area_changes::AreaChanges,
    clock_provider::ClockProvider,
    dialog::{
        AnswerChoiceInput, AnswerInput, AnswerTaskOutcome, AssignTaskOutcome, AssignmentInput,
        OccurrenceKey, PostponeTaskOutcome, TaskEditInput, TaskFilter, TaskInput,
        TaskOfferAnswerInput, TaskOfferKey, TasksSummary,
    },
    hand_over_mapping::shorten_note,
    household_follow_ups::HouseholdFollowUps,
    household_lists::HouseholdLists,
    household_persons::HouseholdPersons,
    household_sizes::HouseholdSizes,
    household_tasks::{ChangeTaskOutcome, EditTaskOutcome, HouseholdTasks, SaveTaskOutcome},
    list_overview::ListOverview,
    member_names::MemberNames,
    session::Session,
    size_overview::SizeOverview,
    sync_notices::SyncNotices,
    sync_queue::SyncQueue,
    task_overview::TaskOverview,
};

/// Occurrences are counted from 1.
const FIRST: u32 = 1;

/// How creating a task ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum CreateTaskOutcome {
    Saved,
    Invalid(TaskProblem),
    /// The page asks for the app PIN and tries again.
    PrivateAreaLocked,
    /// What it should belong to is in the trash by now.
    ResponsibilityMissing,
}

impl From<ChangeTaskOutcome> for AnswerTaskOutcome {
    fn from(outcome: ChangeTaskOutcome) -> Self {
        match outcome {
            ChangeTaskOutcome::Saved => Self::Saved,
            ChangeTaskOutcome::Missing => Self::Missing,
        }
    }
}

impl From<AnswerProblem> for AnswerTaskOutcome {
    fn from(problem: AnswerProblem) -> Self {
        match problem {
            AnswerProblem::Missing => Self::Missing,
            AnswerProblem::OutOfDate => Self::OutOfDate,
            AnswerProblem::Invalid(problem) => Self::Invalid(problem),
        }
    }
}

/// Shows, creates, completes and deletes tasks.
#[derive(Debug)]
pub struct TaskInteractors {
    session: Session,
    persons: HouseholdPersons,
    tasks: HouseholdTasks,
    lists: HouseholdLists,
    sizes: HouseholdSizes,
    follow_ups: HouseholdFollowUps,
}

impl TaskInteractors {
    /// Works on the household in `folder` that is open in `session`.
    pub fn new(
        folder: &Path,
        session: Session,
        sync_queue: SyncQueue,
        notices: SyncNotices,
    ) -> Self {
        let areas = AreaStore::new(HouseholdFileProvider::new(folder));
        let area_changes = AreaChanges::new(session.clone(), areas, sync_queue, notices);
        Self {
            persons: HouseholdPersons::new(session.clone(), area_changes.clone()),
            tasks: HouseholdTasks::new(session.clone(), area_changes.clone()),
            sizes: HouseholdSizes::new(session.clone(), area_changes.clone()),
            lists: HouseholdLists::new(session.clone(), area_changes.clone()),
            follow_ups: HouseholdFollowUps::new(area_changes),
            session,
        }
    }

    /// Removes the old copies of tasks that were moved, as soon as the private
    /// area is open: until then the others may still see one.
    pub fn tidy_up(&self) {
        // If it fails, the list of tasks tries again.
        let _ = self.tasks.finish_moves();
    }

    /// # Panics
    /// If the household is locked.
    pub fn show_tasks(&self, filter: TaskFilter) -> TasksSummary {
        self.tidy_up();
        let local_time = ClockProvider::read_local_time();
        let occurrences = TaskOccurrences::list(self.tasks.list(), &local_time);
        let persons = self.persons.list_names();
        let names = MemberNames {
            persons: &persons,
            membership: &self.persons.find_membership(),
        };
        let mut rows = TaskOverview::build(filter, occurrences, names, &local_time);
        let mut origins = ListOverview::list_origins(self.lists.list());
        for row in &mut rows {
            row.list = origins.remove(&row.task_id);
        }
        SizeOverview::name_latest(rows.iter_mut(), &self.sizes.list());
        TasksSummary {
            filter,
            rows,
            persons,
            is_private_area_open: self.session.is_private_area_open(),
        }
    }

    /// # Panics
    /// If the household is locked.
    pub fn create_task(&self, input: TaskInput) -> Result<CreateTaskOutcome, SaveError> {
        let mut draft = TaskDraft::from(input);
        if let Err(problem) = TaskRules::check(&draft) {
            return Ok(CreateTaskOutcome::Invalid(problem));
        }
        name_steps(None, &mut draft);
        let local_time = ClockProvider::read_local_time();
        let due = draft.due.as_ref();
        let due = due.map(|due| DueFactory::create(due, FIRST, &local_time));
        let due = match due.transpose() {
            Ok(due) => due,
            Err(problem) => return Ok(CreateTaskOutcome::Invalid(problem.into())),
        };
        let entry = TaskFactory::create(
            draft,
            due,
            &self.persons.find_membership(),
            SecretProvider::draw_task_id(),
            SecretProvider::draw_offer_ids().offer_id,
            &local_time,
        );
        let entry = match entry {
            Ok(entry) => entry,
            Err(problem) => return Ok(CreateTaskOutcome::Invalid(problem)),
        };
        Ok(match self.tasks.save(&entry)? {
            SaveTaskOutcome::Saved => CreateTaskOutcome::Saved,
            SaveTaskOutcome::PrivateAreaLocked => CreateTaskOutcome::PrivateAreaLocked,
            SaveTaskOutcome::ResponsibilityMissing => CreateTaskOutcome::ResponsibilityMissing,
        })
    }

    /// Changes what was changed on the form, and nothing else. If somebody
    /// else may see the task from now on or nobody else any more, it moves to
    /// the other area.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn edit_task(&self, input: TaskEditInput) -> Result<EditTaskOutcome, SaveError> {
        let TaskEditInput { key, before, after } = input;
        let Some(task_id) = TaskId::parse(&key.task_id) else {
            return Ok(EditTaskOutcome::Missing);
        };
        let mut edit = TaskEdit {
            number: key.number,
            before: before.into(),
            after: after.into(),
        };
        name_steps(Some(&edit.before), &mut edit.after);
        let local_time = ClockProvider::read_local_time();
        let membership = self.persons.find_membership();
        let mut others = membership.member_ids.clone();
        others.remove(&membership.me);
        let ids = SecretProvider::draw_offer_ids();
        let visibilities = [edit.before.visibility, edit.after.visibility];
        self.tasks.edit(task_id, visibilities, |entry| {
            let occurrence = TaskOccurrences::find(entry, &local_time);
            let current = TaskInput::from(&occurrence).into();
            match TaskRules::check_edit(&occurrence, &edit, &current, &others)? {
                EditStep::Apply => {
                    TaskUpdate::apply(&occurrence, &edit, &membership, ids, &local_time)
                        .map_err(EditProblem::Invalid)
                }
                EditStep::AlreadyDone => Ok(occurrence.entry),
            }
        })
    }

    /// Moves a task to the trash.
    pub fn delete_task(&self, key: &OccurrenceKey) -> Result<ChangeTaskOutcome, SaveError> {
        let local_time = ClockProvider::read_local_time();
        change_task(&self.tasks, key, |entry| {
            Some(TaskUpdate::trash(entry.task, &local_time))
        })
    }

    /// Brings a task back from the trash.
    pub fn restore_task(&self, key: &OccurrenceKey) -> Result<ChangeTaskOutcome, SaveError> {
        change_task(&self.tasks, key, |entry| {
            Some(TaskUpdate::restore(entry.task))
        })
    }

    /// Records that this occurrence is done, by whoever uses this device. The
    /// next one follows from it.
    ///
    /// # Panics
    /// If the household does not know this device. It cannot be open then.
    pub fn complete_task(&self, key: &OccurrenceKey) -> Result<ChangeTaskOutcome, SaveError> {
        let local_time = ClockProvider::read_local_time();
        let me = self.persons.find_own();
        let device_id = self.session.read_locked_keyring().device_id;
        change_task(&self.tasks, key, |entry| {
            TaskCompletions::complete(entry, key.number, &local_time, me, device_id)
        })
    }

    /// Answers the question of a task as the page showed it. What follows is
    /// kept with the answer.
    ///
    /// # Panics
    /// If the household does not know this device. It cannot be open then.
    pub fn answer_task(&self, input: AnswerInput) -> Result<AnswerTaskOutcome, SaveError> {
        let key = input.key.clone();
        let Some((shown, answer)) = input.into() else {
            return Ok(AnswerTaskOutcome::OutOfDate);
        };
        let local_time = ClockProvider::read_local_time();
        let me = self.persons.find_own();
        let device_id = self.session.read_locked_keyring().device_id;
        let mut refused = None;
        let outcome = change_task(&self.tasks, &key, |entry| {
            let occurrence = TaskOccurrences::find(entry.clone(), &local_time);
            let checked = AnswerRules::check(&occurrence, key.number, &shown, &answer);
            checked.map_err(|problem| refused = Some(problem)).ok()?;
            TaskCompletions::answer(entry, key.number, &answer, &local_time, me, device_id)
        })?;
        Ok(refused.map_or_else(|| outcome.into(), Into::into))
    }

    /// Decides which of several answers is right, also for an earlier
    /// occurrence.
    pub fn choose_answer(&self, input: &AnswerChoiceInput) -> Result<AnswerTaskOutcome, SaveError> {
        let AnswerChoiceInput { key, .. } = input;
        let Some(chosen) = DeviceId::parse(&input.device_id) else {
            return Ok(AnswerTaskOutcome::Missing);
        };
        let shown = input.shown.iter().filter_map(|answer| {
            let unix_millis = answer.answered_at.parse().ok()?;
            let device_id = DeviceId::parse(&answer.device_id)?;
            Some((device_id, Timestamp { unix_millis }))
        });
        let shown: Vec<_> = shown.collect();
        let local_time = ClockProvider::read_local_time();
        let device_id = self.session.read_locked_keyring().device_id;
        let mut refused = None;
        let outcome = change_task(&self.tasks, key, |entry| {
            let occurrence = TaskOccurrences::find(entry, &local_time);
            let chosen = AnswerRules::check_choice(&occurrence, key.number, chosen, &shown);
            let chosen = chosen.cloned();
            let chosen = chosen.map_err(|problem| refused = Some(problem)).ok()?;
            Some(TaskUpdate::settle(occurrence.entry.task, chosen, device_id))
        })?;
        Ok(refused.map_or_else(|| outcome.into(), Into::into))
    }

    /// Takes back that this occurrence was done.
    pub fn reopen_task(&self, key: &OccurrenceKey) -> Result<ChangeTaskOutcome, SaveError> {
        let local_time = ClockProvider::read_local_time();
        change_task(&self.tasks, key, |entry| {
            TaskCompletions::reopen(entry, key.number, &local_time)
        })
    }

    /// Gives a shared task to somebody else, or to nobody yet, for this
    /// occurrence or for good. Whoever has a say is asked first.
    pub fn assign_task(&self, input: AssignmentInput) -> Result<AssignTaskOutcome, SaveError> {
        let key = input.key.clone();
        let Some(assignment) = Option::<TaskAssignment>::from(input) else {
            return Ok(AssignTaskOutcome::Missing);
        };
        let ids = SecretProvider::draw_offer_ids();
        let local_time = ClockProvider::read_local_time();
        let membership = self.persons.find_membership();
        let mut assigned = AssignTaskOutcome::Saved;
        let outcome = change_task(&self.tasks, &key, |entry| {
            let occurrence = TaskOccurrences::find(entry, &local_time);
            Some(
                match TaskOfferRules::decide(&occurrence, &assignment, &membership)? {
                    HandOverStep::AtOnce => {
                        TaskUpdate::assign(occurrence.entry, &assignment, ids.assignment_id)
                    }
                    step @ HandOverStep::NeedsAnswer { .. } => {
                        assigned = AssignTaskOutcome::Offered;
                        let offer = TaskOfferFactory::create(
                            &occurrence,
                            &assignment,
                            step,
                            membership.me,
                            ids.offer_id,
                            local_time.now,
                        )?;
                        TaskUpdate::offer(occurrence.entry.task, offer)
                    }
                },
            )
        })?;
        Ok(match outcome {
            ChangeTaskOutcome::Saved => assigned,
            ChangeTaskOutcome::Missing => AssignTaskOutcome::Missing,
        })
    }

    /// Answers the offer the page showed. Any other one stays as it is.
    pub fn answer_task_offer(
        &self,
        input: &TaskOfferAnswerInput,
    ) -> Result<ChangeTaskOutcome, SaveError> {
        let refusal = Refusal {
            at: ClockProvider::read_local_time().now,
            note: shorten_note(input.note.trim()),
        };
        let assignment_id = SecretProvider::draw_assignment_id();
        let find = TaskOfferRules::find_asked;
        self.change_offer(&input.offer, find, |entry, offer| {
            if !input.is_accepted {
                return TaskUpdate::decline(entry.task, offer.offer_id, &refusal);
            }
            let assignment = TaskAssignment {
                number: offer.number,
                assignee: Some(offer.to),
                scope: offer.scope,
                note: offer.note,
                is_urgent: offer.is_urgent,
            };
            TaskUpdate::assign(entry, &assignment, assignment_id)
        })
    }

    /// Leaves an open task of mine alone for as long as its responsibility
    /// says. Nobody else sees that.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn postpone_task(&self, key: &OccurrenceKey) -> Result<PostponeTaskOutcome, SaveError> {
        let local_time = ClockProvider::read_local_time();
        let pause = self.find_waiting(key, &local_time).and_then(|occurrence| {
            let days = occurrence.entry.responsibility.as_ref()?.follow_up_days;
            TaskPauseFactory::create(&occurrence, days, local_time.today)
        });
        let Some(pause) = pause else {
            return Ok(PostponeTaskOutcome::Missing);
        };
        Ok(if self.follow_ups.save_pause(&pause)? {
            PostponeTaskOutcome::Saved
        } else {
            PostponeTaskOutcome::NotAvailable
        })
    }

    /// A day for the form, which can still be changed there.
    pub fn suggest_season_date(&self, choice: SeasonChoice) -> Date {
        SeasonDates::suggest(choice, &ClockProvider::read_local_time())
    }

    /// An open task of mine that I would be asked about again.
    fn find_waiting(&self, key: &OccurrenceKey, local_time: &LocalTime) -> Option<TaskOccurrence> {
        let task_id = TaskId::parse(&key.task_id)?;
        let entry = TaskEntries::find(self.tasks.list(), task_id)?;
        let occurrence = TaskOccurrences::find(entry, local_time);
        TaskRules::can_postpone(&occurrence, key.number, self.persons.find_own())
            .then_some(occurrence)
    }

    /// Takes back my own offer, or puts it away after somebody declined. From
    /// then on, it counts anew how long the task has been waiting.
    pub fn withdraw_task_offer(&self, key: &TaskOfferKey) -> Result<ChangeTaskOutcome, SaveError> {
        // First, so that nobody is asked again in between. Not if the page is
        // out of date: then nothing must change.
        let local_time = ClockProvider::read_local_time();
        let waiting = self.find_waiting(&key.key, &local_time);
        let membership = self.persons.find_membership();
        let is_mine = |it: &TaskOccurrence| {
            let offer_id = OfferId::parse(&key.offer_id);
            offer_id.is_some_and(|id| TaskOfferRules::find_own(it, id, &membership).is_some())
        };
        let waiting = waiting.filter(is_mine);
        let begin_anew = |it| TaskPauseFactory::create(&it, 0, local_time.today);
        if let Some(pause) = waiting.and_then(begin_anew) {
            self.follow_ups.save_pause(&pause)?;
        }
        self.change_offer(key, TaskOfferRules::find_own, |entry, _| {
            TaskUpdate::withdraw(entry.task)
        })
    }

    fn change_offer(
        &self,
        key: &TaskOfferKey,
        find: FindTaskOffer,
        change: impl FnOnce(TaskEntry, TaskOffer) -> Task,
    ) -> Result<ChangeTaskOutcome, SaveError> {
        let membership = self.persons.find_membership();
        let local_time = ClockProvider::read_local_time();
        change_task(&self.tasks, &key.key, |entry| {
            let occurrence = TaskOccurrences::find(entry, &local_time);
            let offer_id = OfferId::parse(&key.offer_id)?;
            let offer = find(&occurrence, offer_id, &membership)?.clone();
            Some(change(occurrence.entry, offer))
        })
    }
}

/// Finds an offer for an occurrence.
type FindTaskOffer = for<'a> fn(&'a TaskOccurrence, OfferId, &Membership) -> Option<&'a TaskOffer>;

/// Steps that were changed or are new get a name of their own.
pub(crate) fn name_steps(before: Option<&TaskDraft>, after: &mut TaskDraft) {
    let draw_id = &mut SecretProvider::draw_next_step_id;
    let steps = std::mem::take(&mut after.next_steps);
    let former = before.map_or(&[][..], |before| &before.next_steps);
    after.next_steps = NextStepUpdate::renew(former, steps, draw_id);
    let former = before.and_then(|before| before.question.as_ref());
    let question = after.question.take();
    after.question = question.map(|it| NextStepUpdate::renew_question(former, it, draw_id));
}

/// The page hands back what it was given. Anything else is no task.
fn change_task(
    tasks: &HouseholdTasks,
    key: &OccurrenceKey,
    change: impl FnOnce(TaskEntry) -> Option<Task>,
) -> Result<ChangeTaskOutcome, SaveError> {
    let visibility = if key.is_private {
        Visibility::Private
    } else {
        Visibility::Shared
    };
    match TaskId::parse(&key.task_id) {
        Some(task_id) => tasks.change(task_id, visibility, change),
        None => Ok(ChangeTaskOutcome::Missing),
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, fs, num::NonZeroU16};

    use jiff::civil::{date, time};
    use mentalibra_core::{
        next_step::NextStep,
        question::{Answer, Question},
        season::Season,
        size::{SizeKind, SizeProblem},
        task::{Completion, Recurrence, Rhythm, TaskDue},
        task_draft::AssignmentScope,
    };

    use super::*;
    use crate::{
        dialog::{
            AnswerValue, DueInput, NextStepInput, NextTaskInput, QuestionInput, RhythmInput,
            RhythmUnit, ShownAnswer, TaskGroup,
        },
        setup_interactors::test_data::*,
    };

    /// A founded household, open in the session.
    fn founded() -> (TestDevice, Session, TaskInteractors) {
        let device = TestDevice::new();
        let session = Session::default();
        device
            .launch_app(&session)
            .create_household(&draft(), PIN)
            .unwrap();
        let interactors = TaskInteractors::new(
            device.folder.path(),
            session.clone(),
            unheard_queue(),
            SyncNotices::default(),
        );
        (device, session, interactors)
    }

    fn key(task_id: &str, number: u32) -> OccurrenceKey {
        OccurrenceKey {
            task_id: task_id.into(),
            number,
            is_private: false,
        }
    }

    fn input(title: &str, visibility: Visibility) -> TaskInput {
        TaskInput {
            question: None,
            notes: String::new(),
            title: title.into(),
            visibility,
            assignee: None,
            responsibility_id: None,
            person_ids: Vec::new(),
            due: None,
            next_steps: Vec::new(),
        }
    }

    #[test]
    fn a_season_suggests_a_day_that_is_not_over() {
        let (_device, _session, interactors) = founded();
        let before_winter = SeasonChoice {
            season: Season::Winter,
            months_before: 2,
        };
        let day = interactors.suggest_season_date(before_winter);
        assert_eq!((day.month(), day.day()), (10, 1));
        assert!(day >= ClockProvider::read_local_time().today);
    }

    #[test]
    fn a_created_task_is_shown_with_everything_that_was_typed() {
        let (_device, _session, interactors) = founded();
        let me = interactors.show_tasks(TaskFilter::All).persons.remove(0);
        assert!(me.is_me);
        let typed = TaskInput {
            assignee: Some(me.person_id.clone()),
            responsibility_id: None,
            person_ids: vec![me.person_id.clone(), "nobody".into()],
            due: Some(DueInput {
                date: date(9999, 1, 1),
                time: Some(time(17, 30, 0, 0)),
                rhythm: None,
            }),
            ..input("  Buy shoes ", Visibility::Shared)
        };
        let outcome = interactors.create_task(typed).unwrap();
        assert_eq!(outcome, CreateTaskOutcome::Saved);
        let summary = interactors.show_tasks(TaskFilter::Mine);
        assert_eq!(summary.filter, TaskFilter::Mine);
        assert!(summary.is_private_area_open);
        let row = &summary.rows[0];
        assert_eq!(row.title, "Buy shoes");
        assert_eq!(row.assignee_name.as_ref(), Some(&me.name));
        assert_eq!(row.person_names, [me.name]);
        assert_eq!(row.date, Some(date(9999, 1, 1)));
        assert_eq!(row.time, Some(time(17, 30, 0, 0)));
        assert_eq!(row.group, TaskGroup::Later);
    }

    #[test]
    fn the_form_of_the_page_is_understood() {
        let typed = r#"{"title":"Buy shoes","visibility":"Shared","assignee":null,"notes":"Size 31",
            "person_ids":[],"due":{"date":"2026-12-24","time":"17:30",
            "rhythm":{"every":2,"unit":"Weeks","weekdays":[1,4]}},
            "question":{"kind":"YesNo","value":{"on_yes":[{"kind":"EndSeries"}],"on_no":[]}},
            "next_steps":[{"kind":"CreateTask","value":{"step_id":null,"title":"Sold?",
            "after_days":7,"repeat_every_days":7,"ends_after_days":null,"question":null,
            "next_steps":[{"kind":"EndGroup"}]}}]}"#;
        let typed: TaskInput = serde_json::from_str(typed).unwrap();
        let due = DueInput {
            date: date(2026, 12, 24),
            time: Some(time(17, 30, 0, 0)),
            rhythm: Some(RhythmInput {
                every: 2,
                unit: RhythmUnit::Weeks,
                weekdays: vec![1, 4],
            }),
        };
        assert_eq!(typed.due, Some(due));
        assert_eq!(typed.notes, "Size 31");
        assert_eq!(typed.next_steps, [ask_whether_sold()]);
        let question = QuestionInput::YesNo {
            on_yes: vec![NextStepInput::EndSeries],
            on_no: Vec::new(),
        };
        assert_eq!(typed.question, Some(question));
    }

    fn ask_whether_sold() -> NextStepInput {
        NextStepInput::CreateTask(NextTaskInput {
            step_id: None,
            title: "Sold?".into(),
            after_days: 7,
            repeat_every_days: NonZeroU16::new(7),
            ends_after_days: None,
            question: None,
            next_steps: vec![NextStepInput::EndGroup],
        })
    }

    #[test]
    fn a_question_about_a_size_is_answered_as_it_was_shown() {
        let (_device, _session, interactors) = founded();
        let me = interactors.show_tasks(TaskFilter::All).persons.remove(0);
        let NextStepInput::CreateTask(buy) = ask_whether_sold() else {
            unreachable!()
        };
        let buy = NextTaskInput {
            title: "Buy shoes in {value}".into(),
            next_steps: Vec::new(),
            ..buy
        };
        let question = QuestionInput::Size {
            person_id: me.person_id,
            size: SizeKind::Shoes,
            on_new: vec![NextStepInput::CreateTask(buy)],
        };
        let typed = TaskInput {
            question: Some(question.clone()),
            ..input("Do the shoes fit?", Visibility::Shared)
        };
        interactors.create_task(typed.clone()).unwrap();
        let private = TaskInput {
            visibility: Visibility::Private,
            ..typed
        };
        let outcome = interactors.create_task(private).unwrap();
        let expected = CreateTaskOutcome::Invalid(TaskProblem::SizeQuestionPrivate);
        assert_eq!(outcome, expected);

        let row = interactors.show_tasks(TaskFilter::All).rows.remove(0);
        assert_eq!((&row.latest_size, &row.dispute), (&None, &None));
        let answer = |shown: &QuestionInput, value: &str| {
            let input = AnswerInput {
                key: key(&row.task_id, 1),
                shown: shown.clone(),
                answer: AnswerValue::NewSize(value.into()),
            };
            interactors.answer_task(input).unwrap()
        };
        // A step has a name by now, so this is no longer what it was.
        assert_eq!(answer(&question, "31"), AnswerTaskOutcome::OutOfDate);
        let yes_no = QuestionInput::YesNo {
            on_yes: Vec::new(),
            on_no: Vec::new(),
        };
        assert_eq!(answer(&yes_no, "31"), AnswerTaskOutcome::OutOfDate);
        let shown = row.draft.question.clone().unwrap();
        let missing = AnswerTaskOutcome::Invalid(SizeProblem::ValueMissing);
        assert_eq!(answer(&shown, " "), missing);
        let ticked = interactors.complete_task(&key(&row.task_id, 1)).unwrap();
        assert_eq!(ticked, ChangeTaskOutcome::Missing);
        assert_eq!(answer(&shown, " 31 "), AnswerTaskOutcome::Saved);
        assert_eq!(answer(&shown, "32"), AnswerTaskOutcome::Missing);

        let rows = interactors.show_tasks(TaskFilter::All).rows;
        assert_eq!(rows[0].title, "Buy shoes in 31");
        let done = interactors.show_tasks(TaskFilter::Done).rows.remove(0);
        let said = Some(AnswerValue::NewSize("31".into()));
        assert_eq!(done.completion.unwrap().answer, said);
        assert_eq!(done.latest_size.as_deref(), Some("31"));
    }

    #[test]
    fn somebody_chooses_between_two_answers() {
        let (_device, _session, interactors) = founded();
        let task_id = TaskId::from_bytes([7; 16]);
        let me = interactors.persons.find_own();
        // What was done long ago is not in the list any more.
        let today = ClockProvider::read_local_time().today;
        let said = |device: u8, answer, next_steps| Completion {
            number: 1,
            device_id: DeviceId::from_bytes([device; 16]),
            due: None,
            at: Timestamp { unix_millis: 5 },
            on: today,
            completed_by: me,
            answer: Some(answer),
            next_steps,
        };
        let mut entry = recurring(Visibility::Shared);
        entry.task.task_id = task_id;
        entry.task.due = None;
        entry.task.question = Some(Question::YesNo {
            on_yes: Vec::new(),
            on_no: Vec::new(),
        });
        entry.task.completions = vec![
            said(1, Answer::Yes, vec![NextStep::EndSeries]),
            said(2, Answer::No, vec![]),
        ];
        interactors.tasks.save(&entry).unwrap();
        let rows = || interactors.show_tasks(TaskFilter::All).rows;
        let dispute = rows()[0].dispute.clone().unwrap();
        assert_eq!(dispute.number, 1);
        let answers = dispute.answers.iter().map(|it| it.answer.clone());
        let expected = [AnswerValue::Yes, AnswerValue::No];
        assert_eq!(answers.collect::<Vec<_>>(), expected);
        assert!(dispute.answers.iter().all(|it| it.answered_by.is_some()));
        let ids = dispute.answers.iter().map(|it| it.device_id.clone());
        let ids: Vec<_> = ids.collect();
        let choose_at = |device_id: &str, shown: &[String], answered_at: &str| {
            let shown = shown.iter().map(|device_id| ShownAnswer {
                device_id: device_id.clone(),
                answered_at: answered_at.into(),
            });
            let input = AnswerChoiceInput {
                key: key(&task_id.to_string(), 1),
                device_id: device_id.into(),
                shown: shown.collect(),
            };
            interactors.choose_answer(&input).unwrap()
        };
        let answered_at = &dispute.answers[0].answered_at;
        let choose = |device_id: &str, shown: &[String]| choose_at(device_id, shown, answered_at);
        assert_eq!(choose("odd", &ids), AnswerTaskOutcome::Missing);
        assert_eq!(choose(&ids[1], &ids[1..]), AnswerTaskOutcome::OutOfDate);
        let earlier = choose_at(&ids[1], &ids, "4");
        assert_eq!(earlier, AnswerTaskOutcome::OutOfDate);
        assert_eq!(choose(&ids[1], &ids), AnswerTaskOutcome::Saved);
        assert_eq!(rows(), []);
        assert_eq!(choose(&ids[1], &ids), AnswerTaskOutcome::Missing);
        let done = interactors.show_tasks(TaskFilter::Done).rows.remove(0);
        assert_eq!(done.completion.unwrap().answer, Some(AnswerValue::No));
    }

    #[test]
    fn whatever_follows_from_a_task_shows_up_once_it_is_done() {
        let (_device, _session, interactors) = founded();
        let typed = TaskInput {
            next_steps: vec![ask_whether_sold(), ask_whether_sold()],
            ..input("List the bike", Visibility::Shared)
        };
        interactors.create_task(typed).unwrap();
        let rows = || interactors.show_tasks(TaskFilter::All).rows;
        let row = rows().remove(0);
        let step_ids = |input: &TaskInput| {
            let steps = input.next_steps.iter();
            let ids = steps.filter_map(|step| match step {
                NextStepInput::CreateTask(template) => template.step_id.clone(),
                _ => None,
            });
            ids.collect::<Vec<_>>()
        };
        let ids = step_ids(&row.draft);
        assert_eq!(ids.len(), 2);
        assert_ne!(ids[0], ids[1], "each has a name of its own");
        assert!(!row.follows_task);

        // Changing one of them leaves the other as it was.
        let mut after = row.draft.clone();
        let NextStepInput::CreateTask(step) = &mut after.next_steps[1] else {
            panic!("it is a task");
        };
        step.title = "  Price fine? ".into();
        let edit = TaskEditInput {
            key: key(&row.task_id, 1),
            before: row.draft,
            after,
        };
        let edited = interactors.edit_task(edit).unwrap();
        assert_eq!(edited, EditTaskOutcome::Saved);
        let changed = step_ids(&rows()[0].draft);
        assert_eq!(changed[0], ids[0]);
        assert_ne!(changed[1], ids[1]);

        let done = interactors.complete_task(&key(&row.task_id, 1)).unwrap();
        assert_eq!(done, ChangeTaskOutcome::Saved);
        let mut next = rows();
        next.sort_by(|one, other| one.title.cmp(&other.title));
        let titles = next.iter().map(|row| row.title.as_str());
        assert_eq!(titles.collect::<Vec<_>>(), ["Price fine?", "Sold?"]);
        assert!(next.iter().all(|row| row.follows_task && row.is_recurring));
        // Sold: nothing is left to do.
        interactors
            .complete_task(&key(&next[1].task_id, 1))
            .unwrap();
        assert_eq!(rows(), []);
    }

    #[test]
    fn a_task_without_a_title_is_not_saved() {
        let (_device, _session, interactors) = founded();
        let outcome = interactors
            .create_task(input(" ", Visibility::Shared))
            .unwrap();
        let missing = CreateTaskOutcome::Invalid(TaskProblem::TitleMissing);
        assert_eq!(outcome, missing);
        assert_eq!(interactors.show_tasks(TaskFilter::All).rows, []);
    }

    #[test]
    fn a_private_task_is_mine_and_needs_the_open_private_area() {
        let (_device, session, interactors) = founded();
        let create = || {
            interactors
                .create_task(input("Buy a present", Visibility::Private))
                .unwrap()
        };
        assert_eq!(create(), CreateTaskOutcome::Saved);
        let rows = interactors.show_tasks(TaskFilter::Mine).rows;
        assert!(rows[0].is_private && rows[0].assignee_name.is_some());

        session.forget_private_area();
        assert_eq!(create(), CreateTaskOutcome::PrivateAreaLocked);
        let summary = interactors.show_tasks(TaskFilter::All);
        assert_eq!(summary.rows, []);
        assert!(!summary.is_private_area_open);
    }

    #[test]
    fn a_form_that_is_out_of_date_shares_nothing() {
        let (_device, _session, interactors) = founded();
        interactors
            .create_task(input("Buy shoes", Visibility::Private))
            .unwrap();
        let row = || interactors.show_tasks(TaskFilter::All).rows.remove(0);
        let shown = row();
        let edit = |before: &TaskInput, title: &str, visibility| {
            let input = TaskEditInput {
                key: OccurrenceKey {
                    is_private: true,
                    ..key(&shown.task_id, 1)
                },
                before: before.clone(),
                after: TaskInput {
                    visibility,
                    title: title.into(),
                    ..before.clone()
                },
            };
            interactors.edit_task(input).unwrap()
        };
        // Meanwhile it becomes a secret, on another own device for example.
        let outcome = edit(&shown.draft, "Buy a present", Visibility::Private);
        assert_eq!(outcome, EditTaskOutcome::Saved);
        let outcome = edit(&shown.draft, "Buy shoes", Visibility::Shared);
        assert_eq!(outcome, EditTaskOutcome::Missing);
        assert!(row().is_private);
        // With the present form it works.
        let outcome = edit(&row().draft, "Go to town", Visibility::Shared);
        assert_eq!(outcome, EditTaskOutcome::Saved);
        assert!(!row().is_private);
    }

    #[test]
    fn sharing_again_with_the_same_form_changes_nothing_any_more() {
        let (_device, _session, interactors) = founded();
        interactors
            .create_task(input("Buy shoes", Visibility::Private))
            .unwrap();
        let row = || interactors.show_tasks(TaskFilter::All).rows.remove(0);
        let shown = row();
        let edit = |before: &TaskInput, title: &str| {
            interactors
                .edit_task(TaskEditInput {
                    key: OccurrenceKey {
                        is_private: before.visibility == Visibility::Private,
                        ..key(&shown.task_id, 1)
                    },
                    before: before.clone(),
                    after: input(title, Visibility::Shared),
                })
                .unwrap()
        };
        // The page hears of the first try only that it failed.
        for _ in 0..2 {
            assert_eq!(edit(&shown.draft, "Buy boots"), EditTaskOutcome::Saved);
            assert_eq!(row().title, "Buy boots");
        }
        let renamed = edit(&row().draft, "Buy sandals");
        assert_eq!(renamed, EditTaskOutcome::Saved);
        assert_eq!(edit(&shown.draft, "Buy boots"), EditTaskOutcome::Missing);
        assert_eq!(row().title, "Buy sandals");
    }

    #[test]
    fn sharing_again_keeps_who_does_it_instead_by_now() {
        let (_device, _session, interactors) = founded();
        interactors
            .create_task(input("Buy shoes", Visibility::Private))
            .unwrap();
        let row = || interactors.show_tasks(TaskFilter::All).rows.remove(0);
        let shown = row();
        let share = || {
            let edit = TaskEditInput {
                key: OccurrenceKey {
                    is_private: true,
                    ..key(&shown.task_id, 1)
                },
                before: shown.draft.clone(),
                after: input("Buy shoes", Visibility::Shared),
            };
            interactors.edit_task(edit).unwrap()
        };
        assert_eq!(share(), EditTaskOutcome::Saved);
        // Usually it is nobody's, but this time somebody takes it on.
        let assignment = AssignmentInput {
            is_urgent: false,
            note: String::new(),
            key: key(&shown.task_id, 1),
            assignee: shown.assignee.clone(),
            scope: AssignmentScope::OnlyThisTime,
        };
        interactors.assign_task(assignment).unwrap();
        assert!(row().is_substituted);
        assert_eq!(share(), EditTaskOutcome::Saved);
        assert!(row().is_substituted);
    }

    #[test]
    fn a_task_deleted_meanwhile_is_not_shared() {
        let (_device, _session, interactors) = founded();
        interactors
            .create_task(input("Buy a present", Visibility::Private))
            .unwrap();
        let shown = interactors.show_tasks(TaskFilter::All).rows.remove(0);
        let key = OccurrenceKey {
            is_private: true,
            ..key(&shown.task_id, 1)
        };
        interactors.delete_task(&key).unwrap();
        let outcome = interactors.edit_task(TaskEditInput {
            key,
            before: shown.draft.clone(),
            after: TaskInput {
                visibility: Visibility::Shared,
                ..shown.draft
            },
        });
        assert_eq!(outcome.unwrap(), EditTaskOutcome::Missing);
        let trashed = interactors.show_tasks(TaskFilter::Trash).rows;
        assert!(trashed[0].is_private);
    }

    #[test]
    fn an_edited_task_keeps_what_was_not_touched() {
        let (_device, session, interactors) = founded();
        let me = interactors.show_tasks(TaskFilter::All).persons.remove(0);
        let due = DueInput {
            date: date(9990, 1, 1),
            time: Some(time(17, 30, 0, 0)),
            rhythm: None,
        };
        let typed = TaskInput {
            person_ids: vec![me.person_id.clone()],
            due: Some(due),
            ..input("Buy shoes", Visibility::Shared)
        };
        interactors.create_task(typed.clone()).unwrap();
        let row = || interactors.show_tasks(TaskFilter::All).rows.remove(0);
        let before = row();
        assert_eq!(before.draft, typed);
        let edit = |after: &TaskInput, is_private| {
            let input = TaskEditInput {
                key: OccurrenceKey {
                    is_private,
                    ..key(&before.task_id, 1)
                },
                before: row().draft,
                after: after.clone(),
            };
            interactors.edit_task(input).unwrap()
        };
        let after = TaskInput {
            title: " Buy a present ".into(),
            visibility: Visibility::Private,
            ..typed
        };
        assert_eq!(edit(&after, false), EditTaskOutcome::Saved);
        let moved = row();
        assert!(moved.is_private);
        assert_eq!(moved.title, "Buy a present");
        assert_eq!(moved.assignee, Some(me.person_id));
        assert_eq!((moved.date, moved.time), (before.date, before.time));
        assert_eq!(moved.person_names, before.person_names);

        let problem = edit(&input(" ", Visibility::Shared), true);
        assert_eq!(problem, EditTaskOutcome::Invalid(TaskProblem::TitleMissing));
        let gone = TaskEditInput {
            key: key("no id", 1),
            before: after.clone(),
            after: after.clone(),
        };
        let outcome = interactors.edit_task(gone.clone()).unwrap();
        assert_eq!(outcome, EditTaskOutcome::Missing);
        session.forget_private_area();
        let locked = TaskEditInput {
            key: key(&before.task_id, 1),
            ..gone
        };
        let outcome = interactors.edit_task(locked).unwrap();
        assert_eq!(outcome, EditTaskOutcome::PrivateAreaLocked);
    }

    #[test]
    fn a_deleted_task_can_be_restored() {
        let (_device, _session, interactors) = founded();
        interactors
            .create_task(input("Buy milk", Visibility::Shared))
            .unwrap();
        let before = interactors.show_tasks(TaskFilter::All).rows;
        let task_id = &before[0].task_id;
        let saved = ChangeTaskOutcome::Saved;
        assert_eq!(interactors.delete_task(&key(task_id, 1)).unwrap(), saved);
        assert_eq!(interactors.show_tasks(TaskFilter::All).rows, []);
        let mut trashed = before.clone();
        // Nobody can take it on there.
        trashed[0].choices.clear();
        assert_eq!(interactors.show_tasks(TaskFilter::Trash).rows, trashed);
        assert_eq!(interactors.restore_task(&key(task_id, 1)).unwrap(), saved);
        assert_eq!(interactors.show_tasks(TaskFilter::Trash).rows, []);
        assert_eq!(interactors.show_tasks(TaskFilter::All).rows, before);
        for unknown in ["no id", &TaskId::from_bytes([1; 16]).to_string()] {
            let missing = ChangeTaskOutcome::Missing;
            assert_eq!(interactors.delete_task(&key(unknown, 1)).unwrap(), missing);
            assert_eq!(interactors.restore_task(&key(unknown, 1)).unwrap(), missing);
        }
    }

    #[test]
    fn a_completed_task_is_under_done_and_can_be_reopened() {
        let (_device, _session, interactors) = founded();
        interactors
            .create_task(input("Buy milk", Visibility::Shared))
            .unwrap();
        let before = interactors.show_tasks(TaskFilter::All);
        let task_id = &before.rows[0].task_id;
        let saved = ChangeTaskOutcome::Saved;
        assert_eq!(interactors.complete_task(&key(task_id, 1)).unwrap(), saved);
        assert_eq!(interactors.show_tasks(TaskFilter::All).rows, []);
        let done = interactors.show_tasks(TaskFilter::Done).rows;
        let completion = done[0].completion.as_ref().unwrap();
        assert!(completion.can_reopen);
        assert_eq!(
            completion.completed_by.as_ref(),
            Some(&before.persons[0].name)
        );
        assert_eq!(interactors.reopen_task(&key(task_id, 1)).unwrap(), saved);
        assert_eq!(interactors.show_tasks(TaskFilter::All), before);
        let missing = ChangeTaskOutcome::Missing;
        assert_eq!(interactors.reopen_task(&key(task_id, 1)).unwrap(), missing);
        assert_eq!(
            interactors.complete_task(&key(task_id, 2)).unwrap(),
            missing
        );
        assert_eq!(
            interactors.complete_task(&key("no id", 1)).unwrap(),
            missing
        );
    }

    /// Every three days, beginning on 9990-01-01.
    fn recurring(visibility: Visibility) -> TaskEntry {
        let day = date(9990, 1, 1);
        TaskEntry {
            has_unreadable_question: false,
            is_ended: false,
            task: Task {
                gift_for: None,
                question: None,
                last_date: None,
                next_steps: Vec::new(),
                origin: None,
                notes: String::new(),
                offers: Vec::new(),
                task_id: TaskId::from_bytes([7; 16]),
                title: "Water the plants".into(),
                assignee: None,
                person_ids: BTreeSet::new(),
                due: Some(TaskDue {
                    lead_days: 0,
                    number: 1,
                    date: day,
                    rhythm_date: day,
                    time: None,
                    recurrence: Some(Recurrence {
                        start: day,
                        every: NonZeroU16::new(3).unwrap(),
                        rhythm: Rhythm::Days,
                    }),
                }),
                completions: Vec::new(),
                created_at: Timestamp { unix_millis: 1 },
                trashed_at: None,
                substitute: None,
                open_number: None,
                responsibility_id: None,
                assignment_id: None,
            },
            visibility,
            has_unreadable_due: false,
            responsibility: None,
        }
    }

    #[test]
    fn somebody_steps_in_once_or_for_good() {
        let (_device, _session, interactors) = founded();
        let me = interactors.show_tasks(TaskFilter::All).persons.remove(0);
        let entry = recurring(Visibility::Shared);
        interactors.tasks.save(&entry).unwrap();
        let task_id = entry.task.task_id.to_string();
        let assign = |number, assignee: Option<&str>, scope| {
            let input = AssignmentInput {
                is_urgent: false,
                note: String::new(),
                key: key(&task_id, number),
                assignee: assignee.map(Into::into),
                scope,
            };
            interactors.assign_task(input).unwrap()
        };
        let mine = || interactors.show_tasks(TaskFilter::Mine).rows;
        let my_id = Some(me.person_id.as_str());
        let (saved, missing) = (AssignTaskOutcome::Saved, AssignTaskOutcome::Missing);

        assert_eq!(assign(2, my_id, AssignmentScope::OnlyThisTime), missing);
        assert_eq!(
            assign(1, Some("no id"), AssignmentScope::FromNowOn),
            missing
        );
        assert_eq!(assign(1, my_id, AssignmentScope::OnlyThisTime), saved);
        let row = mine().remove(0);
        assert_eq!(row.assignee.as_deref(), my_id);
        assert!(row.is_substituted && row.is_recurring);
        // The next one is nobody's again.
        interactors.complete_task(&key(&task_id, 1)).unwrap();
        assert_eq!(mine(), []);
        assert_eq!(assign(2, my_id, AssignmentScope::FromNowOn), saved);
        interactors.complete_task(&key(&task_id, 2)).unwrap();
        let row = mine().remove(0);
        assert!(row.number == 3 && !row.is_substituted);
        assert_eq!(assign(3, None, AssignmentScope::FromNowOn), saved);
        assert_eq!(mine(), []);
    }

    #[test]
    fn a_task_is_created_with_a_rhythm_and_gets_another_one() {
        let (_device, _session, interactors) = founded();
        let with = |date, unit| TaskInput {
            due: Some(DueInput {
                date,
                time: None,
                rhythm: Some(RhythmInput {
                    every: 1,
                    unit,
                    weekdays: vec![4],
                }),
            }),
            ..input("Take out the bins", Visibility::Shared)
        };
        // A Monday. The first Thursday is three days later.
        let typed = with(date(9990, 1, 1), RhythmUnit::Weeks);
        let outcome = interactors.create_task(typed).unwrap();
        assert_eq!(outcome, CreateTaskOutcome::Saved);
        let row = || interactors.show_tasks(TaskFilter::All).rows.remove(0);
        let before = row();
        assert_eq!(before.date, Some(date(9990, 1, 4)));
        let edit = |after| {
            let input = TaskEditInput {
                key: key(&before.task_id, 1),
                before: row().draft,
                after,
            };
            interactors.edit_task(input).unwrap()
        };
        let mut end = with(date(9999, 12, 31), RhythmUnit::Weeks);
        end.due.as_mut().unwrap().rhythm.as_mut().unwrap().weekdays = vec![1];
        let too_late = TaskProblem::DateOutOfRange;
        assert_eq!(edit(end.clone()), EditTaskOutcome::Invalid(too_late));
        let outcome = interactors.create_task(end).unwrap();
        assert_eq!(outcome, CreateTaskOutcome::Invalid(too_late));
        let monthly = with(date(9990, 2, 1), RhythmUnit::Months);
        assert_eq!(edit(monthly), EditTaskOutcome::Saved);
        interactors.complete_task(&key(&before.task_id, 1)).unwrap();
        assert_eq!(row().date, Some(date(9990, 3, 1)));
    }

    #[test]
    fn after_a_recurring_task_the_next_one_appears() {
        let (_device, _session, interactors) = founded();
        let entry = recurring(Visibility::Private);
        interactors.tasks.save(&entry).unwrap();
        let task_id = entry.task.task_id.to_string();
        let private = OccurrenceKey {
            is_private: true,
            ..key(&task_id, 1)
        };
        assert_eq!(
            interactors.complete_task(&key(&task_id, 1)).unwrap(),
            ChangeTaskOutcome::Missing
        );
        interactors.complete_task(&private).unwrap();
        let rows = interactors.show_tasks(TaskFilter::All).rows;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].date, Some(date(9990, 1, 4)));
        assert_eq!(rows[0].number, 2);
    }

    #[test]
    fn two_tasks_with_the_same_title_are_two_tasks() {
        let (_device, _session, interactors) = founded();
        for _ in 0..2 {
            interactors
                .create_task(input("Buy milk", Visibility::Shared))
                .unwrap();
        }
        assert_eq!(interactors.show_tasks(TaskFilter::All).rows.len(), 2);
    }

    #[test]
    fn an_old_copy_goes_without_a_look_at_the_tasks() {
        let (device, session, interactors) = founded();
        interactors
            .create_task(input("Buy a present", Visibility::Shared))
            .unwrap();
        let shown = interactors.show_tasks(TaskFilter::All).rows.remove(0);
        // The family area cannot be saved while the task becomes private.
        let folder = device.folder.path();
        let family = session.read_locked_keyring().family_key.area_id;
        let file = folder.join("areas").join(format!("{family}.area"));
        fs::rename(&file, folder.join("aside")).unwrap();
        fs::create_dir_all(file.join("in the way")).unwrap();
        let edited = interactors.edit_task(TaskEditInput {
            key: key(&shown.task_id, 1),
            before: shown.draft,
            after: input("Buy a present", Visibility::Private),
        });
        assert!(edited.is_err());
        fs::remove_dir_all(&file).unwrap();
        fs::rename(folder.join("aside"), &file).unwrap();
        interactors.tidy_up();
        session.forget_private_area();
        assert!(interactors.show_tasks(TaskFilter::All).rows.is_empty());
    }
}
