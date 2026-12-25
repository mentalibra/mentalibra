//! Entries whose fields are single values at the root of a document.

use std::collections::{BTreeMap, BTreeSet};

use automerge::{AutoCommit, ROOT, ReadDoc, ScalarValue, iter::MapRangeItem};

use crate::document_fields::{delete, put};

/// Reads and writes the fields of an entry. All keys of one entry begin with
/// the same prefix. Without a map of its own, an entry that several devices
/// create at the same time is one entry with the fields of all of them.
#[derive(Debug)]
pub(crate) struct EntryFields;

/// The fields of an entry, without the prefix.
pub(crate) type Fields = BTreeMap<String, ScalarValue>;

impl EntryFields {
    pub fn read(document: &AutoCommit, prefix: &str) -> Fields {
        items(document, prefix)
            .filter_map(|item| {
                let value = item.value.into_value().into_scalar().ok()?;
                Some((item.key[prefix.len()..].to_owned(), value))
            })
            .collect()
    }

    /// Sets the fields, or removes those without a value. All others stay.
    /// Every value set is a new one, even if it is the same as before: a
    /// removal elsewhere at the same time does not take it along.
    pub fn write(
        document: &mut AutoCommit,
        prefix: &str,
        fields: impl IntoIterator<Item = (String, Option<ScalarValue>)>,
    ) {
        for (field, value) in fields {
            let key = format!("{prefix}{field}");
            delete(document, &ROOT, &key);
            if let Some(value) = value {
                put(document, &ROOT, &key, value);
            }
        }
    }

    pub fn remove(document: &mut AutoCommit, prefix: &str) {
        let keys: Vec<_> = keys(document, prefix).collect();
        for key in keys {
            delete(document, &ROOT, &key);
        }
    }

    /// What stands between `kind` and the next colon, once each.
    pub fn list_ids(document: &AutoCommit, kind: &str) -> BTreeSet<String> {
        keys(document, kind)
            .filter_map(|key| Some(key[kind.len()..].split_once(':')?.0.to_owned()))
            .collect()
    }
}

fn keys(document: &AutoCommit, prefix: &str) -> impl Iterator<Item = String> {
    items(document, prefix).map(|item| item.key.into_owned())
}

/// Reads only what begins with the prefix, which ends with a colon: a calendar has thousands of keys,
/// and looks for every event among them.
fn items<'a>(document: &'a AutoCommit, prefix: &str) -> impl Iterator<Item = MapRangeItem<'a>> {
    // In the order of text, a semicolon comes right after a colon.
    let end = format!("{};", prefix.trim_end_matches(':'));
    document.map_range(ROOT, prefix.to_owned()..end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(document: &AutoCommit) -> String {
        let fields = EntryFields::read(document, "event:1:").into_iter();
        fields
            .map(|(field, value)| format!("{field}={value} "))
            .collect()
    }

    fn write(document: &mut AutoCommit, changes: &[(&str, Option<&str>)]) {
        let changes = changes.iter();
        let changes = changes.map(|(field, value)| ((*field).to_owned(), value.map(Into::into)));
        EntryFields::write(document, "event:1:", changes);
    }

    #[test]
    fn an_entry_created_twice_at_once_has_the_fields_of_both() {
        let mut one = AutoCommit::new();
        let mut other = one.fork();
        write(&mut one, &[("a", Some("1"))]);
        write(&mut other, &[("b", Some("2"))]);
        let mut late = other.fork();
        late.merge(&mut one).unwrap();
        one.merge(&mut other).unwrap();
        for document in [&one, &late] {
            assert_eq!(fields(document), "a=\"1\" b=\"2\" ");
        }
    }

    #[test]
    fn a_field_written_again_survives_a_removal_at_the_same_time() {
        let mut one = AutoCommit::new();
        write(&mut one, &[("a", Some("1")), ("b", Some("2"))]);
        let mut other = one.fork();
        EntryFields::remove(&mut one, "event:1:");
        assert_eq!(fields(&one), "");
        write(&mut other, &[("a", Some("1"))]);
        one.merge(&mut other).unwrap();
        assert_eq!(fields(&one), "a=\"1\" ");
    }

    #[test]
    fn other_entries_and_fields_are_left_alone() {
        let mut document = AutoCommit::new();
        write(&mut document, &[("a", Some("1")), ("b", Some("2"))]);
        write(&mut document, &[("a", None), ("c", None)]);
        assert_eq!(fields(&document), "b=\"2\" ");
        for prefix in ["event:12:", "other:1:"] {
            EntryFields::write(&mut document, prefix, [("x".into(), Some(true.into()))]);
        }
        let ids = EntryFields::list_ids(&document, "event:");
        assert_eq!(ids, BTreeSet::from(["1".into(), "12".into()]));
        EntryFields::remove(&mut document, "event:1:");
        assert_eq!(document.keys(ROOT).count(), 2);
    }
}
