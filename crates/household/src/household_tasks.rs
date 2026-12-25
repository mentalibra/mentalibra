//! The tasks this device can see.

use mentalibra_core::{
    household::TaskId, task_document_mapper::TaskDocumentMapper, task_draft::TaskEntry,
    task_entries::TaskEntries,
};
use mentalibra_store::{keys::KeyedArea, save_error::SaveError};

use crate::{
    area_changes::{AreaChanges, CommitProblem},
    area_selection::{AreaChoice, AreaSelection, PrivateAreaLocked},
    session::Session,
};

/// How saving a task ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveTaskOutcome {
    Saved,
    /// Nothing changed. The app PIN opens the private area.
    PrivateAreaLocked,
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

    /// Saves a new or changed task and takes it out of the area it was in
    /// before, if that was another one.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn save(&self, entry: &TaskEntry) -> Result<SaveTaskOutcome, SaveError> {
        let open = self.session.read_open_household();
        let AreaChoice { target, others } = match AreaSelection::choose(open, entry.visibility) {
            Ok(choice) => choice,
            Err(PrivateAreaLocked) => return Ok(SaveTaskOutcome::PrivateAreaLocked),
        };
        let target = KeyedArea {
            document: TaskDocumentMapper::write(target.document, &entry.task),
            key: target.key,
        };
        let left = others
            .into_iter()
            .filter_map(|KeyedArea { document, key }| {
                let document = TaskDocumentMapper::remove(document, entry.task.task_id)?;
                Some(KeyedArea { document, key })
            });
        let changed = std::iter::once(target).chain(left).collect();
        match self.area_changes.commit_all(changed) {
            Ok(()) => Ok(SaveTaskOutcome::Saved),
            Err(CommitProblem::AreaClosed) => Ok(SaveTaskOutcome::PrivateAreaLocked),
            Err(CommitProblem::NotSaved(error)) => Err(error),
        }
    }

    /// # Panics
    /// If the household is locked.
    pub fn find(&self, task_id: TaskId) -> Option<TaskEntry> {
        TaskEntries::find(self.list(), task_id)
    }

    /// Every task of the family area and the open private one.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn list(&self) -> Vec<TaskEntry> {
        let areas = AreaSelection::list(self.session.read_open_household());
        let entries = areas
            .iter()
            .flat_map(|area| TaskDocumentMapper::list(&area.document, area.visibility));
        TaskEntries::remove_duplicates(entries.collect())
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, fs, path::PathBuf};

    use automerge::{ROOT, ReadDoc};
    use mentalibra_core::{
        household::{AreaId, MemberId, Timestamp},
        task::Task,
        visibility::Visibility,
    };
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

        /// Whether the open document of the area has a key for the task.
        fn holds(&self, area_id: AreaId, entry: &TaskEntry) -> bool {
            let open = self.session.read_open_household();
            let mut areas = open.documents.iter();
            let area = areas.find(|area| area.area_id == area_id).unwrap();
            let field = format!("task:{}", entry.task.task_id);
            area.document.get(ROOT, field).unwrap().is_some()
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
                created_at: Timestamp { unix_millis: 7 },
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
        assert!(!fixture.holds(fixture.family(), &entry));
        assert_eq!(fixture.tasks.list(), std::slice::from_ref(&entry));
        assert_eq!(fixture.after_restart(), [entry]);
    }

    #[test]
    fn a_shared_task_is_saved_even_while_the_private_area_is_closed() {
        let fixture = founded();
        fixture.session.forget_private_area();
        let entry = entry(Visibility::Shared, "Buy shoes");
        assert_eq!(fixture.tasks.save(&entry).unwrap(), SAVED);
        assert_eq!(fixture.tasks.find(entry.task.task_id), Some(entry.clone()));
        assert_eq!(fixture.tasks.find(TaskId::from_bytes([8; 16])), None);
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
    fn a_task_moves_as_a_whole_in_both_directions() {
        let fixture = founded();
        let (family, private) = (fixture.family(), fixture.private());
        let shared = entry(Visibility::Shared, "Buy shoes");
        let hidden = entry(Visibility::Private, "Buy shoes");
        for (entry, from, to) in [
            (&shared, private, family),
            (&hidden, family, private),
            (&shared, private, family),
        ] {
            assert_eq!(fixture.tasks.save(entry).unwrap(), SAVED);
            assert!(fixture.holds(to, entry));
            assert!(!fixture.holds(from, entry));
            assert_eq!(fixture.tasks.list(), std::slice::from_ref(entry));
            assert_eq!(fixture.after_restart(), std::slice::from_ref(entry));
        }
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
    fn a_move_that_stops_halfway_shows_one_task_and_the_next_save_cleans_up() {
        let fixture = founded();
        let (family, private) = (fixture.family(), fixture.private());
        let shared = entry(Visibility::Shared, "Buy shoes");
        fixture.tasks.save(&shared).unwrap();

        // The target cannot be written: everything stays as it was.
        let hidden = entry(Visibility::Private, "Buy shoes");
        let failed = fixture.while_unwritable(private, || fixture.tasks.save(&hidden));
        assert!(failed.is_err());
        assert_eq!(fixture.after_restart(), [shared]);

        // The source cannot be written: the task is there twice, shown once.
        let failed = fixture.while_unwritable(family, || fixture.tasks.save(&hidden));
        assert!(failed.is_err());
        assert!(fixture.holds(family, &hidden) && fixture.holds(private, &hidden));
        assert_eq!(fixture.tasks.list(), std::slice::from_ref(&hidden));
        assert_eq!(fixture.after_restart(), std::slice::from_ref(&hidden));

        assert_eq!(fixture.tasks.save(&hidden).unwrap(), SAVED);
        assert!(!fixture.holds(family, &hidden));
        assert_eq!(fixture.after_restart(), [hidden]);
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
        let changed = entry(Visibility::Private, "Buy a big present");
        assert_eq!(fixture.tasks.save(&changed).unwrap(), SAVED);
        assert_eq!(fixture.after_restart(), std::slice::from_ref(&changed));
        assert!(!fixture.holds(fixture.family(), &changed));
    }

    #[test]
    fn a_private_area_that_closes_while_saving_leaves_everything_as_it_was() {
        let fixture = founded();
        let hidden = entry(Visibility::Private, "Buy a present");
        fixture.tasks.save(&hidden).unwrap();
        // The task becomes a shared one, and the app closes in between.
        let shared = entry(Visibility::Shared, "Buy a present");
        let open = fixture.session.read_open_household();
        let choice = AreaSelection::choose(open, Visibility::Shared).unwrap();
        let mut target = choice.target;
        target.document = TaskDocumentMapper::write(target.document, &shared.task);
        let changed = std::iter::once(target).chain(choice.others).collect();
        fixture.session.forget_private_area();

        let family = fixture.file(fixture.family());
        let before = fs::read(&family).unwrap();
        let result = area_changes(&fixture.device, &fixture.session).commit_all(changed);
        assert!(matches!(result, Err(CommitProblem::AreaClosed)));
        assert_eq!(fs::read(&family).unwrap(), before);
        assert_eq!(fixture.tasks.list(), []);
        assert_eq!(fixture.after_restart(), [hidden]);
    }
}
