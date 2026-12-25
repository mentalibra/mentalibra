//! Turns area documents into bytes and back.

use automerge::AutoCommit;

use crate::{
    household::{AreaDocument, StoreProblem},
    household_document_mapper::area_id_in,
};

/// Encodes area documents for storage.
#[derive(Debug)]
pub struct AreaCodec;

impl AreaCodec {
    /// The document with its whole history as bytes.
    pub fn encode_area(area: &mut AreaDocument) -> Vec<u8> {
        area.document.save()
    }

    /// Reads what [`AreaCodec::encode_area`] wrote.
    pub fn decode_area(bytes: &[u8]) -> Result<AreaDocument, StoreProblem> {
        let document = AutoCommit::load(bytes).map_err(|_| StoreProblem::UnknownFormat)?;
        let area_id = area_id_in(&document).ok_or(StoreProblem::UnknownFormat)?;
        Ok(AreaDocument { area_id, document })
    }
}

#[cfg(test)]
mod tests {
    use automerge::{ROOT, transaction::Transactable};

    use super::*;
    use crate::{
        area_schema::{AREA_ID, HOUSEHOLD, KIND, KIND_PRIVATE, MEMBER_ID, SCHEMA, SCHEMA_VERSION},
        household_document_mapper::{HouseholdDocumentMapper, test_data},
    };

    fn family() -> AreaDocument {
        test_data::founding_documents().remove(0)
    }

    #[test]
    fn every_truncation_is_rejected() {
        let bytes = AreaCodec::encode_area(&mut family());
        for length in 0..bytes.len() {
            assert_eq!(
                AreaCodec::decode_area(&bytes[..length]).err(),
                Some(StoreProblem::UnknownFormat),
                "{length} of {} bytes",
                bytes.len()
            );
        }
    }

    #[test]
    fn foreign_bytes_are_rejected() {
        assert_eq!(
            AreaCodec::decode_area(b"not a document").err(),
            Some(StoreProblem::UnknownFormat)
        );
    }

    #[test]
    fn newer_schema_is_rejected() {
        let mut area = family();
        area.document.put(ROOT, SCHEMA, SCHEMA_VERSION + 1).unwrap();
        let bytes = AreaCodec::encode_area(&mut area);
        assert_eq!(
            AreaCodec::decode_area(&bytes).err(),
            Some(StoreProblem::UnknownFormat)
        );
    }

    #[test]
    fn document_without_valid_area_id_is_rejected() {
        let mut document = AutoCommit::new();
        document.put(ROOT, SCHEMA, SCHEMA_VERSION).unwrap();
        document.put(ROOT, KIND, KIND_PRIVATE).unwrap();
        for area_id in [None, Some("no id")] {
            if let Some(text) = area_id {
                document.put(ROOT, AREA_ID, text).unwrap();
            }
            assert_eq!(
                AreaCodec::decode_area(&document.save()).err(),
                Some(StoreProblem::UnknownFormat)
            );
        }
    }

    #[test]
    fn unknown_kind_is_rejected() {
        let mut area = family();
        area.document.put(ROOT, KIND, "other").unwrap();
        assert_eq!(
            AreaCodec::decode_area(&AreaCodec::encode_area(&mut area)).err(),
            Some(StoreProblem::UnknownFormat)
        );
    }

    #[test]
    fn family_document_without_household_is_rejected() {
        let mut area = family();
        area.document.delete(ROOT, HOUSEHOLD).unwrap();
        assert_eq!(
            AreaCodec::decode_area(&AreaCodec::encode_area(&mut area)).err(),
            Some(StoreProblem::UnknownFormat)
        );
    }

    #[test]
    fn private_area_without_its_member_is_rejected() {
        let private = || test_data::founding_documents().remove(1);
        let decode = |mut area| AreaCodec::decode_area(&AreaCodec::encode_area(&mut area)).err();
        let mut area = private();
        area.document.delete(ROOT, MEMBER_ID).unwrap();
        assert_eq!(decode(area), Some(StoreProblem::UnknownFormat));
        let mut area = private();
        area.document.put(ROOT, MEMBER_ID, "nobody").unwrap();
        assert_eq!(decode(area), Some(StoreProblem::UnknownFormat));
    }

    #[test]
    fn private_area_that_poses_as_a_household_is_rejected() {
        let mut area = family();
        let member = test_data::ids().member_id.to_string();
        area.document.put(ROOT, KIND, KIND_PRIVATE).unwrap();
        area.document.put(ROOT, MEMBER_ID, member).unwrap();
        assert_eq!(
            AreaCodec::decode_area(&AreaCodec::encode_area(&mut area)).err(),
            Some(StoreProblem::UnknownFormat)
        );
    }

    #[test]
    fn private_area_is_read_back() {
        let mut private = test_data::founding_documents().remove(1);
        let decoded = AreaCodec::decode_area(&AreaCodec::encode_area(&mut private)).unwrap();
        assert_eq!(decoded.area_id, test_data::ids().private_area_id);
    }

    #[test]
    fn vault_has_its_own_kind_and_is_ignored_when_reading_the_household() {
        use automerge::ReadDoc;

        let id = test_data::ids().private_area_id;
        let mut vault = HouseholdDocumentMapper::write_vault_document(id);
        assert_eq!(
            vault.document.get(ROOT, KIND).unwrap().unwrap().0.as_str(),
            Some("vault")
        );
        assert_eq!(vault.document.keys(ROOT).count(), 3);
        let decoded = AreaCodec::decode_area(&AreaCodec::encode_area(&mut vault)).unwrap();
        assert_eq!(decoded.area_id, id);

        let family = family();
        let expected = HouseholdDocumentMapper::read_household(std::slice::from_ref(&family));
        // Even a vault with a well-formed household object is not a family area.
        let mut other = family.clone();
        other.document.put(ROOT, KIND, "vault").unwrap();
        other
            .document
            .delete(ROOT, crate::area_schema::MEMBERS)
            .unwrap();
        other.area_id = id;
        assert_eq!(
            HouseholdDocumentMapper::find_family_area(&[
                decoded.clone(),
                other.clone(),
                family.clone()
            ]),
            Some(family.area_id)
        );
        assert_eq!(
            HouseholdDocumentMapper::read_household(&[decoded, other, family]),
            expected
        );
    }

    #[test]
    fn decoded_area_holds_the_same_household() {
        let mut area = family();
        let decoded = AreaCodec::decode_area(&AreaCodec::encode_area(&mut area)).unwrap();
        assert_eq!(decoded.area_id, test_data::ids().family_area_id);
        assert_eq!(
            HouseholdDocumentMapper::read_household(&[decoded]),
            HouseholdDocumentMapper::read_household(&[area])
        );
    }
}
