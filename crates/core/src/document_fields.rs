//! Reads and writes single values of an area document.

use automerge::{
    AutoCommit, ObjId, ObjType, ROOT, ReadDoc, ScalarValue, Value, transaction::Transactable,
};

use crate::household::AreaDocument;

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

pub(crate) fn number(document: &AutoCommit, map: &ObjId, key: &str) -> Option<i64> {
    scalar(document, map, key)?.as_i64()
}

pub(crate) fn child(document: &AutoCommit, parent: &ObjId, key: &str) -> Option<ObjId> {
    let (value, id) = document.get(parent, key).ok()??;
    (value.to_objtype() == Some(ObjType::Map)).then_some(id)
}
