//! Translates between wake endpoints and the family area.

use automerge::{ROOT, ReadDoc};

use crate::{
    area_schema::WAKE_ENDPOINT,
    document_fields::{put, values},
    household::{AreaDocument, DeviceId},
    wake_endpoint::SignedWakeEndpoint,
};

/// Reads and writes the endpoints of the phones.
#[derive(Debug)]
pub struct WakeEndpointDocumentMapper;

impl WakeEndpointDocumentMapper {
    /// Every endpoint, and whatever was written there at the same time.
    /// Nothing is checked yet: anybody in the household can write here.
    pub fn list(area: &AreaDocument) -> Vec<SignedWakeEndpoint> {
        let document = &area.document;
        let keys = document.keys(ROOT);
        keys.filter(|key| key.starts_with(WAKE_ENDPOINT))
            .flat_map(|key| values(document, &ROOT, &key).collect::<Vec<_>>())
            .filter_map(|(value, _)| {
                let value = value.into_scalar().ok()?.into_bytes().ok()?;
                let (signature, bytes) = value.split_first_chunk()?;
                Some(SignedWakeEndpoint {
                    bytes: bytes.to_vec(),
                    signature: *signature,
                })
            })
            .collect()
    }

    /// In place of the one this device wrote before.
    pub fn write(
        mut area: AreaDocument,
        device_id: DeviceId,
        signed: &SignedWakeEndpoint,
    ) -> AreaDocument {
        let value = [signed.signature.as_slice(), &signed.bytes].concat();
        let key = format!("{WAKE_ENDPOINT}{device_id}");
        put(&mut area.document, &ROOT, &key, value);
        area
    }
}

#[cfg(test)]
mod tests {
    use automerge::transaction::Transactable;

    use super::*;
    use crate::{area_merge::AreaMerge, household_document_mapper::test_data::founding_documents};

    fn signed(content: u8) -> SignedWakeEndpoint {
        SignedWakeEndpoint {
            bytes: vec![content; 3],
            signature: [content; 64],
        }
    }

    #[test]
    fn every_version_is_read_and_a_new_one_replaces_the_own() {
        let phone = DeviceId::from_bytes([1; 16]);
        let area = founding_documents().remove(0);
        assert_eq!(WakeEndpointDocumentMapper::list(&area), []);
        let area = WakeEndpointDocumentMapper::write(area, phone, &signed(1));
        let mut area = WakeEndpointDocumentMapper::write(area, phone, &signed(2));
        assert_eq!(WakeEndpointDocumentMapper::list(&area), [signed(2)]);

        // Somebody else writes over it at the same time.
        let other = AreaDocument {
            area_id: area.area_id,
            document: area.document.fork(),
        };
        let other = WakeEndpointDocumentMapper::write(other, phone, &signed(3));
        let area = WakeEndpointDocumentMapper::write(area, phone, &signed(4));
        let mut merged = AreaMerge::run(area, other).unwrap().document;
        let found = WakeEndpointDocumentMapper::list(&merged);
        assert_eq!(found.len(), 2);
        assert!(found.contains(&signed(3)) && found.contains(&signed(4)));

        let key = format!("{WAKE_ENDPOINT}{phone}");
        merged.document.put(ROOT, &key, vec![0_u8; 63]).unwrap();
        assert_eq!(WakeEndpointDocumentMapper::list(&merged), [], "too short");
    }
}
