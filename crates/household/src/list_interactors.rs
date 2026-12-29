//! What the pages of the lists can do.

use std::path::Path;

use mentalibra_core::{
    due_factory::DueFactory,
    household::{ItemId, ListId},
    list::ListItem,
    list_draft::{ListDraft, ListEntry, ListItemDraft, ListItemEdit},
    list_entries::ListEntries,
    list_factory::ListFactory,
    list_item_factory::ListItemFactory,
    list_item_update::ListItemUpdate,
    list_rules::ListRules,
    list_update::ListUpdate,
    task_draft::TaskDraft,
    task_factory::TaskFactory,
    task_occurrences::TaskOccurrences,
    task_rules::TaskRules,
    visibility::Visibility,
};
use mentalibra_store::{
    area_store::AreaStore, household_file_provider::HouseholdFileProvider, save_error::SaveError,
    secret_provider::SecretProvider,
};

use crate::{
    area_changes::AreaChanges,
    clock_provider::ClockProvider,
    dialog::{
        CopyListOutcome, CreateListOutcome, ItemEditInput, ItemInput, ItemKey, ListFilter,
        ListInput, ListKey, ListReset, ListSummary, ListsSummary, ResetListOutcome, ShoppingFilter,
        ShoppingSummary, TaskInput,
    },
    household_lists::{ChangeListOutcome, HouseholdLists, SaveListOutcome, TurnIntoTaskOutcome},
    household_persons::HouseholdPersons,
    household_tasks::HouseholdTasks,
    list_overview::{ListOverview, task_id_of},
    session::Session,
    sync_notices::SyncNotices,
    sync_queue::SyncQueue,
    task_interactors::name_steps,
};

/// Occurrences of a task are counted from 1.
const FIRST: u32 = 1;

/// Shows, creates, changes and deletes lists and their entries.
#[derive(Debug)]
pub struct ListInteractors {
    session: Session,
    persons: HouseholdPersons,
    lists: HouseholdLists,
    tasks: HouseholdTasks,
}

impl ListInteractors {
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
            lists: HouseholdLists::new(session.clone(), area_changes.clone()),
            tasks: HouseholdTasks::new(session.clone(), area_changes),
            session,
        }
    }

    /// # Panics
    /// If the household is locked.
    pub fn show_lists(&self, filter: ListFilter) -> ListsSummary {
        ListsSummary {
            filter,
            rows: ListOverview::build_lists(filter, self.lists.list()),
            is_private_area_open: self.session.is_private_area_open(),
        }
    }

    /// `None` if the list is gone, in the trash, or private and locked.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn show_list(&self, key: &ListKey) -> Option<ListSummary> {
        let entry = self.find_list(key)?;
        let local_time = ClockProvider::read_local_time();
        let tasks = TaskOccurrences::list(self.tasks.list(), &local_time);
        Some(ListOverview::build_list(entry, &tasks))
    }

    /// What is open on all shopping lists.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn show_shopping(&self, filter: &ShoppingFilter) -> ShoppingSummary {
        ListOverview::build_shopping(filter, self.lists.list())
    }

    pub fn create_list(&self, input: ListInput) -> Result<CreateListOutcome, SaveError> {
        let draft = ListDraft::from(input);
        if let Err(problem) = ListRules::check(&draft) {
            return Ok(CreateListOutcome::Invalid(problem));
        }
        let list_id = SecretProvider::draw_list_id();
        let entry = ListFactory::create(draft, list_id, &ClockProvider::read_local_time());
        Ok(match self.lists.save(&entry)? {
            SaveListOutcome::Saved => CreateListOutcome::Saved(ListKey {
                list_id: list_id.to_string(),
                is_private: entry.visibility == Visibility::Private,
            }),
            SaveListOutcome::PrivateAreaLocked => CreateListOutcome::PrivateAreaLocked,
        })
    }

    pub fn rename_list(&self, key: &ListKey, name: &str) -> Result<ChangeListOutcome, SaveError> {
        let name = name.trim();
        if let Err(problem) = ListRules::check_name(name) {
            return Ok(ChangeListOutcome::Invalid(problem));
        }
        self.change_list(key, |lists, list_id, visibility| {
            lists.change(list_id, visibility, |list| {
                let is_active = list.trashed_at.is_none();
                is_active.then(|| ListUpdate::rename(list, name.to_owned()))
            })
        })
    }

    /// Opens everything that was checked off, to use the list again.
    pub fn reset_list(&self, key: &ListKey) -> Result<ResetListOutcome, SaveError> {
        let reset_id = SecretProvider::draw_reset_id();
        let mut done = None;
        self.change_list(key, |lists, list_id, visibility| {
            lists.change_items(list_id, visibility, |items| {
                let (items, reset) = ListItemUpdate::reset(items, reset_id);
                done = Some(reset);
                items
            })
        })?;
        let done = done.as_ref().map(Into::into);
        Ok(done.map_or(ResetListOutcome::Missing, ResetListOutcome::Reset))
    }

    /// Whatever somebody has touched since stays as it is.
    pub fn undo_list_reset(
        &self,
        key: &ListKey,
        reset: ListReset,
    ) -> Result<ChangeListOutcome, SaveError> {
        let Some(reset) = reset.into() else {
            return Ok(ChangeListOutcome::Missing);
        };
        self.change_list(key, |lists, list_id, visibility| {
            lists.change_items(list_id, visibility, |items| {
                ListItemUpdate::undo_reset(items, &reset)
            })
        })
    }

    /// Creates a list with the same entries, all open, where the other one is.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn copy_list(&self, key: &ListKey, name: &str) -> Result<CopyListOutcome, SaveError> {
        let name = name.trim();
        let Some(original) = self.find_list(key) else {
            return Ok(CopyListOutcome::Missing);
        };
        let checked = ListRules::check_name(name).and_then(|()| ListRules::check_copy(&original));
        if let Err(problem) = checked {
            return Ok(CopyListOutcome::Invalid(problem));
        }
        let list_id = SecretProvider::draw_list_id();
        let item_ids = original
            .items
            .iter()
            .map(|_| SecretProvider::draw_item_id());
        let item_ids = item_ids.collect();
        let local_time = ClockProvider::read_local_time();
        let copy = ListFactory::copy(original, name.to_owned(), list_id, item_ids, &local_time);
        Ok(match self.lists.save(&copy)? {
            SaveListOutcome::Saved => CopyListOutcome::Saved(ListKey {
                list_id: list_id.to_string(),
                is_private: key.is_private,
            }),
            SaveListOutcome::PrivateAreaLocked => CopyListOutcome::Missing,
        })
    }

    /// Moves a list with all its entries to the trash.
    pub fn delete_list(&self, key: &ListKey) -> Result<ChangeListOutcome, SaveError> {
        let local_time = ClockProvider::read_local_time();
        self.change_list(key, |lists, list_id, visibility| {
            lists.change(list_id, visibility, |list| {
                Some(ListUpdate::trash(list, &local_time))
            })
        })
    }

    /// Brings a list back from the trash.
    pub fn restore_list(&self, key: &ListKey) -> Result<ChangeListOutcome, SaveError> {
        self.change_list(key, |lists, list_id, visibility| {
            lists.change(list_id, visibility, |list| Some(ListUpdate::restore(list)))
        })
    }

    pub fn add_list_item(
        &self,
        key: &ListKey,
        input: ItemInput,
    ) -> Result<ChangeListOutcome, SaveError> {
        let draft = ListItemDraft::from(input);
        if let Err(problem) = ListRules::check_item(&draft) {
            return Ok(ChangeListOutcome::Invalid(problem));
        }
        let local_time = ClockProvider::read_local_time();
        let item_id = SecretProvider::draw_item_id();
        self.change_list(key, |lists, list_id, visibility| {
            lists.add_item(list_id, visibility, item_id, |list| {
                ListItemFactory::create(list, draft, item_id, &local_time)
            })
        })
    }

    /// Changes what was changed on the form, and nothing else.
    pub fn edit_list_item(&self, input: ItemEditInput) -> Result<ChangeListOutcome, SaveError> {
        let key = input.key.clone();
        let edit = ListItemEdit::from(input);
        if let Err(problem) = ListRules::check_item_edit(&edit) {
            return Ok(ChangeListOutcome::Invalid(problem));
        }
        self.change_item(&key, |item| ListItemUpdate::apply(item, edit))
    }

    /// # Panics
    /// If the household does not know this device. It cannot be open then.
    pub fn check_off_list_item(&self, key: &ItemKey) -> Result<ChangeListOutcome, SaveError> {
        let local_time = ClockProvider::read_local_time();
        let me = self.persons.find_own();
        self.change_item(key, |item| ListItemUpdate::check_off(item, me, &local_time))
    }

    /// Opens an entry again, also one that became a task. The task stays.
    pub fn uncheck_list_item(&self, key: &ItemKey) -> Result<ChangeListOutcome, SaveError> {
        self.change_item(key, ListItemUpdate::uncheck)
    }

    /// Removes an entry for good.
    pub fn remove_list_item(&self, key: &ItemKey) -> Result<ChangeListOutcome, SaveError> {
        match ItemId::parse(&key.item_id) {
            Some(item_id) => self
                .lists
                .remove_item(item_id, visibility_of(key.is_private)),
            None => Ok(ChangeListOutcome::Missing),
        }
    }

    /// Makes a task of an open entry, whatever the form says about who may see
    /// it: it stays where the list is.
    ///
    /// # Panics
    /// If the household does not know this device. It cannot be open then.
    pub fn turn_item_into_task(
        &self,
        key: &ItemKey,
        input: TaskInput,
    ) -> Result<TurnIntoTaskOutcome, SaveError> {
        let visibility = visibility_of(key.is_private);
        let mut draft = TaskDraft {
            visibility,
            ..input.into()
        };
        if let Err(problem) = TaskRules::check(&draft) {
            return Ok(TurnIntoTaskOutcome::Invalid(problem));
        }
        name_steps(None, &mut draft);
        let local_time = ClockProvider::read_local_time();
        let due = draft.due.as_ref();
        let due = due.map(|due| DueFactory::create(due, FIRST, &local_time));
        let due = match due.transpose() {
            Ok(due) => due,
            Err(problem) => return Ok(TurnIntoTaskOutcome::Invalid(problem.into())),
        };
        let Some(item_id) = ItemId::parse(&key.item_id) else {
            return Ok(TurnIntoTaskOutcome::Missing);
        };
        let membership = self.persons.find_membership();
        let offer_id = SecretProvider::draw_offer_ids().offer_id;
        let mut refused = None;
        let outcome = self.lists.turn_into_task(item_id, visibility, |entry| {
            let item = Some(entry.item).filter(ListRules::is_open)?;
            let task_id = task_id_of(&item);
            let created =
                TaskFactory::create(draft, due, &membership, task_id, offer_id, &local_time);
            let created = created.map_err(|problem| refused = Some(problem)).ok()?;
            Some((
                ListItemUpdate::move_to_task(item, &local_time),
                created.task,
            ))
        })?;
        Ok(refused.map_or(outcome, TurnIntoTaskOutcome::Invalid))
    }

    fn find_list(&self, key: &ListKey) -> Option<ListEntry> {
        let list_id = ListId::parse(&key.list_id)?;
        let mut lists = ListEntries::list_active(self.lists.list());
        lists.retain(|entry| entry.visibility == visibility_of(key.is_private));
        ListEntries::find(lists, list_id)
    }

    /// The page hands back what it was given. Anything else is no list.
    fn change_list(
        &self,
        key: &ListKey,
        change: impl FnOnce(&HouseholdLists, ListId, Visibility) -> Result<ChangeListOutcome, SaveError>,
    ) -> Result<ChangeListOutcome, SaveError> {
        match ListId::parse(&key.list_id) {
            Some(list_id) => change(&self.lists, list_id, visibility_of(key.is_private)),
            None => Ok(ChangeListOutcome::Missing),
        }
    }

    fn change_item(
        &self,
        key: &ItemKey,
        change: impl FnOnce(ListItem) -> ListItem,
    ) -> Result<ChangeListOutcome, SaveError> {
        match ItemId::parse(&key.item_id) {
            Some(item_id) => {
                let visibility = visibility_of(key.is_private);
                self.lists.change_item(item_id, visibility, change)
            }
            None => Ok(ChangeListOutcome::Missing),
        }
    }
}

const fn visibility_of(is_private: bool) -> Visibility {
    if is_private {
        Visibility::Private
    } else {
        Visibility::Shared
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use mentalibra_core::{
        list::{ListKind, Urgency},
        list_draft::ListProblem,
        task_draft::TaskProblem,
    };

    use super::*;
    use crate::{
        dialog::{
            DueInput, ItemTask, OccurrenceKey, ResetItem, RhythmInput, RhythmUnit, TaskEditInput,
            TaskFilter, TaskRow,
        },
        setup_interactors::test_data::*,
        task_interactors::TaskInteractors,
    };

    struct Fixture {
        device: TestDevice,
        session: Session,
        lists: ListInteractors,
        tasks: TaskInteractors,
    }

    /// A founded household, open in the session.
    fn founded() -> Fixture {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        open(device, session)
    }

    fn open(device: TestDevice, session: Session) -> Fixture {
        let folder = device.folder.path();
        let notices = SyncNotices::default();
        Fixture {
            lists: ListInteractors::new(folder, session.clone(), unheard_queue(), notices.clone()),
            tasks: TaskInteractors::new(folder, session.clone(), unheard_queue(), notices),
            device,
            session,
        }
    }

    const SAVED: ChangeListOutcome = ChangeListOutcome::Saved;
    const MISSING: ChangeListOutcome = ChangeListOutcome::Missing;

    fn item(text: &str) -> ItemInput {
        ItemInput {
            text: text.into(),
            store: None,
            urgency: None,
        }
    }

    fn task(title: &str) -> TaskInput {
        TaskInput {
            question: None,
            next_steps: Vec::new(),
            notes: String::new(),
            title: title.into(),
            // The entry says who may see it, not this.
            visibility: Visibility::Shared,
            assignee: None,
            responsibility_id: None,
            person_ids: Vec::new(),
            due: None,
        }
    }

    impl Fixture {
        fn create(&self, name: &str, visibility: Visibility) -> CreateListOutcome {
            let input = ListInput {
                name: name.into(),
                kind: ListKind::Shopping,
                visibility,
            };
            self.lists.create_list(input).unwrap()
        }

        /// A list with one entry.
        fn with_item(visibility: Visibility) -> (Self, ListKey) {
            let fixture = founded();
            let CreateListOutcome::Saved(key) = fixture.create(" Drugstore ", visibility) else {
                panic!("the list was not saved")
            };
            let added = fixture.lists.add_list_item(&key, item(" Soap ")).unwrap();
            assert_eq!(added, SAVED);
            (fixture, key)
        }

        fn list(&self, key: &ListKey) -> ListSummary {
            self.lists.show_list(key).unwrap()
        }

        fn item(&self, key: &ListKey) -> ItemKey {
            self.list(key).open_items.remove(0).key
        }

        fn tasks(&self, filter: TaskFilter) -> Vec<TaskRow> {
            self.tasks.show_tasks(filter).rows
        }

        fn file(&self, visibility: Visibility) -> Vec<u8> {
            let keyring = self.session.read_locked_keyring();
            let area_id = match visibility {
                Visibility::Shared => keyring.family_key.area_id,
                Visibility::Private => keyring.personal_key_wrapped.area_id,
            };
            let areas = self.device.folder.path().join("areas");
            fs::read(areas.join(format!("{area_id}.area"))).unwrap()
        }
    }

    #[test]
    fn a_list_and_its_entries_are_there_after_a_restart() {
        for visibility in [Visibility::Shared, Visibility::Private] {
            let (fixture, key) = Fixture::with_item(visibility);
            assert_eq!(key.is_private, visibility == Visibility::Private);
            let session = Session::default();
            let mut app = fixture.device.launch_app(&session);
            app.start();
            app.unlock_app(PIN).unwrap();
            let restarted = open(fixture.device, session);
            let shown = restarted.lists.show_lists(ListFilter::Active);
            assert!(shown.is_private_area_open);
            assert_eq!(shown.rows.len(), 1);
            assert_eq!(shown.rows[0].name, "Drugstore");
            assert_eq!(shown.rows[0].first_items, ["Soap"]);
            assert_eq!(shown.rows[0].key, key);
        }
    }

    #[test]
    fn a_private_list_never_touches_the_family_area() {
        let fixture = founded();
        let before = fixture.file(Visibility::Shared);
        let CreateListOutcome::Saved(key) = fixture.create("Presents", Visibility::Private) else {
            panic!("the list was not saved")
        };
        fixture.lists.add_list_item(&key, item("Ball")).unwrap();
        let ball = fixture.item(&key);
        fixture.lists.check_off_list_item(&ball).unwrap();
        fixture.lists.uncheck_list_item(&ball).unwrap();
        fixture
            .lists
            .turn_item_into_task(&ball, task("Ball"))
            .unwrap();
        fixture.lists.delete_list(&key).unwrap();
        assert_eq!(fixture.file(Visibility::Shared), before);
    }

    #[test]
    fn a_locked_private_area_keeps_its_lists_to_itself() {
        let (fixture, key) = Fixture::with_item(Visibility::Private);
        let soap = fixture.item(&key);
        fixture.session.forget_private_area();
        let locked = CreateListOutcome::PrivateAreaLocked;
        assert_eq!(fixture.create("Presents", Visibility::Private), locked);
        let shown = fixture.lists.show_lists(ListFilter::Active);
        assert_eq!((shown.rows.len(), shown.is_private_area_open), (0, false));
        assert_eq!(fixture.lists.show_list(&key), None);
        let lists = &fixture.lists;
        assert_eq!(lists.add_list_item(&key, item("Ball")).unwrap(), MISSING);
        assert_eq!(lists.check_off_list_item(&soap).unwrap(), MISSING);
        let outcome = lists.turn_item_into_task(&soap, task("Soap")).unwrap();
        assert_eq!(outcome, TurnIntoTaskOutcome::Missing);
    }

    #[test]
    fn nothing_without_a_name_or_text_is_saved() {
        let (fixture, key) = Fixture::with_item(Visibility::Shared);
        let lists = &fixture.lists;
        let missing = ListProblem::NameMissing;
        let outcome = fixture.create(" ", Visibility::Shared);
        assert_eq!(outcome, CreateListOutcome::Invalid(missing));
        let outcome = lists.rename_list(&key, " ").unwrap();
        assert_eq!(outcome, ChangeListOutcome::Invalid(missing));
        let invalid = ChangeListOutcome::Invalid(ListProblem::TextMissing);
        assert_eq!(lists.add_list_item(&key, item(" ")).unwrap(), invalid);
        let edit = ItemEditInput {
            key: fixture.item(&key),
            before: item("Soap"),
            after: item(""),
        };
        assert_eq!(lists.edit_list_item(edit).unwrap(), invalid);
        let soap = fixture.item(&key);
        let outcome = lists.turn_item_into_task(&soap, task(" ")).unwrap();
        let invalid = TurnIntoTaskOutcome::Invalid(TaskProblem::TitleMissing);
        assert_eq!(outcome, invalid);
        assert_eq!(fixture.list(&key).open_items[0].draft, item("Soap"));
    }

    #[test]
    fn a_list_is_renamed_deleted_and_brought_back_with_its_entries() {
        let (fixture, key) = Fixture::with_item(Visibility::Shared);
        let lists = &fixture.lists;
        let soap = fixture.item(&key);
        assert_eq!(lists.rename_list(&key, " Chemist ").unwrap(), SAVED);
        assert_eq!(fixture.list(&key).name, "Chemist");

        assert_eq!(lists.delete_list(&key).unwrap(), SAVED);
        assert_eq!(lists.show_lists(ListFilter::Active).rows, []);
        assert_eq!(lists.show_lists(ListFilter::Trash).rows.len(), 1);
        // A page that is out of date gets nothing into the trash.
        assert_eq!(lists.show_list(&key), None);
        assert_eq!(lists.add_list_item(&key, item("Ball")).unwrap(), MISSING);
        assert_eq!(lists.check_off_list_item(&soap).unwrap(), MISSING);
        assert_eq!(lists.remove_list_item(&soap).unwrap(), MISSING);
        assert_eq!(lists.rename_list(&key, "Drugstore").unwrap(), MISSING);

        assert_eq!(lists.restore_list(&key).unwrap(), SAVED);
        assert_eq!(fixture.list(&key).name, "Chemist");
        assert_eq!(fixture.list(&key).open_items.len(), 1);
    }

    #[test]
    fn an_entry_is_changed_checked_off_and_removed() {
        let (fixture, key) = Fixture::with_item(Visibility::Shared);
        let lists = &fixture.lists;
        let soap = fixture.item(&key);
        let after = ItemInput {
            store: Some("Rossmann".into()),
            urgency: Some(Urgency::Soon),
            ..item("Hand soap")
        };
        let edit = ItemEditInput {
            key: soap.clone(),
            before: item("Soap"),
            after: after.clone(),
        };
        assert_eq!(lists.edit_list_item(edit).unwrap(), SAVED);
        assert_eq!(fixture.list(&key).open_items[0].draft, after);
        let shopping = lists.show_shopping(&ShoppingFilter { store: None });
        assert_eq!(shopping.stores, ["Rossmann"]);

        assert_eq!(lists.check_off_list_item(&soap).unwrap(), SAVED);
        assert_eq!(fixture.list(&key).open_items, []);
        assert_eq!(fixture.list(&key).done_items.len(), 1);
        assert_eq!(lists.uncheck_list_item(&soap).unwrap(), SAVED);
        assert_eq!(fixture.item(&key), soap);
        assert_eq!(lists.remove_list_item(&soap).unwrap(), SAVED);
        assert_eq!(fixture.list(&key).open_items, []);
        assert_eq!(lists.remove_list_item(&soap).unwrap(), MISSING);
    }

    #[test]
    fn what_the_page_never_got_is_missing() {
        let (fixture, key) = Fixture::with_item(Visibility::Shared);
        let lists = &fixture.lists;
        // A tap on something private never reaches something shared.
        let other_area = ListKey {
            is_private: true,
            ..key.clone()
        };
        let no_id = ListKey {
            list_id: "no id".into(),
            ..key.clone()
        };
        for list in [other_area, no_id] {
            assert_eq!(lists.show_list(&list), None);
            assert_eq!(lists.rename_list(&list, "Chemist").unwrap(), MISSING);
        }
        let soap = fixture.item(&key);
        let other_area = ItemKey {
            is_private: true,
            ..soap.clone()
        };
        let no_id = ItemKey {
            item_id: "no id".into(),
            ..soap
        };
        for item in [other_area, no_id] {
            assert_eq!(lists.check_off_list_item(&item).unwrap(), MISSING);
            assert_eq!(lists.remove_list_item(&item).unwrap(), MISSING);
            let outcome = lists.turn_item_into_task(&item, task("Soap")).unwrap();
            assert_eq!(outcome, TurnIntoTaskOutcome::Missing);
        }
    }

    #[test]
    fn an_entry_becomes_one_task_and_both_find_each_other() {
        for visibility in [Visibility::Shared, Visibility::Private] {
            let (fixture, key) = Fixture::with_item(visibility);
            let soap = fixture.item(&key);
            let turn = |title| {
                let outcome = fixture.lists.turn_item_into_task(&soap, task(title));
                outcome.unwrap()
            };
            assert_eq!(turn("Buy soap"), TurnIntoTaskOutcome::Saved);
            // A second tap does not begin anew.
            assert_eq!(turn("Again"), TurnIntoTaskOutcome::Missing);
            let rows = fixture.tasks(TaskFilter::All);
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].title, "Buy soap");
            assert_eq!(rows[0].is_private, visibility == Visibility::Private);
            let link = rows[0].list.clone().unwrap();
            assert_eq!((link.key, link.name.as_str()), (key.clone(), "Drugstore"));

            let state = || fixture.list(&key).done_items[0].task;
            assert_eq!(state(), Some(ItemTask::Open));
            let task_key = OccurrenceKey {
                task_id: rows[0].task_id.clone(),
                number: 1,
                is_private: rows[0].is_private,
            };
            fixture.tasks.complete_task(&task_key).unwrap();
            assert_eq!(state(), Some(ItemTask::Done));
            fixture.tasks.delete_task(&task_key).unwrap();
            assert_eq!(state(), Some(ItemTask::Trash));

            // Brought back and turned into a task again, that one begins anew.
            fixture.lists.uncheck_list_item(&soap).unwrap();
            assert_eq!(turn("Buy more soap"), TurnIntoTaskOutcome::Saved);
            let rows = fixture.tasks(TaskFilter::All);
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].title, "Buy more soap");
            assert_eq!(state(), Some(ItemTask::Open));
        }
    }

    #[test]
    fn a_task_that_moved_to_the_other_area_is_left_alone() {
        for visibility in [Visibility::Shared, Visibility::Private] {
            let (fixture, key) = Fixture::with_item(visibility);
            let soap = fixture.item(&key);
            let turn = || fixture.lists.turn_item_into_task(&soap, task("Soap"));
            turn().unwrap();
            let row = fixture.tasks(TaskFilter::All).remove(0);
            let moved_to = match visibility {
                Visibility::Shared => Visibility::Private,
                Visibility::Private => Visibility::Shared,
            };
            let edit = TaskEditInput {
                key: OccurrenceKey {
                    task_id: row.task_id,
                    number: 1,
                    is_private: row.is_private,
                },
                after: TaskInput {
                    visibility: moved_to,
                    ..row.draft.clone()
                },
                before: row.draft,
            };
            fixture.tasks.edit_task(edit).unwrap();
            assert_eq!(fixture.list(&key).done_items[0].task, Some(ItemTask::Open));
            fixture.lists.uncheck_list_item(&soap).unwrap();
            assert_eq!(turn().unwrap(), TurnIntoTaskOutcome::TaskElsewhere);
            assert_eq!(fixture.tasks(TaskFilter::All).len(), 1);
        }
    }

    #[test]
    fn an_entry_of_a_shared_list_becomes_a_shared_task_whatever_the_form_says() {
        let (fixture, key) = Fixture::with_item(Visibility::Shared);
        let input = TaskInput {
            visibility: Visibility::Private,
            ..task("Soap")
        };
        let soap = fixture.item(&key);
        fixture.lists.turn_item_into_task(&soap, input).unwrap();
        let row = fixture.tasks(TaskFilter::All).remove(0);
        // Only a private one would be mine without asking.
        assert_eq!((row.is_private, row.assignee), (false, None));
    }

    #[test]
    fn a_task_from_an_entry_can_have_a_rhythm() {
        let (fixture, key) = Fixture::with_item(Visibility::Shared);
        let soap = fixture.item(&key);
        let turn = |date| {
            let due = DueInput {
                date,
                time: None,
                rhythm: Some(RhythmInput {
                    every: 1,
                    unit: RhythmUnit::Weeks,
                    weekdays: vec![1],
                }),
            };
            let input = TaskInput {
                due: Some(due),
                ..task("Soap")
            };
            fixture.lists.turn_item_into_task(&soap, input).unwrap()
        };
        let invalid = TurnIntoTaskOutcome::Invalid(TaskProblem::DateOutOfRange);
        assert_eq!(turn(jiff::civil::Date::MAX), invalid);
        let friday = jiff::civil::date(2027, 1, 1);
        assert_eq!(turn(friday), TurnIntoTaskOutcome::Saved);
        let row = fixture.tasks(TaskFilter::All).remove(0);
        assert_eq!(row.date, Some(jiff::civil::date(2027, 1, 4)));
        assert!(row.is_recurring);
    }

    #[test]
    fn a_reset_list_can_be_used_again_and_the_reset_taken_back() {
        for visibility in [Visibility::Shared, Visibility::Private] {
            let (fixture, key) = Fixture::with_item(visibility);
            let lists = &fixture.lists;
            lists.add_list_item(&key, item("Towel")).unwrap();
            lists.add_list_item(&key, item("Hat")).unwrap();
            for _ in 0..2 {
                lists.check_off_list_item(&fixture.item(&key)).unwrap();
            }
            let before = fixture.list(&key);
            assert_eq!((before.open_items.len(), before.done_items.len()), (1, 2));
            let ResetListOutcome::Reset(reset) = lists.reset_list(&key).unwrap() else {
                panic!("the list was not reset")
            };
            assert_eq!(reset.items.len(), 2);
            assert_eq!(fixture.list(&key).open_items.len(), 3);
            let undo = |reset| lists.undo_list_reset(&key, reset).unwrap();
            assert_eq!(undo(reset.clone()), SAVED);
            assert_eq!(fixture.list(&key), before);
            for broken in [
                ListReset {
                    reset_id: "?".into(),
                    ..reset.clone()
                },
                ListReset {
                    items: vec![ResetItem {
                        done_by: "?".into(),
                        ..reset.items[0].clone()
                    }],
                    ..reset.clone()
                },
                ListReset {
                    items: vec![ResetItem {
                        item_id: "?".into(),
                        ..reset.items[0].clone()
                    }],
                    ..reset.clone()
                },
            ] {
                assert_eq!(undo(broken), MISSING);
            }
            lists.delete_list(&key).unwrap();
            assert_eq!(lists.reset_list(&key).unwrap(), ResetListOutcome::Missing);
            assert_eq!(undo(reset), MISSING);
        }
    }

    #[test]
    fn a_copy_stays_where_the_list_is() {
        for visibility in [Visibility::Shared, Visibility::Private] {
            let (fixture, key) = Fixture::with_item(visibility);
            let lists = &fixture.lists;
            lists.check_off_list_item(&fixture.item(&key)).unwrap();
            let family = fixture.file(Visibility::Shared);
            let CopyListOutcome::Saved(copy) = lists.copy_list(&key, " Baltic Sea ").unwrap()
            else {
                panic!("the list was not copied")
            };
            let is_private = visibility == Visibility::Private;
            assert_eq!(copy.is_private, is_private);
            assert_eq!(fixture.file(Visibility::Shared) == family, is_private);
            let shown = fixture.list(&copy);
            assert_eq!(shown.name, "Baltic Sea");
            assert_eq!(shown.open_items[0].draft, item("Soap"));
            assert_eq!(shown.done_items, []);
            assert_eq!(fixture.list(&key).done_items.len(), 1, "it is as it was");

            let missing = ListProblem::NameMissing;
            let outcome = lists.copy_list(&key, " ").unwrap();
            assert_eq!(outcome, CopyListOutcome::Invalid(missing));
            lists.delete_list(&key).unwrap();
            let outcome = lists.copy_list(&key, "Alps").unwrap();
            assert_eq!(outcome, CopyListOutcome::Missing);
        }
    }
}
