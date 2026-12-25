//! What an approved device gets, sealed so that nobody else can open it.

use mentalibra_core::{
    area_codec::AreaCodec,
    household::{AreaDocument, Device},
    household_document_mapper::HouseholdDocumentMapper,
};
use mentalibra_store::{
    encryptor::Encryptor,
    key_matcher::KeyMatcher,
    key_wrapper::KeyWrapper,
    keys::{AreaKey, DeviceSecrets, EncryptedArea, JoinApproval, KeyedArea, SealedJoinApproval},
};

use crate::{
    household_invitation_rules::HouseholdInvitationPurpose, pending_join_approval::ApprovedDevice,
    session::OpenHousehold,
};

/// The approval was meant for another device, or it was altered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unreadable;

/// Seals the areas a new device may read, together with their keys, and opens
/// them there.
#[derive(Debug)]
pub struct JoinApprovalEnvelope;

impl JoinApprovalEnvelope {
    /// Another device of the same member gets every open area, somebody new
    /// only the family area.
    pub fn seal(
        open: OpenHousehold,
        device: &Device,
        purpose: &HouseholdInvitationPurpose,
    ) -> JoinApproval {
        let family = open.keyring.family_key.area_id;
        let mut shared = open.documents;
        if matches!(purpose, HouseholdInvitationPurpose::NewPerson { .. }) {
            shared.retain(|area| area.area_id == family);
        }
        let (keys, areas) = KeyMatcher::match_keys_to_areas(shared, &open.area_keys)
            .into_iter()
            .map(|mut area| {
                let bytes = AreaCodec::encode_area(&mut area.document);
                (
                    KeyWrapper::wrap_for_device(&area.key, &device.public_keys.sealing),
                    Encryptor::encrypt_area(&area.key, &bytes),
                )
            })
            .unzip();
        JoinApproval::Approved(SealedJoinApproval {
            member_id: device.member_id,
            device_id: device.device_id,
            keys,
            areas,
        })
    }

    /// A device recovered with the sheet gets exactly the family area that
    /// was saved with its entry, and nothing else.
    pub fn seal_family(family: &KeyedArea, device: &Device) -> JoinApproval {
        let mut document = family.document.clone();
        let bytes = AreaCodec::encode_area(&mut document);
        JoinApproval::Approved(SealedJoinApproval {
            member_id: device.member_id,
            device_id: device.device_id,
            keys: vec![KeyWrapper::wrap_for_device(
                &family.key,
                &device.public_keys.sealing,
            )],
            areas: vec![Encryptor::encrypt_area(&family.key, &bytes)],
        })
    }

    /// Opens what [`JoinApprovalEnvelope::seal`] sealed for this device.
    pub fn open(
        sealed: &SealedJoinApproval,
        device_secrets: DeviceSecrets,
    ) -> Result<ApprovedDevice, Unreadable> {
        let mut keys = sealed
            .keys
            .iter()
            .map(|wrapped| KeyWrapper::unwrap_with_device(wrapped, &device_secrets.sealing))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| Unreadable)?;
        let documents = sealed
            .areas
            .iter()
            .map(|area| open_area(area, &keys))
            .collect::<Option<Vec<_>>>()
            .ok_or(Unreadable)?;
        let family = HouseholdDocumentMapper::find_family_area(&documents).ok_or(Unreadable)?;
        let position = keys
            .iter()
            .position(|key| key.area_id == family)
            .ok_or(Unreadable)?;
        let family_key = keys.swap_remove(position);
        // At most the private area is left. Anything more was not sealed by
        // `seal` and is refused rather than passed over.
        if keys.len() > 1 {
            return Err(Unreadable);
        }
        Ok(ApprovedDevice {
            member_id: sealed.member_id,
            device_id: sealed.device_id,
            device_secrets,
            family_key,
            personal_key: keys.pop(),
            documents,
        })
    }
}

/// The document, if its key fits and it is the area it claims to be.
fn open_area(area: &EncryptedArea, keys: &[AreaKey]) -> Option<AreaDocument> {
    let key = keys.iter().find(|key| key.area_id == area.area_id)?;
    let bytes = Encryptor::decrypt_area(key, area).ok()?;
    let document = AreaCodec::decode_area(&bytes).ok()?;
    (document.area_id == area.area_id).then_some(document)
}
