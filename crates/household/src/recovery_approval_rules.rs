//! Checks, on the recovered device, what the calling device sent.

use mentalibra_core::{
    household::{DevicePublicKeys, RecoveryCode, RecoveryWrap},
    household_document_mapper::HouseholdDocumentMapper,
    log_identifiers::LogIdentifiers,
};
use mentalibra_store::key_wrapper::KeyWrapper;

use crate::{
    household_devices::HouseholdDevices, key_rotation_rules::KeyRotationRules,
    pending_join_approval::ApprovedDevice,
};

/// Decides whether a recovered device accepts an approval.
#[derive(Debug)]
pub struct RecoveryApprovalRules;

impl RecoveryApprovalRules {
    /// Only the family area with its key, this device active in it as
    /// expected, and a wrapping for the sheet that gives exactly this key
    /// with the typed code. That shows the answer is consistent, not that
    /// the caller still belongs to the household.
    pub fn check_approval(
        approved: &ApprovedDevice,
        public_keys: &DevicePublicKeys,
        code: &RecoveryCode,
    ) -> bool {
        let device_id = LogIdentifiers::device_id(&public_keys.endpoint);
        let member_id = LogIdentifiers::member_id(&public_keys.endpoint);
        let [family] = approved.documents.as_slice() else {
            return false;
        };
        let household = HouseholdDocumentMapper::read_household(std::slice::from_ref(family));
        let is_this_device = household.devices.iter().any(|device| {
            device.device_id == device_id
                && device.member_id == member_id
                && device.public_keys == *public_keys
                && device.removal.is_none()
        });
        let updates = HouseholdDocumentMapper::read_family_key_updates(family);
        let household = HouseholdDevices::replace(household, &approved.known_devices.access);
        let selected = KeyRotationRules::select(&updates, &household, approved.family_key.version);
        let opens_the_family_key = household.recovery.clone().is_some_and(|sheet| {
            let wrap = match selected.and_then(|update| update.recovery.clone()) {
                Some((sheet_id, wrapped)) if sheet_id == sheet.sheet_id => RecoveryWrap {
                    rotated_key: Some(wrapped),
                    ..sheet
                },
                _ => sheet,
            };
            KeyWrapper::unwrap_with_recovery_code(code, &wrap).is_ok_and(|key| {
                key.area_id == approved.family_key.area_id
                    && key.version == approved.family_key.version
                    && key.secret.expose() == approved.family_key.secret.expose()
            })
        });
        approved.personal_key.is_none()
            && approved.device_id == device_id
            && approved.member_id == member_id
            && is_this_device
            && opens_the_family_key
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::household::{
        DeviceId, FamilyKeyUpdate, Household, MemberId, RecoveryRequest, Timestamp,
    };
    use mentalibra_store::{
        keys::{AreaKey, DeviceSecrets, JoinApproval},
        message_signer::MessageSigner,
        secret_provider::SecretProvider,
    };

    use super::*;
    use crate::{
        family_key_update_factory::FamilyKeyUpdateFactory,
        join_approval_envelope::JoinApprovalEnvelope,
        recovered_device::{Admission, RecoveredDevice, test_data::locked_household_with_code},
        setup_interactors::test_data::{sheet_offer, unheard_queue},
        sync_notices::SyncNotices,
    };

    fn create_update(author: DeviceId, key: &AreaKey, household: &Household) -> FamilyKeyUpdate {
        let usable = KeyWrapper::check_public_keys(household);
        let recipients = KeyRotationRules::choose_recipients(household, &usable);
        FamilyKeyUpdateFactory::create(author, key, &recipients)
    }

    /// What a device of the household sends to a recovered device.
    fn approval() -> (
        ApprovedDevice,
        DevicePublicKeys,
        RecoveryCode,
        DeviceSecrets,
    ) {
        let (device, session, sheet, code) = locked_household_with_code();
        let secrets = SecretProvider::draw_device_secrets();
        let request = RecoveryRequest {
            person_name: "Alex".into(),
            device_name: "Old phone".into(),
            public_keys: secrets.public_keys(),
            requested_at: Timestamp { unix_millis: 7 },
            consent: MessageSigner::sign_consent(&sheet_offer(&session), &secrets),
            signature: [0; 64],
        };
        let admitter = RecoveredDevice::new(
            device.folder.path(),
            device.keystore.clone(),
            session.clone(),
            unheard_queue(),
            SyncNotices::default(),
        );
        let Admission::Admitted(area, admitted) = admitter.admit(&request, &sheet.proof_public_key)
        else {
            panic!("refused");
        };
        let JoinApproval::Approved(sealed) =
            JoinApprovalEnvelope::seal_family(&area, &admitted, &session.read_known_devices())
        else {
            panic!("rejected");
        };
        let approved = JoinApprovalEnvelope::open(&sealed, secrets.clone()).unwrap();
        (approved, request.public_keys, code, secrets)
    }

    #[test]
    fn a_consistent_approval_is_accepted() {
        let (approved, keys, code, _) = approval();
        assert!(RecoveryApprovalRules::check_approval(
            &approved, &keys, &code
        ));
    }

    #[test]
    fn another_code_or_family_key_is_refused() {
        let (mut approved, keys, code, _) = approval();
        let (_, _, other_code, _) = approval();
        assert!(!RecoveryApprovalRules::check_approval(
            &approved,
            &keys,
            &other_code
        ));
        let area_id = approved.family_key.area_id;
        approved.family_key =
            SecretProvider::draw_rotated_key(area_id, approved.family_key.version);
        assert!(!RecoveryApprovalRules::check_approval(
            &approved, &keys, &code
        ));
    }

    #[test]
    fn more_than_the_family_area_is_refused() {
        let (approved, keys, code, _) = approval();
        let mut with_key = approved.clone();
        with_key.personal_key = Some(SecretProvider::draw_personal_key());
        assert!(!RecoveryApprovalRules::check_approval(
            &with_key, &keys, &code
        ));
        let mut with_area = approved.clone();
        with_area.documents.push(approved.documents[0].clone());
        assert!(!RecoveryApprovalRules::check_approval(
            &with_area, &keys, &code
        ));
    }

    #[test]
    fn another_device_entry_is_refused() {
        let (approved, keys, code, _) = approval();
        let other = SecretProvider::draw_device_secrets().public_keys();
        assert!(!RecoveryApprovalRules::check_approval(
            &approved, &other, &code
        ));
        let mut wrong_ids = approved.clone();
        wrong_ids.device_id = DeviceId::from_bytes([1; 16]);
        assert!(!RecoveryApprovalRules::check_approval(
            &wrong_ids, &keys, &code
        ));
        let mut wrong_member = approved;
        wrong_member.member_id = MemberId::from_bytes([1; 16]);
        assert!(!RecoveryApprovalRules::check_approval(
            &wrong_member,
            &keys,
            &code
        ));
    }

    /// The entry of the recovered device in the family area, changed.
    fn with_entry(
        approved: &ApprovedDevice,
        change: impl FnOnce(&mut mentalibra_core::household::Device),
    ) -> ApprovedDevice {
        let mut changed = approved.clone();
        let family = changed.documents.remove(0);
        let household = HouseholdDocumentMapper::read_household(std::slice::from_ref(&family));
        let mut entry = household
            .devices
            .into_iter()
            .find(|device| device.device_id == approved.device_id)
            .unwrap();
        change(&mut entry);
        changed.documents = vec![HouseholdDocumentMapper::write_device(family, &entry)];
        changed
    }

    #[test]
    fn an_entry_that_differs_from_the_device_is_refused() {
        let (approved, keys, code, _) = approval();
        let other_member = with_entry(&approved, |entry| {
            entry.member_id = MemberId::from_bytes([1; 16]);
        });
        let other_keys = with_entry(&approved, |entry| entry.public_keys.sealing = [9; 32]);
        let removed = with_entry(&approved, |entry| {
            entry.removal = Some(mentalibra_core::household::DeviceRemoval {
                removed_at: Timestamp { unix_millis: 8 },
                removed_by: entry.member_id,
            });
        });
        for changed in [other_member, other_keys, removed] {
            assert!(!RecoveryApprovalRules::check_approval(
                &changed, &keys, &code
            ));
        }
    }

    #[test]
    fn a_sheet_confirmed_after_the_rotation_opens_with_its_own_wrapping() {
        let (mut approved, keys, _, _) = approval();
        let family = approved.documents.remove(0);
        let household = HouseholdDocumentMapper::read_household(std::slice::from_ref(&family));
        let author = household
            .devices
            .iter()
            .find(|device| device.joined_with_sheet.is_none())
            .unwrap()
            .device_id;
        let area_id = approved.family_key.area_id;
        let new_key = SecretProvider::draw_rotated_key(area_id, approved.family_key.version + 1);
        let update = create_update(author, &new_key, &household);
        assert!(
            update.recovery.is_some(),
            "the update wraps for the old sheet"
        );
        let family = HouseholdDocumentMapper::write_family_key_update(family, &update);
        // Afterwards another sheet is confirmed for the new key.
        let digits = SecretProvider::draw_recovery_digits();
        let new_code = crate::recovery_code_factory::RecoveryCodeFactory::create(digits.as_slice());
        let new_sheet = mentalibra_store::key_wrapper::KeyWrapper::wrap_with_recovery_code(
            &new_code,
            &new_key,
            Timestamp { unix_millis: 9 },
        );
        approved.documents = vec![HouseholdDocumentMapper::write_recovery_wrap(
            family, &new_sheet,
        )];
        approved.family_key = new_key;
        assert!(RecoveryApprovalRules::check_approval(
            &approved, &keys, &new_code
        ));
    }

    #[test]
    fn after_a_rotation_the_sheet_opens_the_new_key_from_the_update() {
        let (mut approved, keys, code, _) = approval();
        let family = approved.documents.remove(0);
        let household = HouseholdDocumentMapper::read_household(std::slice::from_ref(&family));
        let author = household
            .devices
            .iter()
            .find(|device| device.joined_with_sheet.is_none())
            .unwrap()
            .device_id;
        let area_id = approved.family_key.area_id;
        let new_key = SecretProvider::draw_rotated_key(area_id, approved.family_key.version + 1);
        let update = create_update(author, &new_key, &household);
        approved.documents = vec![HouseholdDocumentMapper::write_family_key_update(
            family, &update,
        )];
        assert!(!RecoveryApprovalRules::check_approval(
            &approved, &keys, &code
        ));
        approved.family_key = new_key;
        assert!(RecoveryApprovalRules::check_approval(
            &approved, &keys, &code
        ));
    }
}
