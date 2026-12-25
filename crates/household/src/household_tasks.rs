//! The tasks this device can see.

use mentalibra_core::{
    household::TaskId, task::Task, task_document_mapper::TaskDocumentMapper, task_draft::TaskEntry,
    task_entries::TaskEntries, visibility::Visibility,
};
use mentalibra_store::{
    keys::{AreaKey, KeyedArea},
    save_error::SaveError,
};
use serde::Serialize;

use crate::{
    area_changes::AreaChanges,
    area_selection::{AreaSelection, VisibleArea},
    session::Session,
};

/// How saving a task ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveTaskOutcome {
    Saved,
    /// Nothing changed. The app PIN opens the private area.
    PrivateAreaLocked,
}

/// How changing an existing task ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ChangeTaskOutcome {
    Saved,
    /// It is gone, private and locked by now, or no longer as the page shows
    /// it.
    Missing,
}

/// Keeps every task in the area that belongs to its visibility.
#[derive(Debug, Clone)]
pub struct HouseholdTasks {
    session: Session,
    area_changes: AreaChanges,
}

impl HouseholdTasks {
    pub const fn new(session: Session, area_changes: AreaChanges) -> Self {
        Self {
            session,
            area_changes,
        }
    }

    /// Saves a new task.
    pub fn save(&self, entry: &TaskEntry) -> Result<SaveTaskOutcome, SaveError> {
        let mut key = None;
        let saved = self.area_changes.save_and_commit(|open| {
            let area = AreaSelection::choose(AreaSelection::list(open), entry.visibility)?;
            key = Some(area.key.clone());
            Some(write_task(area, &entry.task))
        });
        self.finish_saving(entry, key.as_ref(), saved)
    }

    /// Finds a task and saves what `change` makes of it, in the area it is
    /// in. Nothing can change the task in between, not even a sync. It is
    /// missing if it is no longer in the kind of area the page showed.
    pub fn change(
        &self,
        task_id: TaskId,
        visibility: Visibility,
        change: impl FnOnce(TaskEntry) -> Option<Task>,
    ) -> Result<ChangeTaskOutcome, SaveError> {
        let is_saved = self.area_changes.save_and_commit(|open| {
            let areas = AreaSelection::list(open);
            let entry = TaskEntries::find(list_tasks(&areas), task_id)?;
            if entry.visibility != visibility {
                return None;
            }
            let area = AreaSelection::choose(areas, visibility)?;
            let task = Task {
                task_id,
                ..change(entry)?
            };
            Some(write_task(area, &task))
        })?;
        Ok(if is_saved {
            ChangeTaskOutcome::Saved
        } else {
            ChangeTaskOutcome::Missing
        })
    }

    /// Every task of the family area and the open private one.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn list(&self) -> Vec<TaskEntry> {
        list_tasks(&AreaSelection::list(self.session.read_open_household()))
    }

    /// An error does not mean that the task was not saved. Trying again would
    /// create a second one.
    fn finish_saving(
        &self,
        entry: &TaskEntry,
        key: Option<&AreaKey>,
        saved: Result<bool, SaveError>,
    ) -> Result<SaveTaskOutcome, SaveError> {
        match (saved, key) {
            (Ok(true), _) => Ok(SaveTaskOutcome::Saved),
            (Ok(false), _) => Ok(SaveTaskOutcome::PrivateAreaLocked),
            (Err(_), Some(key)) if self.is_on_disk(entry, key) => Ok(SaveTaskOutcome::Saved),
            (Err(error), _) => Err(error),
        }
    }

    /// A write can fail after the file was replaced.
    fn is_on_disk(&self, entry: &TaskEntry, key: &AreaKey) -> bool {
        let Ok(saved) = self.area_changes.load_saved(key) else {
            return false;
        };
        let saved = TaskDocumentMapper::list(&saved, entry.visibility);
        TaskEntries::find(saved, entry.task.task_id).is_some()
    }
}

fn write_task(area: KeyedArea, task: &Task) -> KeyedArea {
    KeyedArea {
        document: TaskDocumentMapper::write(area.document, task),
        key: area.key,
    }
}

/// Every task once.
fn list_tasks(areas: &[VisibleArea]) -> Vec<TaskEntry> {
    let entries = areas.iter().flat_map(|VisibleArea { area, visibility }| {
        TaskDocumentMapper::list(&area.document, *visibility)
    });
    TaskEntries::remove_duplicates(entries.collect())
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, fs, path::PathBuf};

    use mentalibra_core::household::{AreaId, MemberId, Timestamp};
    use mentalibra_store::{area_store::AreaStore, household_file_provider::HouseholdFileProvider};

    use super::*;
    use crate::{setup_interactors::test_data::*, sync_notices::SyncNotices};

    struct Fixture {
        device: TestDevice,
        session: Session,
        tasks: HouseholdTasks,
    }

    fn area_changes(device: &TestDevice, session: &Session) -> AreaChanges {
        let areas = AreaStore::new(HouseholdFileProvider::new(device.folder.path()));
        AreaChanges::new(
            session.clone(),
            areas,
            unheard_queue(),
            SyncNotices::default(),
        )
    }

    /// A founded household, open in the session.
    fn founded() -> Fixture {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        let tasks = HouseholdTasks::new(session.clone(), area_changes(&device, &session));
        Fixture {
            device,
            session,
            tasks,
        }
    }

    impl Fixture {
        fn family(&self) -> AreaId {
            self.session.read_locked_keyring().family_key.area_id
        }

        fn private(&self) -> AreaId {
            let keyring = self.session.read_locked_keyring();
            keyring.personal_key_wrapped.area_id
        }

        fn file(&self, area_id: AreaId) -> PathBuf {
            let areas = self.device.folder.path().join("areas");
            areas.join(format!("{area_id}.area"))
        }

        fn rename(&self, entry: &TaskEntry, title: &str) -> ChangeTaskOutcome {
            let change = |entry: TaskEntry| {
                Some(Task {
                    title: title.into(),
                    // Whatever comes back is written to the task that was found.
                    task_id: TaskId::from_bytes([8; 16]),
                    ..entry.task
                })
            };
            self.tasks
                .change(entry.task.task_id, entry.visibility, change)
                .unwrap()
        }

        /// What the app shows after it was closed and opened again.
        fn after_restart(&self) -> Vec<TaskEntry> {
            let session = Session::default();
            let mut app = self.device.launch_app(&session);
            app.start();
            app.unlock_app(PIN).unwrap();
            let changes = area_changes(&self.device, &session);
            HouseholdTasks::new(session, changes).list()
        }

        /// Runs `action` while the file of the area cannot be replaced.
        fn while_unwritable<T>(&self, area_id: AreaId, action: impl FnOnce() -> T) -> T {
            let (file, aside) = (self.file(area_id), self.device.folder.path().join("aside"));
            fs::rename(&file, &aside).unwrap();
            fs::create_dir_all(file.join("in the way")).unwrap();
            let result = action();
            fs::remove_dir_all(&file).unwrap();
            fs::rename(&aside, &file).unwrap();
            result
        }
    }

    fn entry(visibility: Visibility, title: &str) -> TaskEntry {
        TaskEntry {
            task: Task {
                task_id: TaskId::from_bytes([7; 16]),
                title: title.into(),
                assignee: None,
                person_ids: BTreeSet::from([MemberId::from_bytes([3; 16])]),
                due: None,
                completions: Vec::new(),
                created_at: Timestamp { unix_millis: 7 },
                trashed_at: None,
                substitute: None,
            },
            visibility,
            has_unreadable_due: false,
        }
    }

    const SAVED: SaveTaskOutcome = SaveTaskOutcome::Saved;
    const LOCKED: SaveTaskOutcome = SaveTaskOutcome::PrivateAreaLocked;

    #[test]
    fn a_private_task_never_touches_the_family_area() {
        let fixture = founded();
        let family = fixture.file(fixture.family());
        let before = fs::read(&family).unwrap();
        let entry = entry(Visibility::Private, "Buy a present");
        assert_eq!(fixture.tasks.save(&entry).unwrap(), SAVED);
        assert_eq!(fs::read(&family).unwrap(), before);
        assert_eq!(fixture.tasks.list(), std::slice::from_ref(&entry));
        assert_eq!(fixture.after_restart(), [entry]);
    }

    #[test]
    fn a_shared_task_is_saved_even_while_the_private_area_is_closed() {
        let fixture = founded();
        fixture.session.forget_private_area();
        let entry = entry(Visibility::Shared, "Buy shoes");
        assert_eq!(fixture.tasks.save(&entry).unwrap(), SAVED);
        assert_eq!(fixture.tasks.list(), std::slice::from_ref(&entry));
        assert_eq!(fixture.after_restart(), [entry]);
    }

    #[test]
    fn a_private_task_waits_for_the_pin_and_goes_nowhere_else() {
        let fixture = founded();
        fixture.session.forget_private_area();
        let entry = entry(Visibility::Private, "Buy a present");
        assert_eq!(fixture.tasks.save(&entry).unwrap(), LOCKED);
        assert_eq!(fixture.tasks.list(), []);
        assert_eq!(fixture.after_restart(), []);
    }

    #[test]
    fn a_task_that_cannot_be_saved_can_be_tried_again() {
        let fixture = founded();
        let entry = entry(Visibility::Shared, "Buy shoes");
        let family = fixture.family();
        let failed = fixture.while_unwritable(family, || fixture.tasks.save(&entry));
        assert!(failed.is_err());
        assert_eq!(fixture.tasks.list(), []);
        assert_eq!(fixture.tasks.save(&entry).unwrap(), SAVED);
        assert_eq!(fixture.after_restart(), [entry]);
    }

    #[test]
    fn a_task_that_reached_the_disk_despite_an_error_is_not_created_twice() {
        let fixture = founded();
        let entry = entry(Visibility::Private, "Buy a present");
        let areas = AreaSelection::list(fixture.session.read_open_household());
        let area = AreaSelection::choose(areas, Visibility::Private).unwrap();
        let fail = || {
            let error = std::io::Error::other("simulated failure after replacement");
            let saved = Err(error.into());
            fixture.tasks.finish_saving(&entry, Some(&area.key), saved)
        };
        assert!(fail().is_err());
        fixture.tasks.save(&entry).unwrap();
        // Also if somebody locks the area at the same moment.
        fixture.session.forget_private_area();
        assert_eq!(fail().unwrap(), SAVED);
    }

    #[test]
    fn a_change_that_is_refused_saves_nothing() {
        let fixture = founded();
        let entry = entry(Visibility::Shared, "Buy shoes");
        fixture.tasks.save(&entry).unwrap();
        let family = fixture.file(fixture.family());
        let before = fs::read(&family).unwrap();
        let outcome = fixture
            .tasks
            .change(entry.task.task_id, entry.visibility, |_| None)
            .unwrap();
        assert_eq!(outcome, ChangeTaskOutcome::Missing);
        assert_eq!(fs::read(&family).unwrap(), before);
    }

    #[test]
    fn a_foreign_task_with_the_same_identifier_does_not_replace_a_private_one() {
        let fixture = founded();
        let hidden = entry(Visibility::Private, "Buy a present");
        fixture.tasks.save(&hidden).unwrap();
        // Another device knows the identifier and writes it to the family.
        let foreign = entry(Visibility::Shared, "Something else");
        let mut family = fixture.session.read_open_household().into_family_area();
        family.document = TaskDocumentMapper::write(family.document, &foreign.task);
        area_changes(&fixture.device, &fixture.session)
            .commit(family)
            .unwrap();

        assert_eq!(fixture.tasks.list(), std::slice::from_ref(&hidden));
        let outcome = fixture.rename(&hidden, "Buy a big present");
        assert_eq!(outcome, ChangeTaskOutcome::Saved);
        let changed = entry(Visibility::Private, "Buy a big present");
        assert_eq!(fixture.after_restart(), [changed]);

        // Both are still there, each with its own content.
        fixture.session.forget_private_area();
        assert_eq!(fixture.tasks.list(), std::slice::from_ref(&foreign));
        // A tap on the private one does not reach the other one.
        let outcome = fixture.rename(&hidden, "Something");
        assert_eq!(outcome, ChangeTaskOutcome::Missing);
        assert_eq!(fixture.tasks.list(), [foreign]);
    }

    #[test]
    fn a_change_reaches_the_task_in_its_area_and_nothing_else() {
        for visibility in [Visibility::Shared, Visibility::Private] {
            let fixture = founded();
            let before = entry(visibility, "Buy shoes");
            fixture.tasks.save(&before).unwrap();
            let other = match visibility {
                Visibility::Shared => fixture.file(fixture.private()),
                Visibility::Private => fixture.file(fixture.family()),
            };
            let untouched = fs::read(&other).unwrap();
            let outcome = fixture.rename(&before, "Buy boots");
            assert_eq!(outcome, ChangeTaskOutcome::Saved);
            assert_eq!(fixture.after_restart(), [entry(visibility, "Buy boots")]);
            assert_eq!(fs::read(&other).unwrap(), untouched);
        }
    }

    #[test]
    fn a_task_that_is_not_there_is_not_changed() {
        let fixture = founded();
        let hidden = entry(Visibility::Private, "Buy a present");
        let missing = ChangeTaskOutcome::Missing;
        assert_eq!(fixture.rename(&hidden, "Something"), missing);
        fixture.tasks.save(&hidden).unwrap();
        fixture.session.forget_private_area();
        assert_eq!(fixture.rename(&hidden, "Something"), missing);
        assert_eq!(fixture.after_restart(), [hidden]);
    }
}
