//! Orders family key changes and checks whether their recipients are current.

use std::cmp::Reverse;

use mentalibra_core::{
    household::{AreaDocument, FamilyKeyUpdate, Household, RecoveryWrap},
    household_document_mapper::HouseholdDocumentMapper,
};
use mentalibra_store::keys::Keyring;

#[derive(Debug)]
pub struct KeyRotationRules;

impl KeyRotationRules {
    pub fn select(updates: &[FamilyKeyUpdate]) -> Option<&FamilyKeyUpdate> {
        updates
            .iter()
            .max_by_key(|update| (update.version, Reverse(update.author)))
    }

    pub fn is_newer(update: &FamilyKeyUpdate, keyring: &Keyring) -> bool {
        update.version > keyring.family_key.version
            || (update.version == keyring.family_key.version
                && keyring
                    .family_key_author
                    .is_none_or(|author| update.author < author))
    }

    pub fn needs_reissue(update: &FamilyKeyUpdate, household: &Household) -> bool {
        let active = household
            .devices
            .iter()
            .filter(|device| device.removal.is_none());
        let all_active_have_a_wrap = active
            .clone()
            .all(|device| update.devices.iter().any(|(id, _)| *id == device.device_id));
        let no_removed_recipient = update
            .devices
            .iter()
            .all(|(id, _)| active.clone().any(|device| device.device_id == *id));
        let same_sheet = update.recovery.as_ref().map(|(id, _)| *id)
            == household.recovery.as_ref().map(|sheet| sheet.sheet_id);
        !(all_active_have_a_wrap && no_removed_recipient && same_sheet)
    }

    /// The current sheet opens the key from the winning rotation, if that
    /// rotation included this sheet.
    pub fn recovery_wrap(area: &AreaDocument) -> Option<RecoveryWrap> {
        let mut sheet =
            HouseholdDocumentMapper::read_household(std::slice::from_ref(area)).recovery?;
        let updates = HouseholdDocumentMapper::read_family_key_updates(area);
        if let Some((id, key)) = Self::select(&updates).and_then(|update| update.recovery.as_ref())
        {
            let base_version = sheet
                .rotated_key
                .as_ref()
                .map_or(sheet.key_version, |key| key.version);
            if *id == sheet.sheet_id && key.area_id == area.area_id && key.version >= base_version {
                sheet.rotated_key = Some(key.clone());
            }
        }
        Some(sheet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mentalibra_core::household::DeviceId;
    use mentalibra_store::{
        key_wrapper::KeyWrapper,
        keys::{PinKey, Secret},
        secret_provider::SecretProvider,
    };

    #[test]
    fn reissue_requires_a_mismatch_in_recipients_or_recovery_sheet() {
        use mentalibra_core::household::{DeviceRemoval, HouseholdDraft, SheetId, Timestamp};
        use mentalibra_core::household_factory::HouseholdFactory;
        use mentalibra_store::keys::WrappedKey;

        let keys = SecretProvider::draw_new_household_keys();
        let now = Timestamp { unix_millis: 0 };
        let mut household = HouseholdFactory::create(
            &HouseholdDraft {
                household_name: "Test".into(),
                member_name: "Owner".into(),
                device_name: "Phone".into(),
            },
            &keys.ids,
            now,
        );
        let other_id = DeviceId::from_bytes([32; 16]);
        let mut other = household.devices[0].clone();
        other.device_id = other_id;
        household.devices.push(other);
        let wrap = || WrappedKey {
            area_id: keys.family_key.area_id,
            version: 2,
            ephemeral_public: [1; 32],
            nonce: [2; 24],
            ciphertext: vec![3; 48],
        };
        let mut update = FamilyKeyUpdate {
            author: keys.ids.device_id,
            version: 2,
            devices: vec![(keys.ids.device_id, wrap()), (other_id, wrap())],
            recovery: None,
        };
        assert!(!KeyRotationRules::needs_reissue(&update, &household));
        update.devices.pop();
        assert!(KeyRotationRules::needs_reissue(&update, &household));
        household.devices[1].removal = Some(DeviceRemoval {
            removed_at: now,
            removed_by: keys.ids.member_id,
        });
        assert!(!KeyRotationRules::needs_reissue(&update, &household));
        update.devices.push((other_id, wrap()));
        assert!(KeyRotationRules::needs_reissue(&update, &household));
        update.devices.pop();

        let code = crate::recovery_code_rules::RecoveryCodeRules::build_recovery_code(
            &SecretProvider::draw_recovery_digits(),
        );
        let sheet = KeyWrapper::wrap_with_recovery_code(&code, &keys.family_key, now);
        household.recovery = Some(sheet.clone());
        assert!(KeyRotationRules::needs_reissue(&update, &household));
        update.recovery = Some((SheetId::from_bytes([42; 16]), wrap()));
        assert!(KeyRotationRules::needs_reissue(&update, &household));
        update.recovery = Some((sheet.sheet_id, wrap()));
        assert!(!KeyRotationRules::needs_reissue(&update, &household));
    }

    #[test]
    fn version_wins_first_then_smaller_device_id() {
        let author = |number| DeviceId::from_bytes([number; 16]);
        let update = |device, version| FamilyKeyUpdate {
            author: author(device),
            version,
            devices: Vec::new(),
            recovery: None,
        };
        let older = update(1, 2);
        let higher_id = update(4, 3);
        let lower_id = update(2, 3);
        let updates = [older.clone(), higher_id.clone(), lower_id.clone()];
        assert_eq!(KeyRotationRules::select(&updates), Some(&lower_id));
        assert_eq!(KeyRotationRules::select(&[]), None);

        let new_household = SecretProvider::draw_new_household_keys();
        let mut ring = KeyWrapper::assemble_keyring(
            &PinKey(Secret::new([1; 32])),
            SecretProvider::draw_pin_parameters(),
            &new_household.device_keys(),
        );
        ring.family_key.version = 3;
        ring.family_key_author = Some(author(4));
        assert!(!KeyRotationRules::is_newer(&older, &ring));
        assert!(!KeyRotationRules::is_newer(&higher_id, &ring));
        assert!(KeyRotationRules::is_newer(&lower_id, &ring));
        assert!(KeyRotationRules::is_newer(&update(9, 4), &ring));
        ring.family_key_author = None;
        assert!(KeyRotationRules::is_newer(&higher_id, &ring));
    }
}
