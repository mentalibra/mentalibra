//! Decides whether an area may replace the own version after a merge.

use crate::{
    household::AreaDocument, household_document_mapper::fixed_writes_in,
    schema_version_rules::SchemaVersionRules,
};

/// Why a merged area must not be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceivedAreaProblem {
    /// A newer app wrote in a layout this one does not know.
    NewerApp,
    /// A value that never changes was changed.
    Invalid,
}

/// Checks what other devices contributed to an area.
#[derive(Debug)]
pub struct ReceivedAreaRules;

impl ReceivedAreaRules {
    /// Compares the merged area with the own version it came from.
    ///
    /// What the app writes only once must still be the same single write, or
    /// in a background area the same value. A
    /// second value counts even if it lost: Automerge keeps it, and together
    /// with the next change it could win.
    pub fn check_merged_area(
        own: &AreaDocument,
        merged: &AreaDocument,
    ) -> Result<(), ReceivedAreaProblem> {
        if SchemaVersionRules::is_newer(&merged.document) {
            return Err(ReceivedAreaProblem::NewerApp);
        }
        // The own version is readable, and only these values decide that. So
        // whatever is accepted here can be opened again, also elsewhere.
        if SchemaVersionRules::may_follow(&own.document, &merged.document)
            && fixed_writes_in(&own.document) == fixed_writes_in(&merged.document)
        {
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
            AREA_ID, FOUNDED_AT, HOUSEHOLD, ID, KIND, KIND_BACKGROUND, KIND_FAMILY, KIND_PRIVATE,
            MEMBER_ID, MEMBERS, NAME, SCHEMA, SCHEMA_VERSION,
        },
        household::{AreaId, StoreProblem},
        household_document_mapper::{HouseholdDocumentMapper, test_data::*},
        log_identifiers::LogIdentifiers,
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
        let merged = AreaMerge::run(own.clone(), other).unwrap().document;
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
        let other = HouseholdDocumentMapper::write_device_name(
            copy(&mut own),
            crate::household::DeviceId::from_bytes([9; 16]),
            "Tablet",
        );
        let merged = AreaMerge::run(own.clone(), other).unwrap().document;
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
        for (key, other) in [
            (ID, automerge::ScalarValue::from(other_id)),
            (FOUNDED_AT, 5.into()),
        ] {
            let changed = check(family(), |document| {
                let household = household_entry(document);
                document.put(&household, key, other).unwrap();
            });
            assert_eq!(changed, INVALID, "{key} changed");
            let deleted = check(family(), |document| {
                let household = household_entry(document);
                document.delete(&household, key).unwrap();
            });
            assert_eq!(deleted, INVALID, "{key} deleted");
        }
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
            document.put(ROOT, SCHEMA, -1).unwrap();
        });
        assert_eq!(lowered, INVALID);
    }

    /// Two values for the same key, of which Automerge shows only one.
    fn with_two(mut own: AreaDocument, key: &str, one: i64, two: i64) -> AreaDocument {
        let mut other = copy(&mut own);
        own.document.put(ROOT, key, one).unwrap();
        other.document.put(ROOT, key, two).unwrap();
        AreaMerge::run(own, other).unwrap().document
    }

    #[test]
    fn a_hidden_value_counts_as_well() {
        let own = family();
        for (one, two) in [(0, 2), (2, 0)] {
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
    fn a_broken_name_does_not_make_the_household_unreadable() {
        let mut own = family();
        for name in [None, Some(automerge::ScalarValue::from(5))] {
            let mut other = copy(&mut own);
            let household = household_entry(&other.document);
            match name {
                Some(name) => other.document.put(&household, NAME, name).unwrap(),
                None => other.document.delete(&household, NAME).unwrap(),
            }
            let mut merged = AreaMerge::run(own.clone(), other).unwrap().document;
            assert_eq!(ReceivedAreaRules::check_merged_area(&own, &merged), Ok(()));
            let saved = AreaCodec::encode_area(&mut merged);
            let loaded = AreaCodec::decode_area(&saved).unwrap();
            let household = HouseholdDocumentMapper::read_household(&[loaded]);
            assert_eq!(household.name, "");
            assert_eq!(household.household_id, LogIdentifiers::household_id(ANCHOR));
        }
    }

    #[test]
    fn two_accepted_names_never_keep_devices_apart() {
        // One device deletes the name it knows, the other one replaces it with
        // something unreadable. Together there is no name left.
        let mut start = family();
        let (mut one, mut two) = (copy(&mut start), copy(&mut start));
        let household = household_entry(&start.document);
        one.document.delete(&household, NAME).unwrap();
        two.document.put(&household, NAME, 5).unwrap();
        for own in [&one, &two] {
            let merged = AreaMerge::run(one.clone(), two.clone()).unwrap().document;
            assert_eq!(ReceivedAreaRules::check_merged_area(own, &merged), Ok(()));
        }
    }

    #[test]
    fn members_may_be_missing() {
        // They are read one by one.
        let without_members = check(family(), |document| {
            document.delete(ROOT, MEMBERS).unwrap();
        });
        assert_eq!(without_members, Ok(()));
    }

    fn background(area: u8) -> AreaDocument {
        HouseholdDocumentMapper::write_background_document(AreaId::from_bytes([area; 16]))
    }

    #[test]
    fn a_background_area_created_on_two_devices_becomes_one() {
        let (mut phone, mut laptop) = (background(1), background(1));
        phone.document.put(ROOT, "from phone", 1).unwrap();
        laptop.document.put(ROOT, "from laptop", 2).unwrap();
        for (own, other) in [(&phone, &laptop), (&laptop, &phone)] {
            let mut merged = AreaMerge::run(own.clone(), other.clone()).unwrap().document;
            assert_eq!(ReceivedAreaRules::check_merged_area(own, &merged), Ok(()));
            let saved = AreaCodec::encode_area(&mut merged);
            let mut loaded = AreaCodec::decode_area(&saved).unwrap();
            assert_eq!(loaded.area_id, own.area_id);
            for key in ["from phone", "from laptop"] {
                assert!(loaded.document.get(ROOT, key).unwrap().is_some(), "{key}");
            }
            // A third device that starts with an empty one, and another round.
            let third = AreaMerge::run(background(1), loaded.clone()).unwrap();
            assert_eq!(
                ReceivedAreaRules::check_merged_area(&background(1), &third.document),
                Ok(())
            );
            let again = AreaMerge::run(copy(&mut loaded), third.document).unwrap();
            assert_eq!(
                ReceivedAreaRules::check_merged_area(&loaded, &again.document),
                Ok(())
            );
        }
    }

    #[test]
    fn a_background_area_keeps_its_identity_and_kind() {
        for (key, value) in [
            (AREA_ID, "ab".repeat(16)),
            (KIND, KIND_FAMILY.into()),
            (KIND, KIND_PRIVATE.into()),
            (KIND, "something else".into()),
            (SCHEMA, KIND_BACKGROUND.into()),
            (MEMBER_ID, "ab".repeat(16)),
            (HOUSEHOLD, "ab".repeat(16)),
        ] {
            let own = background(1);
            let mut hostile = background(1);
            hostile.document.put(ROOT, key, value.as_str()).unwrap();
            let changed = check(own.clone(), |document| {
                document.put(ROOT, key, value.as_str()).unwrap();
            });
            assert_eq!(changed, INVALID, "{key} changed to {value}");
            let mut merged = AreaMerge::run(own.clone(), hostile).unwrap().document;
            assert_eq!(
                ReceivedAreaRules::check_merged_area(&own, &merged),
                INVALID,
                "{key} created as {value}"
            );
            if [AREA_ID, KIND, SCHEMA].contains(&key) {
                assert!(AreaCodec::decode_area(&AreaCodec::encode_area(&mut merged)).is_err());
            }
        }
        let deleted = check(background(1), |document| {
            document.delete(ROOT, KIND).unwrap();
        });
        assert_eq!(deleted, INVALID);
        let with_household = check(background(1), |document| {
            document.put_object(ROOT, HOUSEHOLD, ObjType::Map).unwrap();
        });
        assert_eq!(with_household, INVALID);
        let newer = check(background(1), |document| {
            document.put(ROOT, SCHEMA, SCHEMA_VERSION + 1).unwrap();
        });
        assert_eq!(newer, Err(ReceivedAreaProblem::NewerApp));
    }

    #[test]
    fn no_other_area_turns_into_a_background_area() {
        for area in [family, private] {
            let turned = check(area(), |document| {
                document.put(ROOT, KIND, KIND_BACKGROUND).unwrap();
            });
            assert_eq!(turned, INVALID);
        }
    }

    #[test]
    fn nobody_finds_a_household_in_a_background_area() {
        let mut area = family();
        area.document.put(ROOT, KIND, KIND_BACKGROUND).unwrap();
        assert_eq!(HouseholdDocumentMapper::find_family_area(&[area]), None);
    }
}
