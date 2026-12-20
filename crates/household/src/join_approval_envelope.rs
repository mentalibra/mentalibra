//! What an approved device gets, sealed so that nobody else can open it.

use mentalibra_core::{area_codec::AreaCodec, household::Device};
use mentalibra_store::{
    encryptor::Encryptor,
    key_matcher::KeyMatcher,
    key_wrapper::KeyWrapper,
    keys::{JoinApproval, SealedJoinApproval},
};

use crate::{household_invitation_rules::HouseholdInvitationPurpose, session::OpenHousehold};

/// Seals the areas a new device may read, together with their keys.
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
}
