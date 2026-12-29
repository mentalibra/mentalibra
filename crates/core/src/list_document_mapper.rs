//! Translates between lists and the document of the area they are kept in.

use std::collections::BTreeMap;

use automerge::{AutoCommit, ObjId, ROOT, ReadDoc, ScalarValue};

use crate::{
    area_schema as schema,
    document_fields::{child, delete, new_map, number, put, text},
    household::{AreaDocument, ItemId, ListId, MemberId, ResetId, Timestamp},
    list::{HouseholdList, ItemDone, ListItem, ListKind, Urgency},
    list_draft::ListEntry,
    visibility::Visibility,
};

/// Writes and reads lists and their entries. Each has an entry of its own at
/// the root, for the same reason as in `PersonDocumentMapper`. So two persons
/// can check off and add at the same time.
#[derive(Debug)]
pub struct ListDocumentMapper;

impl ListDocumentMapper {
    /// Writes only what differs, so that a change made elsewhere at the same
    /// time is kept. The kind of a list never changes.
    pub fn write(mut area: AreaDocument, list: &HouseholdList) -> AreaDocument {
        let document = &mut area.document;
        let field = schema::list_key(list.list_id);
        let entry = child(document, &ROOT, &field).unwrap_or_else(|| {
            let entry = create_entry(document, &field, list.created_at);
            put(document, &entry, schema::KIND, encode_kind(list.kind));
            entry
        });
        if text(document, &entry, schema::NAME).as_ref() != Some(&list.name) {
            put(document, &entry, schema::NAME, list.name.as_str());
        }
        write_time(document, &entry, schema::TRASHED_AT, list.trashed_at);
        area
    }

    /// Writes only what differs, too. An entry never changes its list.
    pub fn write_item(mut area: AreaDocument, item: &ListItem) -> AreaDocument {
        let document = &mut area.document;
        let field = schema::list_item_key(item.item_id);
        let entry = child(document, &ROOT, &field).unwrap_or_else(|| {
            let entry = create_entry(document, &field, item.created_at);
            put(document, &entry, schema::LIST_ID, item.list_id.to_string());
            entry
        });
        if text(document, &entry, schema::TEXT).as_ref() != Some(&item.text) {
            put(document, &entry, schema::TEXT, item.text.as_str());
        }
        if text(document, &entry, schema::STORE) != item.store {
            put_or_delete(document, &entry, schema::STORE, item.store.as_deref());
        }
        if urgency_in(document, &entry) != item.urgency {
            let urgency = item.urgency.map(encode_urgency);
            put_or_delete(document, &entry, schema::URGENCY, urgency);
        }
        if done_in(document, &entry) != item.done {
            write_done(document, &entry, item.done);
        }
        write_time(document, &entry, schema::MOVED_AT, item.moved_at);
        if reset_id_in(document, &entry) != item.reset_id {
            let reset_id = item.reset_id.map(|id| id.to_string());
            put_or_delete(document, &entry, schema::RESET_ID, reset_id);
        }
        area
    }

    /// Removes the entry for good. `None` if it is not there.
    pub fn remove_item(mut area: AreaDocument, item_id: ItemId) -> Option<AreaDocument> {
        let field = schema::list_item_key(item_id);
        child(&area.document, &ROOT, &field)?;
        delete(&mut area.document, &ROOT, &field);
        Some(area)
    }

    /// Every list with a readable name, ordered by identifier, and its entries
    /// with a readable text, ordered alike. An entry without its list is left
    /// out: the list may still be on its way.
    pub fn list(area: &AreaDocument, visibility: Visibility) -> Vec<ListEntry> {
        let document = &area.document;
        let mut items: BTreeMap<ListId, Vec<ListItem>> = BTreeMap::new();
        let mut lists = Vec::new();
        for field in document.keys(ROOT) {
            if let Some(item) = item_in(document, &field) {
                items.entry(item.list_id).or_default().push(item);
            } else {
                lists.extend(list_in(document, &field));
            }
        }
        lists
            .into_iter()
            .map(|list| ListEntry {
                items: items.remove(&list.list_id).unwrap_or_default(),
                list,
                visibility,
            })
            .collect()
    }
}

fn create_entry(document: &mut AutoCommit, field: &str, created_at: Timestamp) -> ObjId {
    let entry = new_map(document, &ROOT, field);
    put(document, &entry, schema::CREATED_AT, created_at.unix_millis);
    entry
}

fn write_time(document: &mut AutoCommit, entry: &ObjId, key: &str, time: Option<Timestamp>) {
    if time_in(document, entry, key) != time {
        put_or_delete(document, entry, key, time.map(|time| time.unix_millis));
    }
}

/// Replaces it as a whole: the time of one device and the person of another
/// must not come together.
fn write_done(document: &mut AutoCommit, entry: &ObjId, done: Option<ItemDone>) {
    match done {
        Some(ItemDone { at, by }) => {
            let map = new_map(document, entry, schema::DONE);
            put(document, &map, schema::AT, at.unix_millis);
            put(document, &map, schema::BY, by.to_string());
        }
        None => delete(document, entry, schema::DONE),
    }
}

/// For a value that differs from what is stored, so there is one to delete.
fn put_or_delete(
    document: &mut AutoCommit,
    entry: &ObjId,
    key: &str,
    value: Option<impl Into<ScalarValue>>,
) {
    match value {
        Some(value) => put(document, entry, key, value),
        None => delete(document, entry, key),
    }
}

fn list_in(document: &AutoCommit, field: &str) -> Option<HouseholdList> {
    let list_id = ListId::parse(field.strip_prefix(schema::LIST)?)?;
    let entry = child(document, &ROOT, field)?;
    Some(HouseholdList {
        list_id,
        name: text(document, &entry, schema::NAME)?,
        kind: kind_in(document, &entry),
        created_at: created_at_in(document, &entry),
        trashed_at: time_in(document, &entry, schema::TRASHED_AT),
    })
}

fn item_in(document: &AutoCommit, field: &str) -> Option<ListItem> {
    let item_id = ItemId::parse(field.strip_prefix(schema::LIST_ITEM)?)?;
    let entry = child(document, &ROOT, field)?;
    Some(ListItem {
        item_id,
        list_id: ListId::parse(&text(document, &entry, schema::LIST_ID)?)?,
        text: text(document, &entry, schema::TEXT)?,
        store: text(document, &entry, schema::STORE),
        urgency: urgency_in(document, &entry),
        done: done_in(document, &entry),
        moved_at: time_in(document, &entry, schema::MOVED_AT),
        reset_id: reset_id_in(document, &entry),
        created_at: created_at_in(document, &entry),
    })
}

fn time_in(document: &AutoCommit, entry: &ObjId, key: &str) -> Option<Timestamp> {
    let unix_millis = number(document, entry, key)?;
    Some(Timestamp { unix_millis })
}

fn created_at_in(document: &AutoCommit, entry: &ObjId) -> Timestamp {
    let unset = Timestamp { unix_millis: 0 };
    time_in(document, entry, schema::CREATED_AT).unwrap_or(unset)
}

fn reset_id_in(document: &AutoCommit, entry: &ObjId) -> Option<ResetId> {
    ResetId::parse(&text(document, entry, schema::RESET_ID)?)
}

fn done_in(document: &AutoCommit, entry: &ObjId) -> Option<ItemDone> {
    let done = child(document, entry, schema::DONE)?;
    Some(ItemDone {
        at: time_in(document, &done, schema::AT)?,
        by: MemberId::parse(&text(document, &done, schema::BY)?)?,
    })
}

const fn encode_kind(kind: ListKind) -> &'static str {
    match kind {
        ListKind::Topic => "topic",
        ListKind::Shopping => "shopping",
    }
}

/// A kind this app does not know is a list all the same.
fn kind_in(document: &AutoCommit, entry: &ObjId) -> ListKind {
    match text(document, entry, schema::KIND).as_deref() {
        Some("shopping") => ListKind::Shopping,
        _ => ListKind::Topic,
    }
}

const fn encode_urgency(urgency: Urgency) -> &'static str {
    match urgency {
        Urgency::Soon => "soon",
        Urgency::SomeTime => "some_time",
    }
}

fn urgency_in(document: &AutoCommit, entry: &ObjId) -> Option<Urgency> {
    match text(document, entry, schema::URGENCY)?.as_str() {
        "soon" => Some(Urgency::Soon),
        "some_time" => Some(Urgency::SomeTime),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        household_document_mapper::{HouseholdDocumentMapper, test_data::*},
        list_draft::test_data::{item, list},
        list_item_update::ListItemUpdate,
        task_document_mapper::TaskDocumentMapper,
        task_draft::test_data::task_entry,
    };

    type Mapper = ListDocumentMapper;

    const AT: Timestamp = Timestamp { unix_millis: 9 };
    const ALEX: MemberId = MemberId::from_bytes([1; 16]);
    const ROBIN: MemberId = MemberId::from_bytes([2; 16]);

    fn fork(area: &mut AreaDocument) -> AreaDocument {
        AreaDocument {
            area_id: area.area_id,
            document: area.document.fork(),
        }
    }

    fn lists(area: &AreaDocument) -> Vec<ListEntry> {
        Mapper::list(area, Visibility::Shared)
    }

    fn entry(number: u8, items: Vec<ListItem>) -> ListEntry {
        ListEntry {
            list: list(number),
            items,
            visibility: Visibility::Shared,
        }
    }

    fn done_by(by: MemberId, item: ListItem) -> ListItem {
        ListItem {
            done: Some(ItemDone { at: AT, by }),
            ..item
        }
    }

    fn full(item: ListItem) -> ListItem {
        ListItem {
            store: Some("Rossmann".into()),
            urgency: Some(Urgency::Soon),
            moved_at: Some(AT),
            reset_id: Some(ResetId::from_bytes([3; 16])),
            ..done_by(ALEX, item)
        }
    }

    /// The family area with list 1 and its open entry 10.
    fn family() -> AreaDocument {
        let area = Mapper::write(founding_documents().remove(0), &list(1));
        Mapper::write_item(area, &item(1, 10))
    }

    /// Merges in both directions, which must come to the same.
    fn items_after_merge(mut one: AreaDocument, mut other: AreaDocument) -> Vec<ListItem> {
        let mut turned = fork(&mut other);
        turned.document.merge(&mut one.document).unwrap();
        one.document.merge(&mut other.document).unwrap();
        assert_eq!(lists(&turned), lists(&one));
        lists(&one).remove(0).items
    }

    #[test]
    fn lists_are_read_as_they_were_written() {
        let topic = HouseholdList {
            kind: ListKind::Topic,
            trashed_at: Some(AT),
            ..list(2)
        };
        let mut area = Mapper::write(family(), &topic);
        let later = ListItem {
            urgency: Some(Urgency::SomeTime),
            ..item(1, 12)
        };
        for item in [full(item(1, 11)), later.clone(), item(2, 20)] {
            area = Mapper::write_item(area, &item);
        }
        let expected = [
            entry(1, vec![item(1, 10), full(item(1, 11)), later]),
            ListEntry {
                list: topic,
                ..entry(2, vec![item(2, 20)])
            },
        ];
        assert_eq!(lists(&area), expected);
        let before = HouseholdDocumentMapper::read_household(&[family()]);
        assert_eq!(HouseholdDocumentMapper::read_household(&[area]), before);
    }

    #[test]
    fn everything_can_be_taken_back() {
        let mut area = family();
        for item in [full(item(1, 10)), item(1, 10)] {
            area = Mapper::write_item(area, &item);
            assert_eq!(lists(&area)[0].items, [item]);
        }
        let trashed = HouseholdList {
            trashed_at: Some(AT),
            name: "Drugstore".into(),
            ..list(1)
        };
        for list in [trashed, list(1)] {
            area = Mapper::write(area, &list);
            assert_eq!(lists(&area)[0].list, list);
        }
    }

    #[test]
    fn writing_the_same_again_changes_nothing() {
        let mut area = Mapper::write_item(family(), &full(item(1, 11)));
        let heads = area.document.get_heads();
        area = Mapper::write(area, &list(1));
        area = Mapper::write_item(area, &full(item(1, 11)));
        area = Mapper::write_item(area, &item(1, 10));
        assert_eq!(area.document.get_heads(), heads);
    }

    #[test]
    fn two_persons_check_off_edit_and_add_at_the_same_time() {
        let mut one = family();
        let mut other = fork(&mut one);
        one = Mapper::write_item(one, &done_by(ALEX, item(1, 10)));
        one = Mapper::write_item(one, &item(1, 11));
        let renamed = ListItem {
            text: "Hand soap".into(),
            ..item(1, 10)
        };
        other = Mapper::write_item(other, &renamed);
        other = Mapper::write_item(other, &item(1, 12));
        let expected = [done_by(ALEX, renamed), item(1, 11), item(1, 12)];
        assert_eq!(items_after_merge(one, other), expected);
    }

    #[test]
    fn checked_off_twice_is_checked_off_once() {
        let mut one = family();
        let mut other = fork(&mut one);
        one = Mapper::write_item(one, &done_by(ALEX, item(1, 10)));
        other = Mapper::write_item(other, &done_by(ROBIN, item(1, 10)));
        let items = items_after_merge(one, other);
        let done = [ALEX, ROBIN].map(|by| vec![done_by(by, item(1, 10))]);
        assert!(done.contains(&items));
    }

    #[test]
    fn a_reset_opens_only_what_was_done_before() {
        let reset_id = ResetId::from_bytes([3; 16]);
        let reset = |area: AreaDocument| {
            let items = lists(&area).remove(0).items;
            let (items, _) = ListItemUpdate::reset(items, reset_id);
            items.iter().fold(area, Mapper::write_item)
        };
        let mut one = Mapper::write_item(family(), &done_by(ALEX, item(1, 11)));
        let mut other = fork(&mut one);
        one = reset(one);
        other = Mapper::write_item(other, &done_by(ROBIN, item(1, 10)));
        let open = ListItem {
            reset_id: Some(reset_id),
            ..item(1, 11)
        };
        let expected = [done_by(ROBIN, item(1, 10)), open];
        assert_eq!(items_after_merge(one, other), expected);
    }

    #[test]
    fn turned_into_a_task_twice_there_is_one_task() {
        let mut one = family();
        let mut other = fork(&mut one);
        let moved = ListItem {
            moved_at: Some(AT),
            ..item(1, 10)
        };
        let task = task_entry(10, Visibility::Shared).task;
        for area in [&mut one, &mut other] {
            let written = Mapper::write_item(fork(area), &moved);
            *area = TaskDocumentMapper::write(written, &task);
        }
        one.document.merge(&mut other.document).unwrap();
        assert_eq!(lists(&one)[0].items, [moved]);
        assert_eq!(TaskDocumentMapper::list(&one, Visibility::Shared).len(), 1);
    }

    #[test]
    fn an_entry_added_to_a_list_in_the_trash_comes_back_with_it() {
        let mut one = family();
        let mut other = fork(&mut one);
        let trashed = HouseholdList {
            trashed_at: Some(AT),
            ..list(1)
        };
        one = Mapper::write(one, &trashed);
        other = Mapper::write_item(other, &item(1, 11));
        one.document.merge(&mut other.document).unwrap();
        assert_eq!(lists(&one)[0].list, trashed);
        one = Mapper::write(one, &list(1));
        let expected = entry(1, vec![item(1, 10), item(1, 11)]);
        assert_eq!(lists(&one), [expected]);
    }

    #[test]
    fn a_removed_entry_is_gone() {
        let remove = |area, number| Mapper::remove_item(area, ItemId::from_bytes([number; 16]));
        let area = Mapper::write_item(family(), &item(1, 11));
        let area = remove(area, 10).unwrap();
        assert_eq!(lists(&area)[0].items, [item(1, 11)]);
        assert!(remove(area, 10).is_none());
    }

    #[test]
    fn what_another_device_broke_leaves_the_rest_usable() {
        let mut area = family();
        // Its list is unknown here.
        area = Mapper::write_item(area, &item(7, 11));
        let long = ListItem {
            text: "x".repeat(1_000_000),
            ..item(1, 12)
        };
        area = Mapper::write_item(area, &long);
        area = Mapper::write_item(area, &full(item(1, 13)));
        for number in [14, 15] {
            area = Mapper::write_item(area, &item(1, number));
        }
        area = Mapper::write(area, &list(3));
        area = Mapper::write(area, &list(4));
        let document = &mut area.document;
        let entry_of = |document: &AutoCommit, field: String| {
            child(document, &ROOT, &field).expect("it was just written")
        };
        let item_field = |number| schema::list_item_key(ItemId::from_bytes([number; 16]));
        let list_field = |number| schema::list_key(ListId::from_bytes([number; 16]));
        let broken = entry_of(document, item_field(13));
        put(document, &broken, schema::STORE, 1);
        put(document, &broken, schema::URGENCY, "never");
        put(document, &broken, schema::DONE, true);
        put(document, &broken, schema::MOVED_AT, "now");
        put(document, &broken, schema::RESET_ID, 1);
        delete(document, &broken, schema::CREATED_AT);
        let without_text = entry_of(document, item_field(14));
        put(document, &without_text, schema::TEXT, 1);
        let without_list = entry_of(document, item_field(15));
        put(document, &without_list, schema::LIST_ID, "no id");
        let without_name = entry_of(document, list_field(3));
        delete(document, &without_name, schema::NAME);
        let unknown_kind = entry_of(document, list_field(4));
        put(document, &unknown_kind, schema::KIND, "wishes");
        for field in ["list:x", "list_item:x"] {
            new_map(document, &ROOT, field);
        }
        put(document, &ROOT, &list_field(5), 1);
        put(document, &ROOT, &item_field(16), 1);

        let bare = ListItem {
            created_at: Timestamp { unix_millis: 0 },
            ..item(1, 13)
        };
        let topic = HouseholdList {
            kind: ListKind::Topic,
            ..list(4)
        };
        let expected = [
            entry(1, vec![item(1, 10), long, bare.clone()]),
            ListEntry {
                list: topic,
                ..entry(4, Vec::new())
            },
        ];
        assert_eq!(lists(&area), expected);
        // What this app cannot read stays, unless it gets a new value.
        let heads = area.document.get_heads();
        area = Mapper::write_item(area, &bare);
        assert_eq!(area.document.get_heads(), heads);
        let repaired = full(bare);
        area = Mapper::write_item(area, &repaired);
        assert_eq!(lists(&area)[0].items[2], repaired);
    }
}
