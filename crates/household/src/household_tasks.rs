//! The tasks this device can see.

use std::collections::BTreeSet;

use mentalibra_core::{
    household::{MemberId, TaskId},
    responsibility_entries::ResponsibilityEntries,
    task::Task,
    task_document_mapper::TaskDocumentMapper,
    task_draft::{EditProblem, TaskEntry, TaskProblem},
    task_entries::TaskEntries,
    task_links::TaskLinks,
    task_move::TaskMove,
    visibility::Visibility,
};
use mentalibra_store::{keys::KeyedArea, save_error::SaveError};
use serde::Serialize;

use crate::{
    area_changes::AreaChanges,
    area_selection::{AreaSelection, VisibleArea},
    household_members::HouseholdMembers,
    household_responsibilities::HouseholdResponsibilities,
    open_areas::OpenAreas,
    session::Session,
};

/// How saving a task ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveTaskOutcome {
    Saved,
    /// Nothing changed. The app PIN opens the private area.
    PrivateAreaLocked,
    /// Nothing changed. What it should belong to is in the trash by now.
    ResponsibilityMissing,
}

/// How changing an existing task ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ChangeTaskOutcome {
    Saved,
    /// It is gone, private and locked by now, or no longer as the page shows
    /// it.
    Missing,
}

/// How editing a task ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum EditTaskOutcome {
    Saved,
    Invalid(TaskProblem),
    /// It is gone, or no longer as the page shows it.
    Missing,
    /// The page asks for the app PIN and tries again.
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

    /// Saves a new task.
    pub fn save(&self, entry: &TaskEntry) -> Result<SaveTaskOutcome, SaveError> {
        let task_id = entry.task.task_id;
        let mut refused = SaveTaskOutcome::PrivateAreaLocked;
        let is_saved = self.area_changes.save_new(
            |open| {
                let areas = AreaSelection::list(open);
                if !has_responsibility(&areas, &entry.task) {
                    refused = SaveTaskOutcome::ResponsibilityMissing;
                    return None;
                }
                let area = AreaSelection::choose(areas, entry.visibility)?;
                Some(write_task(area, &entry.task))
            },
            |saved| {
                let saved = TaskDocumentMapper::list(saved, entry.visibility);
                TaskEntries::find(saved, task_id).is_some()
            },
        )?;
        Ok(if is_saved {
            SaveTaskOutcome::Saved
        } else {
            refused
        })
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
        let member_ids = self.find_member_ids();
        let is_saved = self.area_changes.save_and_commit(|open| {
            let areas = AreaSelection::list(open);
            let entry = TaskEntries::find(Self::list_from(&areas, &member_ids), task_id)?;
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

    /// Saves what `change` makes of a task, also if that belongs into the
    /// other area. `visibilities` are the areas it may be in, before and
    /// after.
    ///
    /// All of a move is saved before anything else happens, even if the
    /// private area is locked meanwhile. If saving fails in between, both
    /// areas have the task until the next [`Self::finish_moves`].
    pub fn edit(
        &self,
        task_id: TaskId,
        visibilities: [Visibility; 2],
        change: impl FnOnce(TaskEntry) -> Result<TaskEntry, EditProblem>,
    ) -> Result<EditTaskOutcome, SaveError> {
        let needs_private_area = visibilities.contains(&Visibility::Private);
        let mut refused = EditTaskOutcome::Missing;
        let member_ids = self.find_member_ids();
        let is_saved = self.area_changes.save_and_commit_all(|open| {
            let areas = AreaSelection::list(open);
            if needs_private_area && !OpenAreas::has_private(&areas) {
                refused = EditTaskOutcome::PrivateAreaLocked;
                return None;
            }
            // What an earlier move left behind is not what the form showed.
            let (areas, mut steps) = OpenAreas::finish_moves(areas, TaskMove::finish);
            let entry = TaskEntries::find(Self::list_from(&areas, &member_ids), task_id)?;
            let visibility = entry.visibility;
            let responsibility_id = entry.task.responsibility_id;
            match change(entry) {
                Ok(changed)
                    if changed.task.responsibility_id != responsibility_id
                        && !has_responsibility(&areas, &changed.task) =>
                {
                    return None;
                }
                Ok(changed) => steps.extend(place(areas, visibility, &changed)?),
                Err(EditProblem::OutOfDate) => return None,
                Err(EditProblem::Invalid(problem)) => {
                    refused = EditTaskOutcome::Invalid(problem);
                    return None;
                }
            }
            Some(steps)
        })?;
        Ok(if is_saved {
            EditTaskOutcome::Saved
        } else {
            refused
        })
    }

    /// Removes the old copies of tasks that are in both areas since they were
    /// moved, here or on another own device. Waits until the private area is
    /// open.
    pub fn finish_moves(&self) -> Result<(), SaveError> {
        self.area_changes.save_and_commit_all(|open| {
            let (_, steps) = OpenAreas::finish_moves(AreaSelection::list(open), TaskMove::finish);
            (!steps.is_empty()).then_some(steps)
        })?;
        Ok(())
    }

    /// Every task of the family area and the open private one.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn list(&self) -> Vec<TaskEntry> {
        let areas = AreaSelection::list(self.session.read_open_household());
        Self::list_from(&areas, &self.find_member_ids())
    }

    /// Every task of these areas once, with the responsibility it belongs to.
    ///
    /// Those whose responsibility is in the trash go before the duplicates:
    /// all devices leave out the same ones, whether a private version is open
    /// there or not.
    pub fn list_from(areas: &[VisibleArea], member_ids: &BTreeSet<MemberId>) -> Vec<TaskEntry> {
        let entries = areas.iter().flat_map(|VisibleArea { area, visibility }| {
            TaskDocumentMapper::list(&area.document, *visibility)
        });
        let responsibilities = HouseholdResponsibilities::list_from(areas, member_ids);
        let entries = TaskLinks::resolve(entries.collect(), &responsibilities);
        TaskEntries::remove_duplicates(entries)
    }

    fn find_member_ids(&self) -> BTreeSet<MemberId> {
        let device_id = self.session.read_locked_keyring().device_id;
        let access = self.session.read_known_devices().access;
        let membership = HouseholdMembers::find_membership(&access, device_id);
        membership.map_or_else(BTreeSet::new, |membership| membership.member_ids)
    }
}

/// With one in the trash, the task would disappear at once.
fn has_responsibility(areas: &[VisibleArea], task: &Task) -> bool {
    let Some(responsibility_id) = task.responsibility_id else {
        return true;
    };
    let responsibilities = HouseholdResponsibilities::list_from(areas, &BTreeSet::new());
    ResponsibilityEntries::find(responsibilities, responsibility_id)
        .is_some_and(|responsibility| responsibility.trashed_at.is_none())
}

fn write_task(area: KeyedArea, task: &Task) -> KeyedArea {
    KeyedArea {
        document: TaskDocumentMapper::write(area.document, task),
        key: area.key,
    }
}

/// The areas to save, in this order, so that the task ends up where it
/// belongs.
fn place(areas: Vec<VisibleArea>, from: Visibility, entry: &TaskEntry) -> Option<Vec<KeyedArea>> {
    if from == entry.visibility {
        let area = AreaSelection::choose(areas, from)?;
        return Some(vec![write_task(area, &entry.task)]);
    }
    let areas = OpenAreas::from_list(areas)?;
    let steps = match entry.visibility {
        Visibility::Private => TaskMove::to_private(&areas.documents, &entry.task),
        Visibility::Shared => TaskMove::to_family(&areas.documents, &entry.task),
    };
    Some(areas.with_keys(steps))
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, fs, path::PathBuf};

    use mentalibra_core::{
        household::{AreaId, AssignmentId, DoingId, MemberId, ResponsibilityId, Timestamp},
        responsibility::{Owners, PartOwner, Responsibility},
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
                title: title.into(),
                assignee: None,
                person_ids: BTreeSet::from([MemberId::from_bytes([3; 16])]),
                due: None,
                completions: Vec::new(),
                created_at: Timestamp { unix_millis: 7 },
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

    const PRIVATE: Visibility = Visibility::Private;
    const SHARED: Visibility = Visibility::Shared;

    impl Fixture {
        /// Gives the task a new title and moves it.
        fn move_task(
            &self,
            from: Visibility,
            to: Visibility,
        ) -> Result<EditTaskOutcome, SaveError> {
            let task_id = TaskId::from_bytes([7; 16]);
            self.tasks.edit(task_id, [from, to], |mut found| {
                found.task.title = "Moved".into();
                found.visibility = to;
                Ok(found)
            })
        }

        /// The tasks in the file of one area, whatever is in the other one.
        fn stored(&self, visibility: Visibility) -> Vec<TaskEntry> {
            let areas = AreaSelection::list(self.session.read_open_household());
            let area = AreaSelection::choose(areas, visibility).unwrap();
            let saved = self.tasks.area_changes.load_saved(&area.key).unwrap();
            TaskDocumentMapper::list(&saved, visibility)
        }
    }

    #[test]
    fn a_moved_task_is_gone_from_the_old_area() {
        for (from, to) in [(SHARED, PRIVATE), (PRIVATE, SHARED)] {
            let fixture = founded();
            fixture.tasks.save(&entry(from, "Buy shoes")).unwrap();
            let outcome = fixture.move_task(from, to).unwrap();
            assert_eq!(outcome, EditTaskOutcome::Saved);
            assert_eq!(fixture.stored(from), []);
            assert_eq!(fixture.stored(to), [entry(to, "Moved")]);
            assert_eq!(fixture.after_restart(), [entry(to, "Moved")]);
            // And back again.
            fixture.move_task(to, from).unwrap();
            assert_eq!(fixture.stored(to), []);
            assert_eq!(fixture.after_restart(), [entry(from, "Moved")]);
        }
    }

    #[test]
    fn a_move_that_was_cut_short_is_finished_by_trying_again_or_later() {
        for (from, to) in [(SHARED, PRIVATE), (PRIVATE, SHARED)] {
            for tries_again in [true, false] {
                let fixture = founded();
                fixture.tasks.save(&entry(from, "Buy shoes")).unwrap();
                // Of the family area only the second step fails.
                let failed =
                    fixture.while_unwritable(fixture.family(), || fixture.move_task(from, to));
                assert!(failed.is_err());
                // Until then it is private and nothing is lost.
                assert_eq!(fixture.tasks.list()[0].visibility, PRIVATE);
                if tries_again {
                    let outcome = fixture.move_task(from, to).unwrap();
                    assert_eq!(outcome, EditTaskOutcome::Saved);
                    assert_eq!(fixture.stored(from), []);
                    assert_eq!(fixture.after_restart(), [entry(to, "Moved")]);
                } else {
                    fixture.tasks.finish_moves().unwrap();
                    let stored = [fixture.stored(SHARED), fixture.stored(PRIVATE)].concat();
                    assert_eq!(stored.len(), 1);
                    assert_eq!(stored[0].visibility, PRIVATE);
                }
            }
        }
    }

    #[test]
    fn a_move_is_completed_even_if_the_private_area_is_locked_meanwhile() {
        for (from, to) in [(SHARED, PRIVATE), (PRIVATE, SHARED)] {
            let fixture = founded();
            fixture.tasks.save(&entry(from, "Buy shoes")).unwrap();
            let task_id = TaskId::from_bytes([7; 16]);
            let outcome = fixture.tasks.edit(task_id, [from, to], |found| {
                fixture.session.forget_private_area();
                Ok(TaskEntry {
                    visibility: to,
                    ..found
                })
            });
            assert_eq!(outcome.unwrap(), EditTaskOutcome::Saved);
            let visible = usize::from(to == SHARED);
            assert_eq!(fixture.tasks.list().len(), visible);
            assert_eq!(fixture.after_restart(), [entry(to, "Buy shoes")]);
        }
    }

    #[test]
    fn trying_to_share_again_keeps_what_the_family_did_since() {
        let fixture = founded();
        fixture.tasks.save(&entry(PRIVATE, "Buy shoes")).unwrap();
        // The task reaches the family, but the private copy stays.
        let task_id = TaskId::from_bytes([7; 16]);
        let share = || {
            let areas = AreaSelection::list(fixture.session.read_open_household());
            let entry = entry(SHARED, "Buy shoes");
            let mut steps = place(areas, PRIVATE, &entry).unwrap();
            steps.truncate(2);
            Some(steps)
        };
        let changes = &fixture.tasks.area_changes;
        changes.save_and_commit_all(|_| share()).unwrap();
        // Somebody else changes it there.
        let family = fixture.session.read_open_household().into_family_area();
        let theirs = entry(SHARED, "Buy boots");
        changes.commit(write_task(family, &theirs.task)).unwrap();
        let outcome = fixture.tasks.edit(task_id, [PRIVATE, SHARED], |found| {
            assert_eq!(found, theirs);
            Ok(found)
        });
        assert_eq!(outcome.unwrap(), EditTaskOutcome::Saved);
        assert_eq!(fixture.after_restart(), [theirs]);
    }

    #[test]
    fn the_private_area_must_be_open_to_move_a_task() {
        for (from, to) in [(SHARED, PRIVATE), (PRIVATE, SHARED)] {
            let fixture = founded();
            let before = entry(from, "Buy shoes");
            fixture.tasks.save(&before).unwrap();
            fixture.session.forget_private_area();
            let outcome = fixture.move_task(from, to).unwrap();
            assert_eq!(outcome, EditTaskOutcome::PrivateAreaLocked);
            assert!(fixture.tasks.finish_moves().is_ok());
            assert_eq!(fixture.after_restart(), [before]);
        }
    }

    #[test]
    fn a_refused_edit_says_why_and_saves_nothing() {
        let fixture = founded();
        let before = entry(SHARED, "Buy shoes");
        let edit = |problem| {
            let task_id = before.task.task_id;
            let edited = fixture.tasks.edit(task_id, [SHARED; 2], |_| Err(problem));
            edited.unwrap()
        };
        let invalid = EditProblem::Invalid(TaskProblem::TitleMissing);
        assert_eq!(edit(invalid), EditTaskOutcome::Missing);
        fixture.tasks.save(&before).unwrap();
        assert_eq!(edit(EditProblem::OutOfDate), EditTaskOutcome::Missing);
        let outcome = EditTaskOutcome::Invalid(TaskProblem::TitleMissing);
        assert_eq!(edit(invalid), outcome);
        assert_eq!(fixture.after_restart(), [before]);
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

    fn responsibility(number: u8) -> Responsibility {
        Responsibility {
            responsibility_id: ResponsibilityId::from_bytes([number; 16]),
            title: "Shoes".into(),
            person_ids: BTreeSet::new(),
            owners: Owners {
                assignment_id: AssignmentId::from_bytes([1; 16]),
                doing_id: DoingId::from_bytes([1; 16]),
                remembering: PartOwner::Mentalibra,
                doing: PartOwner::Member(MemberId::from_bytes([3; 16])),
            },
            has_conflict: false,
            offer: None,
            other_offers: Vec::new(),
            knowledge: String::new(),
            follow_up_days: 3,
            created_at: Timestamp { unix_millis: 1 },
            trashed_at: None,
        }
    }

    fn linked(number: u8) -> TaskEntry {
        let mut entry = entry(Visibility::Shared, "Buy shoes");
        entry.task.responsibility_id = Some(ResponsibilityId::from_bytes([number; 16]));
        entry
    }

    impl Fixture {
        fn save_responsibility(&self, responsibility: &Responsibility) {
            let changes = area_changes(&self.device, &self.session);
            let all = HouseholdResponsibilities::new(self.session.clone(), changes);
            all.save(responsibility).unwrap();
        }
    }

    #[test]
    fn a_task_is_listed_with_its_responsibility_and_goes_with_it() {
        let fixture = founded();
        let refused = SaveTaskOutcome::ResponsibilityMissing;
        assert_eq!(fixture.tasks.save(&linked(1)).unwrap(), refused);
        assert_eq!(fixture.tasks.list(), []);
        let shoes = responsibility(1);
        fixture.save_responsibility(&shoes);
        assert_eq!(fixture.tasks.save(&linked(1)).unwrap(), SAVED);
        // Whoever does it is no member of this household.
        let mut shown = shoes.clone();
        shown.owners.doing = PartOwner::Nobody;
        let expected = TaskEntry {
            responsibility: Some(shown),
            ..linked(1)
        };
        assert_eq!(fixture.tasks.list(), std::slice::from_ref(&expected));
        assert_eq!(fixture.after_restart(), [expected]);
        fixture.save_responsibility(&Responsibility {
            trashed_at: Some(Timestamp { unix_millis: 9 }),
            ..shoes
        });
        assert_eq!(fixture.tasks.list(), []);
        assert_eq!(
            fixture.rename(&linked(1), "Boots"),
            ChangeTaskOutcome::Missing
        );
        assert_eq!(fixture.tasks.save(&linked(1)).unwrap(), refused);
    }

    #[test]
    fn a_task_moves_only_to_a_responsibility_that_is_there() {
        let fixture = founded();
        fixture.save_responsibility(&responsibility(1));
        fixture
            .tasks
            .save(&entry(Visibility::Shared, "Buy shoes"))
            .unwrap();
        let link = |number, title: &str| {
            let change = |mut entry: TaskEntry| {
                entry.task.responsibility_id = linked(number).task.responsibility_id;
                entry.task.title = title.into();
                Ok(entry)
            };
            let task_id = linked(1).task.task_id;
            let edited = fixture.tasks.edit(task_id, [Visibility::Shared; 2], change);
            edited.unwrap()
        };
        assert_eq!(link(2, "Boots"), EditTaskOutcome::Missing);
        assert_eq!(fixture.tasks.list()[0].task.title, "Buy shoes");
        assert_eq!(link(1, "Boots"), EditTaskOutcome::Saved);
        assert_eq!(fixture.tasks.list()[0].task.title, "Boots");
        // One that nobody can read any more does not lock the task.
        let area = fixture.session.read_open_household().into_family_area();
        let task = Task {
            responsibility_id: Some(ResponsibilityId::from_bytes([9; 16])),
            ..linked(1).task
        };
        let changes = area_changes(&fixture.device, &fixture.session);
        changes.commit(write_task(area, &task)).unwrap();
        assert_eq!(link(9, "Sandals"), EditTaskOutcome::Saved);
    }
}
