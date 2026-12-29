//! Which versions of the layout may stand in an area, and how it gets a
//! higher one: with the first entry that older apps would misread.

use automerge::{AutoCommit, ObjId, ROOT, ScalarValue};

use crate::{
    area_schema::{AREA_ID, SCHEMA, SCHEMA_VERSION},
    document_fields::values,
};

/// Checks the version in an area, whoever wrote it.
///
/// A new area begins with 0. Every device may raise it, also at the same time.
/// Nobody may write 0 again: whoever has heard of the higher version would
/// turn that down and the others would not, and they could never sync again.
/// So a 0 counts only together with the identifier of the area, which came
/// with the same change. Everybody can see that in the area alone, also
/// somebody who joins or restores a backup.
#[derive(Debug)]
pub struct SchemaVersionRules;

impl SchemaVersionRules {
    /// Whether this app can read the area.
    pub fn is_known(document: &AutoCommit) -> bool {
        let writes = list_writes(document);
        !writes.is_empty()
            && writes.iter().all(|(version, write)| match version {
                Some(0) => is_from_the_beginning(document, write),
                Some(version) => (1..=SCHEMA_VERSION).contains(version),
                None => false,
            })
    }

    /// Whether a newer app wrote it, even if another version hides that.
    pub fn is_newer(document: &AutoCommit) -> bool {
        find_highest(document) > Some(SCHEMA_VERSION)
    }

    /// Whether the version may be the one of `own` after a merge.
    pub fn may_follow(own: &AutoCommit, merged: &AutoCommit) -> bool {
        Self::is_known(merged) && find_highest(merged) >= find_highest(own)
    }
}

/// Every device of a person creates the background area, so there can be
/// several beginnings. Elsewhere nobody can write the identifier again.
fn is_from_the_beginning(document: &AutoCommit, write: &ObjId) -> bool {
    let change = document.hash_for_opid(write);
    values(document, &ROOT, AREA_ID).any(|(_, id)| document.hash_for_opid(&id) == change)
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

    /// What another device makes of it.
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
        // Also for somebody who has nothing to compare it with.
        for area in [&lowered, &beside, &again] {
            assert!(!SchemaVersionRules::is_known(area));
        }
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
        // Once it is there, nobody can begin again.
        let again = merge(&mut write(&mut one, 0), &mut two);
        assert!(!SchemaVersionRules::is_known(&again));
    }
}
