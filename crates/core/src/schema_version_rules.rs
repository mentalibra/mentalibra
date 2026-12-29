//! Which versions of the layout may stand in an area, and how it gets a
//! higher one: with the first entry that older apps would misread.

use automerge::{AutoCommit, ObjId, ROOT, ScalarValue};

use crate::{
    area_schema::{SCHEMA, SCHEMA_VERSION},
    document_fields::values,
    household_document_mapper::is_background,
};

/// Checks the version in an area, whoever wrote it.
///
/// A new area begins with 0. Every device may raise it, also at the same time.
/// Nobody may write 0 again: whoever has heard of the higher version would
/// turn that down and the others would not, and they could never sync again.
/// Only a background area can have several 0, because every device of its
/// person creates it.
#[derive(Debug)]
pub struct SchemaVersionRules;

impl SchemaVersionRules {
    /// Whether this app can read the area.
    pub fn is_known(document: &AutoCommit) -> bool {
        let writes = list_writes(document);
        let is_first = writes.len() == 1 || is_background(document);
        !writes.is_empty()
            && writes.iter().all(|(version, _)| match version {
                Some(0) => is_first,
                version => is_raised(*version),
            })
    }

    /// Whether a newer app wrote it, even if another version hides that.
    pub fn is_newer(document: &AutoCommit) -> bool {
        find_highest(document) > Some(SCHEMA_VERSION)
    }

    /// Whether the version may be the one of `own` after a merge.
    pub fn may_follow(own: &AutoCommit, merged: &AutoCommit) -> bool {
        let own_writes = list_writes(own);
        let is_background = is_background(own);
        find_highest(merged) >= find_highest(own)
            && list_writes(merged).iter().all(|write| match write.0 {
                Some(0) => is_background || own_writes.contains(write),
                version => is_raised(version),
            })
    }
}

fn is_raised(version: Option<i64>) -> bool {
    version.is_some_and(|version| (1..=SCHEMA_VERSION).contains(&version))
}

/// `None` if there is no version at all.
fn find_highest(document: &AutoCommit) -> Option<i64> {
    let versions = list_writes(document).into_iter();
    versions.filter_map(|(version, _)| version).max()
}

/// Every version somebody wrote, `None` for what is none, and that write.
fn list_writes(document: &AutoCommit) -> Vec<(Option<i64>, ObjId)> {
    let writes = values(document, &ROOT, SCHEMA);
    writes
        .map(|(value, id)| match value.as_scalar() {
            Some(ScalarValue::Int(version)) => (Some(*version), id),
            _ => (None, id),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use automerge::transaction::Transactable;

    use super::*;
    use crate::{
        household::{AreaDocument, AreaId},
        household_document_mapper::{HouseholdDocumentMapper, test_data::founding_documents},
    };

    fn family() -> AutoCommit {
        founding_documents().remove(0).document
    }

    fn background() -> AutoCommit {
        let area_id = AreaId::from_bytes([1; 16]);
        let AreaDocument { document, .. } =
            HouseholdDocumentMapper::write_background_document(area_id);
        document
    }

    fn write(document: &mut AutoCommit, version: impl Into<ScalarValue>) -> AutoCommit {
        let mut written = document.fork();
        // Automerge leaves out a write that changes nothing.
        written.delete(ROOT, SCHEMA).unwrap();
        written.put(ROOT, SCHEMA, version).unwrap();
        written
    }

    fn merge(one: &mut AutoCommit, two: &mut AutoCommit) -> AutoCommit {
        let mut merged = one.fork();
        merged.merge(two).unwrap();
        merged
    }

    #[test]
    fn a_new_area_begins_with_the_first_version() {
        for area in [family(), background()] {
            assert_eq!(find_highest(&area), Some(0));
            assert!(SchemaVersionRules::is_known(&area));
            assert!(SchemaVersionRules::may_follow(&area, &area));
        }
    }

    #[test]
    fn what_this_app_does_not_know_is_not_read() {
        for (version, is_known, is_newer) in [
            (ScalarValue::from(-1), false, false),
            (0.into(), true, false),
            (1.into(), true, false),
            (SCHEMA_VERSION.into(), true, false),
            ((SCHEMA_VERSION + 1).into(), false, true),
            (0.5.into(), false, false),
            ("1".into(), false, false),
        ] {
            let area = write(&mut family(), version.clone());
            assert_eq!(SchemaVersionRules::is_known(&area), is_known, "{version}");
            assert_eq!(SchemaVersionRules::is_newer(&area), is_newer, "{version}");
        }
        let mut without = family();
        without.delete(ROOT, SCHEMA).unwrap();
        assert!(!SchemaVersionRules::is_known(&without));
        assert!(!SchemaVersionRules::is_newer(&without));
        assert!(!SchemaVersionRules::may_follow(&family(), &without));
    }

    #[test]
    fn a_hidden_newer_version_counts() {
        let mut start = family();
        for (one, two) in [(1, SCHEMA_VERSION + 1), (SCHEMA_VERSION + 1, 1)] {
            let merged = merge(&mut write(&mut start, one), &mut write(&mut start, two));
            assert!(SchemaVersionRules::is_newer(&merged));
            assert!(!SchemaVersionRules::is_known(&merged));
            assert!(!SchemaVersionRules::may_follow(&start, &merged));
        }
    }

    #[test]
    fn devices_can_raise_the_version_at_the_same_time() {
        for mut start in [family(), background()] {
            let (mut one, mut two) = (write(&mut start, 1), write(&mut start, 1));
            let merged = merge(&mut one, &mut two);
            assert_eq!(list_writes(&merged).len(), 2);
            assert!(SchemaVersionRules::is_known(&merged));
            for own in [&start, &one, &two, &merged] {
                assert!(SchemaVersionRules::may_follow(own, &merged));
            }
            let third = merge(&mut start, &mut merged.clone());
            assert!(SchemaVersionRules::may_follow(&start, &third));
        }
    }

    #[test]
    fn every_device_turns_down_a_lower_version() {
        let mut start = family();
        let mut raised = write(&mut start, 1);
        // After the higher version, beside it and without knowing of it.
        let lowered = write(&mut raised, 0);
        let beside = merge(&mut raised, &mut write(&mut start, 0));
        let again = write(&mut start, 0);
        for merged in [&lowered, &beside, &again] {
            for own in [&start, &raised] {
                assert!(!SchemaVersionRules::may_follow(own, merged));
            }
        }
        assert!(!SchemaVersionRules::is_known(&beside));
        assert!(!SchemaVersionRules::may_follow(&raised, &start));
    }

    #[test]
    fn every_device_can_create_a_background_area() {
        let (mut one, mut two) = (background(), background());
        let merged = merge(&mut one, &mut two);
        assert_eq!(list_writes(&merged).len(), 2);
        let raised = merge(&mut write(&mut one, 1), &mut two);
        assert_eq!(list_writes(&raised).len(), 2);
        for area in [&merged, &raised] {
            assert!(SchemaVersionRules::is_known(area));
            assert!(SchemaVersionRules::may_follow(&two, area));
        }
        assert!(!SchemaVersionRules::may_follow(&raised, &merged));
    }
}
