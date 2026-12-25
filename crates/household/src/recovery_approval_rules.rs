//! Checks, on the recovered device, what the calling device sent.

use mentalibra_core::{
    household::{DevicePublicKeys, RecoveryCode},
    household_document_mapper::HouseholdDocumentMapper,
    log_identifiers::LogIdentifiers,
};
use mentalibra_store::{key_wrapper::KeyWrapper, message_signer::MessageSigner};

use crate::{household_devices::HouseholdDevices, pending_join_approval::ApprovedDevice};

/// Decides whether a recovered device accepts an approval.
#[derive(Debug)]
pub struct RecoveryApprovalRules;

impl RecoveryApprovalRules {
    /// Only the family area with its key, this device active in the device
    /// log as expected, and a wrapping for the valid sheet that gives exactly
    /// this key with the typed code. That shows the answer is consistent, not
    /// that the caller still belongs to the household.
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
        let access = &approved.known_devices.access;
        let is_this_device = HouseholdDevices::find_active(access, device_id)
            .is_some_and(|own| own.member_id == member_id && own.public_keys == *public_keys);
        let opens_the_family_key = access.valid_sheet.is_some_and(|valid| {
            HouseholdDocumentMapper::read_family_key_updates(family)
                .iter()
                .filter_map(|signed| MessageSigner::verify_key_update(signed).ok())
                .filter_map(|verified| verified.update.recovery)
                .filter(|(sheet_id, _)| *sheet_id == valid.sheet.sheet_id)
                .filter_map(|(_, wrapped)| {
                    KeyWrapper::unwrap_with_recovery_code(code, &valid.sheet, &wrapped).ok()
                })
                .any(|key| {
                    let own = &approved.family_key;
                    key.area_id == own.area_id
                        && key.version == own.version
                        && key.secret.expose() == own.secret.expose()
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
    use mentalibra_core::{
        device_log::{DeviceAccess, DeviceState},
        household::{DeviceId, FamilyKeyUpdate, MemberId, RecoveryRequest, SheetId, Timestamp},
    };
    use mentalibra_store::{
        keys::{DeviceSecrets, JoinApproval},
        secret_provider::SecretProvider,
    };

    use super::*;
    use crate::{
        family_key_update_factory::FamilyKeyUpdateFactory,
        join_approval_envelope::JoinApprovalEnvelope,
        key_rotation_rules::KeyRotationRules,
        recovered_device::{Admission, RecoveredDevice, test_data::locked_household_with_code},
        setup_interactors::test_data::{sheet_offer, unheard_queue},
        sync_notices::SyncNotices,
    };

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

    /// The entry of the recovered device in the device log, changed.
    fn with_entry(
        approved: &ApprovedDevice,
        change: impl FnOnce(&mut DeviceAccess),
    ) -> ApprovedDevice {
        let mut changed = approved.clone();
        let mut devices = changed.known_devices.access.devices.iter_mut();
        let entry = devices.find(|device| device.device_id == approved.device_id);
        change(entry.unwrap());
        changed
    }

    #[test]
    fn an_entry_that_differs_from_the_device_is_refused() {
        let (approved, keys, code, _) = approval();
        let other_member = with_entry(&approved, |entry| {
            entry.member_id = MemberId::from_bytes([1; 16]);
        });
        let other_keys = with_entry(&approved, |entry| entry.public_keys.sealing = [9; 32]);
        let removed = with_entry(&approved, |entry| entry.state = DeviceState::Removed);
        for changed in [other_member, other_keys, removed] {
            assert!(!RecoveryApprovalRules::check_approval(
                &changed, &keys, &code
            ));
        }
    }

    /// The approval with a later family key, which came with this update.
    fn with_update(
        approved: &ApprovedDevice,
        change: impl FnOnce(&mut FamilyKeyUpdate),
    ) -> ApprovedDevice {
        let mut changed = approved.clone();
        let known = &approved.known_devices;
        let version = FamilyKeyUpdateFactory::count_version(&known.log).unwrap();
        let key = SecretProvider::draw_rotated_key(approved.family_key.area_id, version);
        let usable = KeyWrapper::check_public_keys(&known.access);
        let recipients = KeyRotationRules::choose_recipients(&known.access, &usable);
        let author = SecretProvider::draw_device_secrets();
        let endpoint = author.public_keys().endpoint;
        let mut update = FamilyKeyUpdateFactory::create(&known.log, endpoint, &key, &recipients);
        change(&mut update);
        let signed = MessageSigner::sign_key_update(&update, &author.endpoint);
        let family = changed.documents.remove(0);
        let author = LogIdentifiers::device_id(&endpoint);
        let family = HouseholdDocumentMapper::write_family_key_update(family, author, &signed);
        changed.documents = vec![family];
        changed.family_key = key;
        changed
    }

    #[test]
    fn only_a_signed_update_for_the_valid_sheet_opens_a_later_key() {
        let (approved, keys, code, _) = approval();
        let check = |approved: &ApprovedDevice| {
            RecoveryApprovalRules::check_approval(approved, &keys, &code)
        };
        assert!(check(&with_update(&approved, |_| {})));
        assert!(!check(
            &with_update(&approved, |update| update.author = [9; 32])
        ));
        assert!(!check(&with_update(&approved, |update| {
            update.recovery.as_mut().unwrap().0 = SheetId::from_bytes([9; 16]);
        })));
        let mut without_sheet = with_update(&approved, |_| {});
        without_sheet.known_devices.access.valid_sheet = None;
        assert!(!check(&without_sheet));
    }
}
