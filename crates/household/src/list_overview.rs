//! What the pages of the lists show.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, HashMap},
};

use mentalibra_core::{
    household::TaskId,
    list::{HouseholdList, ListItem, ListKind, Urgency},
    list_draft::{ItemEntry, ListEntry},
    list_entries::ListEntries,
    list_rules::ListRules,
    task_occurrence::TaskOccurrence,
    visibility::Visibility,
};

use crate::{
    dialog::{
        ItemKey, ItemRow, ItemTask, ListFilter, ListKey, ListLink, ListRow, ListSummary,
        ShoppingFilter, ShoppingGroup, ShoppingSummary,
    },
    list_draft_mapping::shorten,
};

/// How many entries stand for a list among others.
const FIRST_ITEMS: usize = 3;

/// Selects, groups and sorts lists and their entries.
#[derive(Debug)]
pub struct ListOverview;

impl ListOverview {
    /// The lists in the order they were created. Trash begins with the latest
    /// one.
    pub fn build_lists(filter: ListFilter, mut entries: Vec<ListEntry>) -> Vec<ListRow> {
        entries.retain(|entry| entry.list.trashed_at.is_some() == (filter == ListFilter::Trash));
        entries.sort_by_key(|ListEntry { list, .. }| {
            // Only lists in the trash have been trashed.
            (Reverse(list.trashed_at), list.created_at, list.list_id)
        });
        entries
            .into_iter()
            .map(|entry| {
                let first = sort_open(&entry.items).into_iter().take(FIRST_ITEMS);
                ListRow {
                    first_items: first.map(|item| shorten(&item.text)).collect(),
                    key: key_of(&entry.list, entry.visibility),
                    name: shorten(&entry.list.name),
                    kind: entry.list.kind,
                }
            })
            .collect()
    }

    /// `tasks` tell what became of the entries that were turned into one.
    pub fn build_list(entry: ListEntry, tasks: &[TaskOccurrence]) -> ListSummary {
        let ListEntry {
            list,
            items,
            visibility,
        } = entry;
        let states: HashMap<TaskId, ItemTask> = tasks
            .iter()
            .map(|task| (task.entry.task.task_id, state_of(task)))
            .collect();
        let row = |item: &ListItem| ItemRow {
            task: item.moved_at.map(|_| {
                let state = states.get(&task_id_of(item)).copied();
                state.unwrap_or(ItemTask::OutOfSight)
            }),
            ..create_row(item, &list.name, visibility)
        };
        let mut done: Vec<_> = items
            .iter()
            .filter(|item| !ListRules::is_open(item))
            .collect();
        done.sort_by_key(|item| {
            let at = item.done.map(|done| done.at).max(item.moved_at);
            (Reverse(at), item.item_id)
        });
        ListSummary {
            open_items: sort_open(&items).into_iter().map(row).collect(),
            done_items: done.into_iter().map(row).collect(),
            known_stores: name_stores(&items).into_values().collect(),
            key: key_of(&list, visibility),
            name: shorten(&list.name),
            kind: list.kind,
        }
    }

    /// What is open on all shopping lists: by store, or all that one store may
    /// have. What does not depend on the store comes last or among the others.
    pub fn build_shopping(filter: &ShoppingFilter, entries: Vec<ListEntry>) -> ShoppingSummary {
        let mut entries = ListEntries::list_active(entries);
        entries.retain(|entry| entry.list.kind == ListKind::Shopping);
        let mut items = ListEntries::list_items(entries);
        items.retain(|entry| ListRules::is_open(&entry.item));
        items.sort_by_key(|entry| order_of(&entry.item));
        let stores = name_stores(items.iter().map(|entry| &entry.item));
        let groups = match &filter.store {
            Some(store) => {
                let wanted = normalize(store);
                items.retain(|entry| {
                    let store = store_of(&entry.item);
                    store.is_none_or(|store| store == wanted)
                });
                vec![(Some(store.clone()), items)]
            }
            None => group_by_store(items, &stores),
        };
        ShoppingSummary {
            groups: groups
                .into_iter()
                .filter(|(_, items)| !items.is_empty())
                .map(|(store, items)| ShoppingGroup {
                    store,
                    items: items.iter().map(create_shopping_row).collect(),
                })
                .collect(),
            stores: stores.into_values().collect(),
        }
    }

    /// For every task that was an entry, the list it comes from.
    pub fn list_origins(entries: Vec<ListEntry>) -> BTreeMap<String, ListLink> {
        ListEntries::list_active(entries)
            .into_iter()
            .flat_map(|entry| {
                let link = ListLink {
                    key: key_of(&entry.list, entry.visibility),
                    name: shorten(&entry.list.name),
                };
                let items = entry.items.into_iter();
                items.map(move |item| (task_id_of(&item).to_string(), link.clone()))
            })
            .collect()
    }
}

/// An entry and the task it was turned into have the same identifier.
pub const fn task_id_of(item: &ListItem) -> TaskId {
    TaskId::from_bytes(item.item_id.to_bytes())
}

const fn state_of(task: &TaskOccurrence) -> ItemTask {
    if task.entry.task.trashed_at.is_some() {
        ItemTask::Trash
    } else if task.is_done {
        ItemTask::Done
    } else {
        ItemTask::Open
    }
}

/// The open ones, those needed soon first, then by when they were created.
fn sort_open(items: &[ListItem]) -> Vec<&ListItem> {
    let mut open: Vec<_> = items
        .iter()
        .filter(|item| ListRules::is_open(item))
        .collect();
    open.sort_by_key(|item| order_of(item));
    open
}

fn order_of(item: &ListItem) -> impl Ord + use<> {
    let urgency = match item.urgency {
        Some(Urgency::Soon) => 0,
        None => 1,
        Some(Urgency::SomeTime) => 2,
    };
    (urgency, item.created_at, item.item_id)
}

/// Upper and lower case and spaces around it make no other store.
fn normalize(store: &str) -> String {
    store.trim().to_lowercase()
}

/// A store without a name is none.
fn store_of(item: &ListItem) -> Option<String> {
    let store = normalize(item.store.as_deref()?);
    (!store.is_empty()).then_some(store)
}

/// Every store in alphabetical order, spelled as it was the first time.
fn name_stores<'a>(items: impl IntoIterator<Item = &'a ListItem>) -> BTreeMap<String, String> {
    let mut stores = BTreeMap::new();
    let mut items: Vec<_> = items.into_iter().collect();
    items.sort_by_key(|item| (item.created_at, item.item_id));
    for item in items {
        if let Some((store, name)) = store_of(item).zip(item.store.as_deref()) {
            stores.entry(store).or_insert_with(|| shorten(name.trim()));
        }
    }
    stores
}

fn group_by_store(
    items: Vec<ItemEntry>,
    stores: &BTreeMap<String, String>,
) -> Vec<(Option<String>, Vec<ItemEntry>)> {
    let mut groups: BTreeMap<Option<String>, Vec<ItemEntry>> = BTreeMap::new();
    for entry in items {
        groups.entry(store_of(&entry.item)).or_default().push(entry);
    }
    let anywhere = groups.remove(&None);
    groups
        .into_iter()
        .map(|(store, items)| (store.and_then(|store| stores.get(&store).cloned()), items))
        .chain(anywhere.map(|items| (None, items)))
        .collect()
}

fn key_of(list: &HouseholdList, visibility: Visibility) -> ListKey {
    ListKey {
        list_id: list.list_id.to_string(),
        is_private: visibility == Visibility::Private,
    }
}

fn create_shopping_row(entry: &ItemEntry) -> ItemRow {
    create_row(&entry.item, &entry.list_name, entry.visibility)
}

fn create_row(item: &ListItem, list_name: &str, visibility: Visibility) -> ItemRow {
    ItemRow {
        key: ItemKey {
            item_id: item.item_id.to_string(),
            is_private: visibility == Visibility::Private,
        },
        list_name: shorten(list_name),
        draft: item.into(),
        task: None,
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        household::{ItemId, ListId, MemberId, Timestamp},
        list::ItemDone,
    };

    use super::*;

    const AT: Timestamp = Timestamp { unix_millis: 50 };

    fn list(number: u8, kind: ListKind, items: Vec<ListItem>) -> ListEntry {
        ListEntry {
            list: HouseholdList {
                list_id: ListId::from_bytes([number; 16]),
                name: format!("List {number}"),
                kind,
                // The one with the higher number is the older one.
                created_at: Timestamp {
                    unix_millis: 100 - i64::from(number),
                },
                trashed_at: None,
            },
            items,
            visibility: Visibility::Shared,
        }
    }

    fn item(text: &str, store: Option<&str>, urgency: Option<Urgency>) -> ListItem {
        let number = text.as_bytes()[0];
        ListItem {
            item_id: ItemId::from_bytes([number; 16]),
            list_id: ListId::from_bytes([1; 16]),
            text: text.into(),
            store: store.map(Into::into),
            urgency,
            done: None,
            moved_at: None,
            reset_id: None,
            created_at: Timestamp {
                unix_millis: i64::from(number),
            },
        }
    }

    fn done(at: i64, item: ListItem) -> ListItem {
        let done = ItemDone {
            at: Timestamp { unix_millis: at },
            by: MemberId::from_bytes([1; 16]),
        };
        ListItem {
            done: Some(done),
            ..item
        }
    }

    fn moved(at: i64, item: ListItem) -> ListItem {
        ListItem {
            moved_at: Some(Timestamp { unix_millis: at }),
            ..item
        }
    }

    fn texts(items: &[ItemRow]) -> Vec<&str> {
        items.iter().map(|item| item.draft.text.as_str()).collect()
    }

    const SOON: Option<Urgency> = Some(Urgency::Soon);
    const SOME_TIME: Option<Urgency> = Some(Urgency::SomeTime);

    #[test]
    fn lists_show_their_first_open_entries_and_trash_the_latest_first() {
        let items = vec![
            item("A", None, SOME_TIME),
            item("B", None, None),
            done(1, item("C", None, SOON)),
            item("D", None, None),
            item("E", None, SOON),
        ];
        let trashed = |number, at| {
            let mut entry = list(number, ListKind::Topic, Vec::new());
            entry.list.trashed_at = Some(Timestamp { unix_millis: at });
            entry
        };
        let mut private = list(1, ListKind::Shopping, items);
        private.visibility = Visibility::Private;
        let entries = vec![
            private,
            list(2, ListKind::Topic, Vec::new()),
            trashed(3, 1),
            trashed(4, 2),
        ];
        let build = |filter| ListOverview::build_lists(filter, entries.clone());
        let names =
            |rows: &[ListRow]| -> Vec<String> { rows.iter().map(|row| row.name.clone()).collect() };
        let active = build(ListFilter::Active);
        assert_eq!(names(&active), ["List 2", "List 1"]);
        assert_eq!(active[0].first_items, [""; 0]);
        assert_eq!(active[1].first_items, ["E", "B", "D"]);
        assert_eq!(active[1].kind, ListKind::Shopping);
        assert_eq!(
            active
                .iter()
                .map(|row| row.key.is_private)
                .collect::<Vec<_>>(),
            [false, true]
        );
        assert_eq!(names(&build(ListFilter::Trash)), ["List 4", "List 3"]);
    }

    #[test]
    fn a_list_shows_open_entries_by_urgency_and_the_others_latest_first() {
        let items = vec![
            item("A", Some("rewe"), SOME_TIME),
            item("B", None, None),
            done(5, item("C", Some(" Rewe"), None)),
            item("D", Some("Aldi"), SOON),
            moved(7, item("E", None, None)),
            done(6, item("F", None, None)),
        ];
        let shown = ListOverview::build_list(list(1, ListKind::Shopping, items), &[]);
        assert_eq!(texts(&shown.open_items), ["D", "B", "A"]);
        assert_eq!(texts(&shown.done_items), ["E", "F", "C"]);
        assert_eq!(shown.known_stores, ["Aldi", "rewe"]);
        assert_eq!(shown.open_items[0].task, None);
        assert_eq!(shown.open_items[0].list_name, "List 1");
        assert_eq!(shown.done_items[0].task, Some(ItemTask::OutOfSight));
        assert_eq!(shown.done_items[1].task, None);
    }

    #[test]
    fn shopping_is_grouped_by_store_whatever_its_spelling() {
        let mut trashed = list(4, ListKind::Shopping, vec![item("T", None, None)]);
        trashed.list.trashed_at = Some(AT);
        let entries = vec![
            list(
                1,
                ListKind::Shopping,
                vec![
                    item("A", Some("Rossmann"), None),
                    item("B", None, None),
                    done(1, item("C", Some("Edeka"), None)),
                    item("D", Some("rossmann "), SOON),
                ],
            ),
            list(
                2,
                ListKind::Shopping,
                vec![
                    item("E", Some("ROSSMANN"), SOON),
                    item("F", Some("Aldi"), None),
                    item("G", Some(" "), SOON),
                ],
            ),
            list(3, ListKind::Topic, vec![item("H", Some("Aldi"), None)]),
            trashed,
        ];
        let build = |store: Option<&str>| {
            let store = store.map(Into::into);
            let shown = ListOverview::build_shopping(&ShoppingFilter { store }, entries.clone());
            assert_eq!(shown.stores, ["Aldi", "Rossmann"]);
            let groups = shown.groups.iter();
            groups
                .map(|group| (group.store.clone(), texts(&group.items).join("")))
                .collect::<Vec<_>>()
        };
        let group = |store: &str, items: &str| (Some(store.to_owned()), items.to_owned());
        let all = [
            group("Aldi", "F"),
            group("Rossmann", "DEA"),
            (None, "GB".to_owned()),
        ];
        assert_eq!(build(None), all);
        // Whatever can be had anywhere is there, too.
        assert_eq!(build(Some("Rossmann")), [group("Rossmann", "DEGAB")]);
        assert_eq!(build(Some("aldi")), [group("aldi", "GBF")]);
        let nothing = ShoppingFilter { store: None };
        assert_eq!(
            ListOverview::build_shopping(&nothing, Vec::new()).groups,
            []
        );
    }

    #[test]
    fn a_task_knows_the_list_it_comes_from_unless_that_is_in_the_trash() {
        let mut trashed = list(2, ListKind::Topic, vec![item("B", None, None)]);
        trashed.list.trashed_at = Some(AT);
        let entry = list(1, ListKind::Topic, vec![item("A", None, None)]);
        let origins = ListOverview::list_origins(vec![entry, trashed]);
        assert_eq!(origins.len(), 1);
        let id = TaskId::from_bytes([b'A'; 16]).to_string();
        assert_eq!(origins[&id].name, "List 1");
    }
}
