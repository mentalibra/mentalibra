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
        area_schema::{AREA_ID, HOUSEHOLD, KIND, KIND_PRIVATE, SCHEMA, SCHEMA_VERSION},
        household_document_mapper::{HouseholdDocumentMapper, test_data},
    };

    fn family() -> AreaDocument {
        HouseholdDocumentMapper::create_household_documents(
            &test_data::draft(),
            &test_data::ids(),
            test_data::NOW,
        )
        .remove(0)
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
    fn private_area_is_read_back() {
        let mut private = HouseholdDocumentMapper::create_household_documents(
            &test_data::draft(),
            &test_data::ids(),
            test_data::NOW,
        )
        .remove(1);
        let decoded = AreaCodec::decode_area(&AreaCodec::encode_area(&mut private)).unwrap();
        assert_eq!(decoded.area_id, test_data::ids().private_area_id);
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
