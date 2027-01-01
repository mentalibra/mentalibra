//! Reads and writes single values of an area document.

use std::collections::BTreeSet;

use automerge::{
    AutoCommit, ObjId, ObjType, ROOT, ReadDoc, ScalarValue, Value, transaction::Transactable,
};

use crate::household::{AreaDocument, MemberId};

/// Far more than a text may have, also if two wrote in it at once. Another
/// device can write anything.
pub(crate) const MOST_CHARS: usize = 20_000;

// Writing: only ever to maps found or created here, which Automerge accepts.

pub(crate) fn put(
    document: &mut AutoCommit,
    map: &ObjId,
    key: &str,
    value: impl Into<ScalarValue>,
) {
    document
        .put(map, key, value)
        .expect("a map takes any value");
}

/// Removes a value, if there is one.
pub(crate) fn delete(document: &mut AutoCommit, map: &ObjId, key: &str) {
    document.delete(map, key).expect("a map loses any key");
}

pub(crate) fn put_or_delete(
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

/// The map under `key`, created if it is missing.
pub(crate) fn map_in(document: &mut AutoCommit, parent: &ObjId, key: &str) -> ObjId {
    child(document, parent, key).unwrap_or_else(|| new_map(document, parent, key))
}

/// An empty map under `key`, in place of whatever was there.
pub(crate) fn new_map(document: &mut AutoCommit, parent: &ObjId, key: &str) -> ObjId {
    document
        .put_object(parent, key, ObjType::Map)
        .expect("a map takes any object")
}

/// Writes which persons belong to something, each on their own.
pub(crate) fn write_ids(
    document: &mut AutoCommit,
    entry: &ObjId,
    key: &str,
    ids: &BTreeSet<MemberId>,
) {
    let stored = ids_in(document, entry, key);
    if stored == *ids {
        return;
    }
    let map = map_in(document, entry, key);
    for removed in stored.difference(ids) {
        delete(document, &map, &removed.to_string());
    }
    for added in ids.difference(&stored) {
        put(document, &map, &added.to_string(), true);
    }
}

/// An empty text under `key` in which several devices can write at once.
pub(crate) fn new_long_text(document: &mut AutoCommit, parent: &ObjId, key: &str) -> ObjId {
    document
        .put_object(parent, key, ObjType::Text)
        .expect("a map takes any object")
}

/// Changes only the places in which the text differs, so that what somebody
/// else adds at the same time is kept.
pub(crate) fn update_long_text(document: &mut AutoCommit, map: &ObjId, key: &str, text: &str) {
    let id =
        find_long_text(document, map, key).unwrap_or_else(|| new_long_text(document, map, key));
    document
        .update_text(&id, text)
        .expect("a text takes any other");
}

/// Copies a map with everything in it, also what this app does not know, to
/// the root of another document.
pub(crate) fn copy_map(from: &AutoCommit, map: &ObjId, to: &mut AutoCommit, key: &str) -> ObjId {
    let content = from.hydrate(map, None).expect("the map was just read");
    to.batch_create_object(ROOT, key, &content, false)
        .expect("a map takes any object")
}

/// Ends the change. What is derived from the document afterwards is a change
/// of its own: a device that got the first one can take the next.
pub(crate) fn commit(mut area: AreaDocument) -> AreaDocument {
    area.document.commit();
    area
}

// Reading: anything missing or of another type is `None`.

pub(crate) fn scalar(document: &AutoCommit, map: &ObjId, key: &str) -> Option<ScalarValue> {
    let (value, _) = document.get(map, key).ok()??;
    value.into_scalar().ok()
}

/// Every value under `key`, also those that lost against another one.
pub(crate) fn values<'a>(
    document: &'a AutoCommit,
    map: &ObjId,
    key: &str,
) -> impl Iterator<Item = (Value<'a>, ObjId)> {
    document.get_all(map, key).unwrap_or_default().into_iter()
}

pub(crate) fn text(document: &AutoCommit, map: &ObjId, key: &str) -> Option<String> {
    scalar(document, map, key)?.into_string().ok()
}

pub(crate) fn long_text(document: &AutoCommit, map: &ObjId, key: &str) -> Option<String> {
    document.text(find_long_text(document, map, key)?).ok()
}

fn find_long_text(document: &AutoCommit, map: &ObjId, key: &str) -> Option<ObjId> {
    let (value, id) = document.get(map, key).ok()??;
    (value.to_objtype() == Some(ObjType::Text)).then_some(id)
}

pub(crate) fn ids_in(document: &AutoCommit, entry: &ObjId, key: &str) -> BTreeSet<MemberId> {
    let Some(map) = child(document, entry, key) else {
        return BTreeSet::new();
    };
    document
        .keys(&map)
        .filter(|id| scalar(document, &map, id) == Some(true.into()))
        .filter_map(|id| MemberId::parse(&id))
        .collect()
}

pub(crate) fn number(document: &AutoCommit, map: &ObjId, key: &str) -> Option<i64> {
    scalar(document, map, key)?.as_i64()
}

pub(crate) fn child(document: &AutoCommit, parent: &ObjId, key: &str) -> Option<ObjId> {
    let (value, id) = document.get(parent, key).ok()??;
    (value.to_objtype() == Some(ObjType::Map)).then_some(id)
}

/// As much of a text as this app can deal with.
pub(crate) fn shorten(text: Option<String>) -> String {
    let text = text.unwrap_or_default();
    match text.char_indices().nth(MOST_CHARS) {
        Some((end, _)) => text[..end].into(),
        None => text,
    }
}

/// The value that counts, and the others that were written at the same time.
pub(crate) fn read_all<T: PartialEq>(
    document: &AutoCommit,
    entry: &ObjId,
    key: &str,
    decode: impl Fn(&str) -> Option<T>,
) -> (Option<T>, Vec<T>) {
    let counting = text(document, entry, key).and_then(|text| decode(&text));
    let mut others = Vec::new();
    for (value, _) in values(document, entry, key) {
        if let Some(value) = value.as_str().and_then(&decode)
            && Some(&value) != counting.as_ref()
            && !others.contains(&value)
        {
            others.push(value);
        }
    }
    (counting, others)
}
