//! The lists this device can see.

use mentalibra_core::{
    household::{AreaDocument, ItemId, ListId, TaskId},
    list::{HouseholdList, ListItem},
    list_document_mapper::ListDocumentMapper,
    list_draft::{ItemEntry, ListEntry, ListProblem},
    list_entries::ListEntries,
    task::Task,
    task_document_mapper::TaskDocumentMapper,
    task_draft::TaskProblem,
    task_entries::TaskEntries,
    visibility::Visibility,
};
use mentalibra_store::{keys::KeyedArea, save_error::SaveError};
use serde::Serialize;

use crate::{
    area_changes::AreaChanges,
    area_selection::{AreaSelection, VisibleArea},
    session::Session,
};

/// How saving a new list ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveListOutcome {
    Saved,
    /// Nothing changed. The app PIN opens the private area.
    PrivateAreaLocked,
}

/// How changing a list or an entry of it ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum ChangeListOutcome {
    Saved,
    Invalid(ListProblem),
    /// It is gone, in the trash, or private and locked by now.
    Missing,
}

/// How turning an entry into a task ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum TurnIntoTaskOutcome {
    Saved,
    Invalid(TaskProblem),
    /// It is gone, or not open any more.
    Missing,
    /// It was a task before, and that one moved to the other kind of area.
    TaskElsewhere,
}

/// Keeps every list and its entries in the area that belongs to its
/// visibility. Nothing can change them between finding and saving, not even a
/// sync.
#[derive(Debug, Clone)]
pub struct HouseholdLists {
    session: Session,
    area_changes: AreaChanges,
}

impl HouseholdLists {
    pub const fn new(session: Session, area_changes: AreaChanges) -> Self {
        Self {
            session,
            area_changes,
        }
    }

    /// Every list of the family area and the open private one, also those in
    /// the trash.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn list(&self) -> Vec<ListEntry> {
        AreaSelection::list(self.session.read_open_household())
            .iter()
            .flat_map(|VisibleArea { area, visibility }| {
                ListDocumentMapper::list(&area.document, *visibility)
            })
            .collect()
    }

    /// Saves a new list with its entries.
    pub fn save(&self, entry: &ListEntry) -> Result<SaveListOutcome, SaveError> {
        let list = &entry.list;
        let is_saved = self.area_changes.save_new(
            |open| {
                let area = AreaSelection::choose(AreaSelection::list(open), entry.visibility)?;
                Some(change_document(area, |document| {
                    let document = ListDocumentMapper::write(document, list);
                    write_items(document, &entry.items)
                }))
            },
            |saved| {
                let saved = ListDocumentMapper::list(saved, entry.visibility);
                ListEntries::find(saved, list.list_id).is_some()
            },
        )?;
        Ok(if is_saved {
            SaveListOutcome::Saved
        } else {
            SaveListOutcome::PrivateAreaLocked
        })
    }

    /// Saves what `change` makes of a list, also of one in the trash. With
    /// `None` the list stays as it is.
    pub fn change(
        &self,
        list_id: ListId,
        visibility: Visibility,
        change: impl FnOnce(HouseholdList) -> Option<HouseholdList>,
    ) -> Result<ChangeListOutcome, SaveError> {
        self.change_area(visibility, |document, lists| {
            let list = ListEntries::find(lists, list_id)?.list;
            Some(ListDocumentMapper::write(document, &change(list)?))
        })
    }

    /// Saves a new entry of a list. `create` gives it this identifier.
    pub fn add_item(
        &self,
        list_id: ListId,
        visibility: Visibility,
        item_id: ItemId,
        create: impl FnOnce(&HouseholdList) -> ListItem,
    ) -> Result<ChangeListOutcome, SaveError> {
        let is_saved = self.area_changes.save_new(
            |open| {
                let area = AreaSelection::choose(AreaSelection::list(open), visibility)?;
                let list = ListEntries::find(list_active(&area, visibility), list_id)?.list;
                let item = create(&list);
                Some(change_document(area, |document| {
                    ListDocumentMapper::write_item(document, &item)
                }))
            },
            |saved| {
                let saved = ListDocumentMapper::list(saved, visibility);
                ListEntries::find_item(saved, item_id).is_some()
            },
        )?;
        Ok(outcome_of(is_saved))
    }

    /// Saves what `change` makes of an entry.
    pub fn change_item(
        &self,
        item_id: ItemId,
        visibility: Visibility,
        change: impl FnOnce(ListItem) -> ListItem,
    ) -> Result<ChangeListOutcome, SaveError> {
        self.change_area(visibility, |document, lists| {
            let lists = ListEntries::list_active(lists);
            let item = ListEntries::find_item(lists, item_id)?.item;
            Some(ListDocumentMapper::write_item(document, &change(item)))
        })
    }

    /// Saves what `change` makes of the entries of a list, all at once. It
    /// returns those that are different.
    pub fn change_items(
        &self,
        list_id: ListId,
        visibility: Visibility,
        change: impl FnOnce(Vec<ListItem>) -> Vec<ListItem>,
    ) -> Result<ChangeListOutcome, SaveError> {
        self.change_area(visibility, |document, lists| {
            let lists = ListEntries::list_active(lists);
            let items = ListEntries::find(lists, list_id)?.items;
            Some(write_items(document, &change(items)))
        })
    }

    /// Removes an entry for good, but none of a list in the trash: the list
    /// comes back with all of them.
    pub fn remove_item(
        &self,
        item_id: ItemId,
        visibility: Visibility,
    ) -> Result<ChangeListOutcome, SaveError> {
        self.change_area(visibility, |document, lists| {
            ListEntries::find_item(ListEntries::list_active(lists), item_id)?;
            ListDocumentMapper::remove_item(document, item_id)
        })
    }

    /// Saves an entry and the task it becomes in one step: there is never one
    /// without the other. `None` if the entry is not open any more.
    ///
    /// The task has the same identifier. So two devices doing this at once
    /// create only one, and a task that is there already begins anew.
    pub fn turn_into_task(
        &self,
        item_id: ItemId,
        visibility: Visibility,
        change: impl FnOnce(ItemEntry) -> Option<(ListItem, Task)>,
    ) -> Result<TurnIntoTaskOutcome, SaveError> {
        let mut refused = TurnIntoTaskOutcome::Missing;
        let is_saved = self.area_changes.save_and_commit(|open| {
            let areas = AreaSelection::list(open);
            if is_task_elsewhere(&areas, item_id, visibility) {
                refused = TurnIntoTaskOutcome::TaskElsewhere;
                return None;
            }
            let area = AreaSelection::choose(areas, visibility)?;
            let entry = ListEntries::find_item(list_active(&area, visibility), item_id)?;
            let (item, task) = change(entry)?;
            Some(change_document(area, |document| {
                let document = ListDocumentMapper::write_item(document, &item);
                TaskDocumentMapper::write(document, &task)
            }))
        })?;
        Ok(if is_saved {
            TurnIntoTaskOutcome::Saved
        } else {
            refused
        })
    }

    fn change_area(
        &self,
        visibility: Visibility,
        change: impl FnOnce(AreaDocument, Vec<ListEntry>) -> Option<AreaDocument>,
    ) -> Result<ChangeListOutcome, SaveError> {
        let is_saved = self.area_changes.save_and_commit(|open| {
            let area = AreaSelection::choose(AreaSelection::list(open), visibility)?;
            let lists = ListDocumentMapper::list(&area.document, visibility);
            Some(KeyedArea {
                document: change(area.document, lists)?,
                key: area.key,
            })
        })?;
        Ok(outcome_of(is_saved))
    }
}

const fn outcome_of(is_saved: bool) -> ChangeListOutcome {
    if is_saved {
        ChangeListOutcome::Saved
    } else {
        ChangeListOutcome::Missing
    }
}

fn write_items(document: AreaDocument, items: &[ListItem]) -> AreaDocument {
    let items = items.iter();
    items.fold(document, ListDocumentMapper::write_item)
}

fn change_document(
    area: KeyedArea,
    change: impl FnOnce(AreaDocument) -> AreaDocument,
) -> KeyedArea {
    KeyedArea {
        document: change(area.document),
        key: area.key,
    }
}

fn list_active(area: &KeyedArea, visibility: Visibility) -> Vec<ListEntry> {
    ListEntries::list_active(ListDocumentMapper::list(&area.document, visibility))
}

/// A second task with this identifier would hide the first one from me, and
/// what is typed about a private entry must not reach a shared task.
fn is_task_elsewhere(areas: &[VisibleArea], item_id: ItemId, visibility: Visibility) -> bool {
    let others = areas
        .iter()
        .filter(|visible| visible.visibility != visibility);
    let tasks = others.flat_map(|VisibleArea { area, visibility }| {
        TaskDocumentMapper::list(&area.document, *visibility)
    });
    TaskEntries::find(tasks.collect(), TaskId::from_bytes(item_id.to_bytes())).is_some()
}
