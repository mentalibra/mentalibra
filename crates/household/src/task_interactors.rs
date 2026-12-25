//! What the task page can do.

use std::path::Path;

use mentalibra_core::{
    household::TaskId,
    task::Task,
    task_draft::{TaskDraft, TaskProblem},
    task_factory::TaskFactory,
    task_occurrences::TaskOccurrences,
    task_rules::TaskRules,
    task_update::TaskUpdate,
};
use mentalibra_store::{
    area_store::AreaStore, household_file_provider::HouseholdFileProvider, save_error::SaveError,
    secret_provider::SecretProvider,
};
use serde::Serialize;

use crate::{
    area_changes::AreaChanges,
    clock_provider::ClockProvider,
    dialog::{TaskFilter, TaskInput, TasksSummary},
    household_persons::HouseholdPersons,
    household_tasks::{ChangeTaskOutcome, HouseholdTasks, SaveTaskOutcome},
    session::Session,
    sync_notices::SyncNotices,
    sync_queue::SyncQueue,
    task_overview::TaskOverview,
};

/// How creating a task ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum CreateTaskOutcome {
    Saved,
    Invalid(TaskProblem),
    /// The page asks for the app PIN and tries again.
    PrivateAreaLocked,
}

/// Shows, creates and deletes tasks.
#[derive(Debug)]
pub struct TaskInteractors {
    session: Session,
    persons: HouseholdPersons,
    tasks: HouseholdTasks,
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
            tasks: HouseholdTasks::new(session.clone(), area_changes),
            session,
        }
    }

    /// # Panics
    /// If the household is locked.
    pub fn show_tasks(&self, filter: TaskFilter) -> TasksSummary {
        let local_time = ClockProvider::read_local_time();
        let occurrences = TaskOccurrences::list(self.tasks.list(), &local_time);
        let persons = self.persons.list_names();
        TasksSummary {
            filter,
            rows: TaskOverview::build(filter, occurrences, &persons, &local_time),
            persons,
            is_private_area_open: self.session.is_private_area_open(),
        }
    }

    /// # Panics
    /// If the household is locked.
    pub fn create_task(&self, input: TaskInput) -> Result<CreateTaskOutcome, SaveError> {
        let draft = match TaskRules::check(&TaskDraft::from(input)) {
            Ok(draft) => draft,
            Err(problem) => return Ok(CreateTaskOutcome::Invalid(problem)),
        };
        let entry = TaskFactory::create(
            draft,
            self.persons.find_own(),
            SecretProvider::draw_task_id(),
            &ClockProvider::read_local_time(),
        );
        Ok(match self.tasks.save(&entry)? {
            SaveTaskOutcome::Saved => CreateTaskOutcome::Saved,
            SaveTaskOutcome::PrivateAreaLocked => CreateTaskOutcome::PrivateAreaLocked,
        })
    }

    /// Moves a task to the trash.
    pub fn delete_task(&self, task_id: &str) -> Result<ChangeTaskOutcome, SaveError> {
        let local_time = ClockProvider::read_local_time();
        change_task(&self.tasks, task_id, |task| {
            TaskUpdate::trash(task, &local_time)
        })
    }

    /// Brings a task back from the trash.
    pub fn restore_task(&self, task_id: &str) -> Result<ChangeTaskOutcome, SaveError> {
        change_task(&self.tasks, task_id, TaskUpdate::restore)
    }
}

/// The page hands back what it was given. Anything else is no task.
fn change_task(
    tasks: &HouseholdTasks,
    task_id: &str,
    change: impl FnOnce(Task) -> Task,
) -> Result<ChangeTaskOutcome, SaveError> {
    match TaskId::parse(task_id) {
        Some(task_id) => tasks.change(task_id, change),
        None => Ok(ChangeTaskOutcome::Missing),
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::{date, time};
    use mentalibra_core::{task_draft::TaskDueDraft, visibility::Visibility};

    use super::*;
    use crate::{dialog::TaskGroup, setup_interactors::test_data::*};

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

    fn input(title: &str, visibility: Visibility) -> TaskInput {
        TaskInput {
            title: title.into(),
            visibility,
            assignee: None,
            person_ids: Vec::new(),
            due: None,
        }
    }

    #[test]
    fn a_created_task_is_shown_with_everything_that_was_typed() {
        let (_device, _session, interactors) = founded();
        let me = interactors.show_tasks(TaskFilter::All).persons.remove(0);
        assert!(me.is_me);
        let typed = TaskInput {
            assignee: Some(me.person_id.clone()),
            person_ids: vec![me.person_id.clone(), "nobody".into()],
            due: Some(TaskDueDraft {
                date: date(9999, 1, 1),
                time: Some(time(17, 30, 0, 0)),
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
        let typed = r#"{"title":"Buy shoes","visibility":"Shared","assignee":null,
            "person_ids":[],"due":{"date":"2026-12-24","time":"17:30"}}"#;
        let typed: TaskInput = serde_json::from_str(typed).unwrap();
        let due = TaskDueDraft {
            date: date(2026, 12, 24),
            time: Some(time(17, 30, 0, 0)),
        };
        assert_eq!(typed.due, Some(due));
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
    fn a_deleted_task_can_be_restored() {
        let (_device, _session, interactors) = founded();
        interactors
            .create_task(input("Buy milk", Visibility::Shared))
            .unwrap();
        let before = interactors.show_tasks(TaskFilter::All).rows;
        let task_id = &before[0].task_id;
        let saved = ChangeTaskOutcome::Saved;
        assert_eq!(interactors.delete_task(task_id).unwrap(), saved);
        assert_eq!(interactors.show_tasks(TaskFilter::All).rows, []);
        assert_eq!(interactors.show_tasks(TaskFilter::Trash).rows, before);
        assert_eq!(interactors.restore_task(task_id).unwrap(), saved);
        assert_eq!(interactors.show_tasks(TaskFilter::Trash).rows, []);
        assert_eq!(interactors.show_tasks(TaskFilter::All).rows, before);
        for unknown in ["no id", &TaskId::from_bytes([1; 16]).to_string()] {
            let missing = ChangeTaskOutcome::Missing;
            assert_eq!(interactors.delete_task(unknown).unwrap(), missing);
            assert_eq!(interactors.restore_task(unknown).unwrap(), missing);
        }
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
}
