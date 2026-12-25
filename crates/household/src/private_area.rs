//! The private area of a device that joins.

use mentalibra_core::{
    household::{Area, AreaDocument, AreaId, Member, Timestamp},
    household_document_mapper::HouseholdDocumentMapper,
    log_identifiers::LogIdentifiers,
};
use mentalibra_store::{keys::DeviceKeys, secret_provider::SecretProvider};

use crate::pending_join_approval::{ApprovedDevice, ChosenNames};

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
            known_devices: _,
        } = approved;
        let personal_key = personal_key.unwrap_or_else(|| {
            let key = SecretProvider::draw_personal_key();
            let private = Area {
                area_id: key.area_id,
                member_id,
            };
            documents = record_area(std::mem::take(&mut documents), family_key.area_id, &private);
            documents.push(HouseholdDocumentMapper::write_private_document(
                &private, now,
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

impl PrivateArea {
    /// A recovered device puts its chosen names in place of the neutral
    /// ones it asked under. The change syncs like any other.
    pub fn give_chosen_names(
        documents: Vec<AreaDocument>,
        keys: &DeviceKeys,
        names: &ChosenNames,
    ) -> Vec<AreaDocument> {
        let member = Member {
            member_id: LogIdentifiers::member_id(&keys.device_secrets.public_keys().endpoint),
            name: names.person_name.clone(),
        };
        documents
            .into_iter()
            .map(|document| {
                if document.area_id != keys.family_key.area_id {
                    return document;
                }
                let document = HouseholdDocumentMapper::write_member(document, &member);
                let (device_id, name) = (keys.device_id, &names.device_name);
                HouseholdDocumentMapper::write_device_name(document, device_id, name)
            })
            .collect()
    }
}

fn record_area(documents: Vec<AreaDocument>, family: AreaId, area: &Area) -> Vec<AreaDocument> {
    documents
        .into_iter()
        .map(|document| {
            if document.area_id == family {
                HouseholdDocumentMapper::write_area(document, area)
            } else {
                document
            }
        })
        .collect()
}
