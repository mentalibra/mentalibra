//! The private area of a device that joins.

use mentalibra_core::{
    household::{Area, AreaDocument, AreaId, Device, Member, Timestamp},
    household_document_mapper::HouseholdDocumentMapper,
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
        let household = HouseholdDocumentMapper::read_household(&documents);
        let Some(device) = household
            .devices
            .iter()
            .find(|device| device.device_id == keys.device_id)
        else {
            return documents;
        };
        let device = Device {
            name: names.device_name.clone(),
            ..device.clone()
        };
        let member = household
            .members
            .iter()
            .find(|member| member.member_id == device.member_id)
            .map(|member| Member {
                name: names.person_name.clone(),
                ..member.clone()
            });
        documents
            .into_iter()
            .map(|document| {
                if document.area_id != keys.family_key.area_id {
                    return document;
                }
                let document = HouseholdDocumentMapper::write_device(document, &device);
                match &member {
                    Some(member) => HouseholdDocumentMapper::write_member(document, member),
                    None => document,
                }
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
