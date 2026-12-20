//! The private area of a device that joins.

use mentalibra_core::{
    household::{Area, AreaDocument, AreaId, Timestamp},
    household_document_mapper::HouseholdDocumentMapper,
};
use mentalibra_store::{keys::DeviceKeys, secret_provider::SecretProvider};

use crate::pending_join_approval::ApprovedDevice;

/// Makes sure that every member has a private area.
#[derive(Debug)]
pub struct PrivateArea;

impl PrivateArea {
    /// Somebody new gets an empty private area, recorded in the family area.
    /// Another device of the same member already has it.
    pub fn complete(approved: ApprovedDevice, now: Timestamp) -> (DeviceKeys, Vec<AreaDocument>) {
        let ApprovedDevice {
            member_id,
            device_id,
            device_secrets,
            family_key,
            personal_key,
            mut documents,
        } = approved;
        let personal_key = personal_key.unwrap_or_else(|| {
            let key = SecretProvider::draw_personal_key();
            let private = Area {
                area_id: key.area_id,
                member_id,
            };
            documents = record_area(std::mem::take(&mut documents), family_key.area_id, &private);
            documents.push(HouseholdDocumentMapper::create_private_document(
                key.area_id,
                member_id,
                now,
            ));
            key
        });
        let keys = DeviceKeys {
            device_id,
            device_secrets,
            family_key,
            personal_key,
        };
        (keys, documents)
    }
}

fn record_area(documents: Vec<AreaDocument>, family: AreaId, area: &Area) -> Vec<AreaDocument> {
    documents
        .into_iter()
        .map(|document| {
            if document.area_id == family {
                HouseholdDocumentMapper::add_area(document, area)
            } else {
                document
            }
        })
        .collect()
}
