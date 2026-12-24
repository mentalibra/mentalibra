//! Orders family key changes and checks whether their recipients are current.

use std::cmp::Reverse;

use mentalibra_core::household::{AreaId, DeviceId, FamilyKeyUpdate, Household, WrappedKey};
use mentalibra_store::keys::Keyring;

use crate::{household_devices::HouseholdDevices, recovery_sheet_rules::RecoverySheetRules};

#[derive(Debug)]
pub struct KeyRotationRules;

impl KeyRotationRules {
    /// The update whose key the household uses: the highest version, and the
    /// smaller author if two are equal.
    ///
    /// Updates of removed devices do not count. Otherwise a lost device could
    /// block every further change of the key, for example with the highest
    /// possible version.
    pub fn select<'a>(
        updates: &'a [FamilyKeyUpdate],
        household: &Household,
    ) -> Option<&'a FamilyKeyUpdate> {
        updates
            .iter()
            .filter(|update| HouseholdDevices::is_active(household, update.author))
            .max_by_key(|update| (update.version, Reverse(update.author)))
    }

    /// Whether the selected update replaces the key this device uses. A key
    /// from a removed device gives way to any other.
    pub fn is_newer(update: &FamilyKeyUpdate, keyring: &Keyring, household: &Household) -> bool {
        let Some(author) = keyring
            .family_key_author
            .filter(|author| HouseholdDevices::is_active(household, *author))
        else {
            return true;
        };
        let own = (keyring.family_key.version, Reverse(author));
        (update.version, Reverse(update.author)) > own
    }

    /// Whether the update reaches exactly the devices and the recovery sheet
    /// the household has now. A sheet that no longer counts gets no key.
    pub fn needs_reissue(update: &FamilyKeyUpdate, household: &Household) -> bool {
        let every_device_has_a_key = household
            .devices
            .iter()
            .filter(|device| device.removal.is_none())
            .all(|device| update.devices.iter().any(|(id, _)| *id == device.device_id));
        let no_removed_device_has_a_key = update
            .devices
            .iter()
            .all(|(id, _)| HouseholdDevices::is_active(household, *id));
        let sheet =
            RecoverySheetRules::find_valid_sheet(household.recovery.as_ref(), &household.devices);
        let same_sheet =
            update.recovery.as_ref().map(|(id, _)| *id) == sheet.map(|sheet| sheet.sheet_id);
        !(every_device_has_a_key && no_removed_device_has_a_key && same_sheet)
    }

    /// The wrapping for this device, if it belongs to this update and area.
    pub fn find_wrapped_key(
        update: &FamilyKeyUpdate,
        area_id: AreaId,
        device_id: DeviceId,
    ) -> Option<&WrappedKey> {
        update
            .devices
            .iter()
            .find(|(id, _)| *id == device_id)
            .map(|(_, wrapped)| wrapped)
            .filter(|wrapped| wrapped.version == update.version && wrapped.area_id == area_id)
    }

    /// One above the selected update. Without one, one above the own key.
    /// `None` if there is no version left.
    pub fn choose_next_version(
        selected: Option<&FamilyKeyUpdate>,
        keyring: &Keyring,
    ) -> Option<u32> {
        selected
            .map_or(keyring.family_key.version, |update| update.version)
            .checked_add(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mentalibra_core::{
        household::{Device, DeviceRemoval, HouseholdDraft, SheetId, Timestamp},
        household_factory::HouseholdFactory,
    };
    use mentalibra_store::{
        key_wrapper::KeyWrapper, pin_key_deriver::PinKeyDeriver, secret_provider::SecretProvider,
    };

    #[test]
    fn reissue_requires_a_mismatch_in_recipients_or_recovery_sheet() {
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

        let code = crate::recovery_code_factory::RecoveryCodeFactory::create(
            &SecretProvider::draw_recovery_digits(),
        );
        let sheet = KeyWrapper::wrap_with_recovery_code(&code, &keys.family_key, now);
        household.recovery = Some(sheet.clone());
        assert!(KeyRotationRules::needs_reissue(&update, &household));
        update.recovery = Some((SheetId::from_bytes([42; 16]), wrap()));
        assert!(KeyRotationRules::needs_reissue(&update, &household));
        update.recovery = Some((sheet.sheet_id, wrap()));
        assert!(!KeyRotationRules::needs_reissue(&update, &household));

        // Once its creator is removed, the sheet gets no new key.
        let mut created = sheet;
        created.created_by = Some(other_id);
        household.recovery = Some(created);
        assert!(KeyRotationRules::needs_reissue(&update, &household));
        update.recovery = None;
        assert!(!KeyRotationRules::needs_reissue(&update, &household));
    }

    fn author(number: u8) -> DeviceId {
        DeviceId::from_bytes([number; 16])
    }

    fn update(device: u8, version: u32) -> FamilyKeyUpdate {
        FamilyKeyUpdate {
            author: author(device),
            version,
            devices: Vec::new(),
            recovery: None,
        }
    }

    /// A household with the devices 1 to 9. The given ones were removed.
    fn household(removed: &[u8]) -> Household {
        let ids = SecretProvider::draw_new_household_keys().ids;
        let now = Timestamp { unix_millis: 0 };
        let draft = HouseholdDraft {
            household_name: "Test".into(),
            member_name: "Owner".into(),
            device_name: "Phone".into(),
        };
        let mut household = HouseholdFactory::create(&draft, &ids, now);
        let template = household.devices.remove(0);
        household.devices = (1..=9)
            .map(|number| Device {
                device_id: author(number),
                removal: removed.contains(&number).then_some(DeviceRemoval {
                    removed_at: now,
                    removed_by: ids.member_id,
                }),
                ..template.clone()
            })
            .collect();
        household
    }

    fn keyring(version: u32, key_author: Option<u8>) -> Keyring {
        let parameters = SecretProvider::draw_pin_parameters();
        let mut ring = KeyWrapper::assemble_keyring(
            &PinKeyDeriver::derive("1234", &parameters),
            parameters,
            &SecretProvider::draw_new_household_keys().device_keys(),
        );
        ring.family_key.version = version;
        ring.family_key_author = key_author.map(author);
        ring
    }

    #[test]
    fn highest_version_wins_then_the_smaller_device() {
        let all = household(&[]);
        let updates = [update(1, 2), update(4, 3), update(2, 3)];
        assert_eq!(KeyRotationRules::select(&updates, &all), Some(&updates[2]));
        assert_eq!(KeyRotationRules::select(&[], &all), None);

        let is_newer = |device, version| {
            KeyRotationRules::is_newer(&update(device, version), &keyring(3, Some(4)), &all)
        };
        assert!(!is_newer(1, 2), "older");
        assert!(!is_newer(4, 3), "the same");
        assert!(is_newer(2, 3), "smaller device");
        assert!(!is_newer(5, 3), "larger device");
        assert!(is_newer(9, 4), "newer");
        let unknown_author = keyring(3, None);
        assert!(KeyRotationRules::is_newer(
            &update(4, 3),
            &unknown_author,
            &all
        ));
    }

    #[test]
    fn a_removed_device_cannot_block_the_next_key() {
        let without_four = household(&[4]);
        let updates = [update(4, u32::MAX), update(2, 2)];
        let selected = KeyRotationRules::select(&updates, &without_four);
        assert_eq!(selected, Some(&updates[1]));

        let blocked = keyring(u32::MAX, Some(4));
        assert!(KeyRotationRules::is_newer(
            &updates[1],
            &blocked,
            &without_four
        ));
        assert_eq!(
            KeyRotationRules::choose_next_version(selected, &blocked),
            Some(3)
        );
    }

    #[test]
    fn next_version_follows_the_selected_update_or_the_own_key() {
        let next = KeyRotationRules::choose_next_version;
        assert_eq!(next(None, &keyring(1, None)), Some(2));
        assert_eq!(next(Some(&update(1, 7)), &keyring(3, Some(4))), Some(8));
        assert_eq!(next(Some(&update(1, u32::MAX)), &keyring(3, Some(4))), None);
    }

    #[test]
    fn only_a_wrapping_for_this_device_area_and_version_counts() {
        let area_id = AreaId::from_bytes([7; 16]);
        let wrapped = WrappedKey {
            area_id,
            version: 2,
            ephemeral_public: [1; 32],
            nonce: [2; 24],
            ciphertext: Vec::new(),
        };
        let mut update = update(1, 2);
        update.devices = vec![(author(3), wrapped.clone())];
        let find = KeyRotationRules::find_wrapped_key;
        assert_eq!(find(&update, area_id, author(3)), Some(&wrapped));
        assert_eq!(find(&update, area_id, author(4)), None);
        assert_eq!(find(&update, AreaId::from_bytes([8; 16]), author(3)), None);
        update.version = 3;
        assert_eq!(find(&update, area_id, author(3)), None);
    }
}
