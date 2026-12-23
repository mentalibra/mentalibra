//! Decides whether an area may replace the own version after a merge.

use crate::{
    area_schema::{SCHEMA, SCHEMA_VERSION},
    household::AreaDocument,
    household_document_mapper::{fixed_writes_in, highest_number_in, household_in},
};

/// Why a merged area must not be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceivedAreaProblem {
    /// A newer app wrote in a layout this one does not know.
    NewerApp,
    /// A value that never changes was changed, or the household is unreadable.
    Invalid,
}

/// Checks what other devices contributed to an area.
#[derive(Debug)]
pub struct ReceivedAreaRules;

impl ReceivedAreaRules {
    /// Compares the merged area with the own version it came from.
    ///
    /// What the app writes only once must still be the same single write. A
    /// second value counts even if it lost: Automerge keeps it, and together
    /// with the next change it could win.
    pub fn check_merged_area(
        own: &AreaDocument,
        merged: &AreaDocument,
    ) -> Result<(), ReceivedAreaProblem> {
        if highest_number_in(&merged.document, SCHEMA) > Some(SCHEMA_VERSION) {
            return Err(ReceivedAreaProblem::NewerApp);
        }
        let is_same = fixed_writes_in(&own.document) == fixed_writes_in(&merged.document);
        let is_readable =
            household_in(&own.document).is_some() == household_in(&merged.document).is_some();
        if is_same && is_readable {
            Ok(())
        } else {
            Err(ReceivedAreaProblem::Invalid)
        }
    }
}

#[cfg(test)]
mod tests {
    use automerge::{AutoCommit, ObjId, ObjType, ROOT, ReadDoc, transaction::Transactable};

    use super::*;
    use crate::{
        area_codec::AreaCodec,
        area_merge::AreaMerge,
        area_schema::{
            AREA_ID, HOUSEHOLD, ID, KIND, KIND_FAMILY, KIND_PRIVATE, MEMBER_ID, MEMBERS, NAME,
        },
        household::StoreProblem,
        household_document_mapper::{HouseholdDocumentMapper, test_data::*},
    };

    fn family() -> AreaDocument {
        founding_documents().remove(0)
    }

    fn private() -> AreaDocument {
        founding_documents().remove(1)
    }

    fn copy(area: &mut AreaDocument) -> AreaDocument {
        AreaDocument {
            area_id: area.area_id,
            document: area.document.fork(),
        }
    }

    /// What becomes of the area after another device changed it like this.
    fn check(
        mut own: AreaDocument,
        change: impl FnOnce(&mut AutoCommit),
    ) -> Result<(), ReceivedAreaProblem> {
        let mut other = copy(&mut own);
        change(&mut other.document);
        let merged = AreaMerge::run(own.clone(), other).unwrap();
        ReceivedAreaRules::check_merged_area(&own, &merged)
    }

    fn household_entry(document: &AutoCommit) -> ObjId {
        document.get(ROOT, HOUSEHOLD).unwrap().unwrap().1
    }

    const INVALID: Result<(), ReceivedAreaProblem> = Err(ReceivedAreaProblem::Invalid);

    #[test]
    fn ordinary_changes_are_accepted() {
        assert_eq!(check(family(), |_| ()), Ok(()));
        assert_eq!(check(private(), |_| ()), Ok(()));
        assert_eq!(
            check(family(), |document| document.put(ROOT, "note", 1).unwrap()),
            Ok(())
        );
        assert_eq!(
            check(private(), |document| document.put(ROOT, "note", 1).unwrap()),
            Ok(())
        );
        let mut own = family();
        let other = HouseholdDocumentMapper::write_device(copy(&mut own), &device(9));
        let merged = AreaMerge::run(own.clone(), other).unwrap();
        assert_eq!(ReceivedAreaRules::check_merged_area(&own, &merged), Ok(()));
    }

    #[test]
    fn fixed_values_must_not_be_changed_deleted_or_retyped() {
        for (area, keys) in [
            (family as fn() -> _, [SCHEMA, AREA_ID, KIND, HOUSEHOLD]),
            (private, [SCHEMA, AREA_ID, KIND, MEMBER_ID]),
        ] {
            for key in keys {
                let put = |value: &'static str| {
                    check(area(), |document| document.put(ROOT, key, value).unwrap())
                };
                assert_eq!(put("something else"), INVALID, "{key} changed");
                let deleted = check(area(), |document| document.delete(ROOT, key).unwrap());
                assert_eq!(deleted, INVALID, "{key} deleted");
                let retyped = check(area(), |document| {
                    document.put_object(ROOT, key, ObjType::Map).unwrap();
                });
                assert_eq!(retyped, INVALID, "{key} retyped");
            }
        }
        let other_id = "ab".repeat(16);
        let changed = check(family(), |document| {
            let household = household_entry(document);
            document.put(&household, ID, other_id).unwrap();
        });
        assert_eq!(changed, INVALID);
        let deleted = check(family(), |document| {
            let household = household_entry(document);
            document.delete(&household, ID).unwrap();
        });
        assert_eq!(deleted, INVALID);
    }

    #[test]
    fn the_same_value_written_again_is_not_the_same_write() {
        let rewritten = check(family(), |document| {
            document.delete(ROOT, KIND).unwrap();
            document.put(ROOT, KIND, KIND_FAMILY).unwrap();
        });
        assert_eq!(rewritten, INVALID);
        let rewritten = check(private(), |document| {
            document.delete(ROOT, KIND).unwrap();
            document.put(ROOT, KIND, KIND_PRIVATE).unwrap();
        });
        assert_eq!(rewritten, INVALID);
    }

    #[test]
    fn a_private_area_must_not_become_a_household() {
        let added = check(private(), |document| {
            document.put_object(ROOT, HOUSEHOLD, ObjType::Map).unwrap();
        });
        assert_eq!(added, INVALID);
        let added = check(family(), |document| {
            document.put(ROOT, MEMBER_ID, "anybody").unwrap();
        });
        assert_eq!(added, INVALID);
    }

    #[test]
    fn a_newer_app_is_not_an_invalid_change() {
        let newer = Err(ReceivedAreaProblem::NewerApp);
        for area in [family, private] {
            let raised = check(area(), |document| {
                document.put(ROOT, SCHEMA, SCHEMA_VERSION + 1).unwrap();
            });
            assert_eq!(raised, newer);
        }
        let lowered = check(family(), |document| {
            document.put(ROOT, SCHEMA, SCHEMA_VERSION - 1).unwrap();
        });
        assert_eq!(lowered, INVALID);
    }

    /// Two values for the same key, of which Automerge shows only one.
    fn with_two(mut own: AreaDocument, key: &str, one: i64, two: i64) -> AreaDocument {
        let mut other = copy(&mut own);
        own.document.put(ROOT, key, one).unwrap();
        other.document.put(ROOT, key, two).unwrap();
        AreaMerge::run(own, other).unwrap()
    }

    #[test]
    fn a_hidden_value_counts_as_well() {
        let own = family();
        for (one, two) in [(0, 1), (1, 0)] {
            let merged = with_two(own.clone(), SCHEMA, one, two);
            assert_eq!(
                ReceivedAreaRules::check_merged_area(&own, &merged),
                Err(ReceivedAreaProblem::NewerApp),
                "wherever the higher number hides"
            );
        }
    }

    #[test]
    fn a_hidden_second_household_is_rejected_at_the_first_device() {
        // An early write that loses against the real one, so that every
        // reader still sees the right household.
        let mut own = family();
        let mut early = AutoCommit::new();
        early.put_object(ROOT, HOUSEHOLD, ObjType::Map).unwrap();
        let before = HouseholdDocumentMapper::read_household(std::slice::from_ref(&own));
        let mut merged = copy(&mut own);
        merged.document.merge(&mut early).unwrap();
        assert_eq!(
            HouseholdDocumentMapper::read_household(std::slice::from_ref(&merged)),
            before,
            "it is hidden"
        );
        assert_eq!(ReceivedAreaRules::check_merged_area(&own, &merged), INVALID);
        assert_eq!(
            AreaCodec::decode_area(&AreaCodec::encode_area(&mut merged)).err(),
            Some(StoreProblem::UnknownFormat),
            "nor is it loaded or taken over when joining"
        );
    }

    #[test]
    fn an_unreadable_household_is_rejected() {
        let renamed = |name: automerge::ScalarValue| {
            check(family(), |document| {
                let household = household_entry(document);
                document.put(&household, NAME, name).unwrap();
            })
        };
        assert_eq!(renamed("Another name".into()), Ok(()));
        assert_eq!(renamed(5.into()), INVALID);
        // Members are read one by one.
        let without_members = check(family(), |document| {
            document.delete(ROOT, MEMBERS).unwrap();
        });
        assert_eq!(without_members, Ok(()));
    }
}
