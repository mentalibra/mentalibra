//! Decides which family key counts and who gets it.

use std::cmp::Reverse;

use mentalibra_core::household::{
    AreaId, Device, DeviceId, FamilyKeyUpdate, Household, RecoveryWrap, WrappedKey,
};
use mentalibra_store::{key_wrapper::UsablePublicKeys, keys::Keyring};

use crate::recovery_sheet_rules::RecoverySheetRules;

/// An update further ahead than this does not count, so that nobody drives the
/// versions to their end in one step. Honest devices never get there.
const MOST_VERSIONS_AHEAD: u32 = 1000;

/// Who gets the family key, and which devices should but cannot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyRecipients {
    pub devices: Vec<Device>,
    pub sheet: Option<RecoveryWrap>,
    /// Active devices without a usable public key.
    pub left_out_devices: Vec<DeviceId>,
}

/// What this device does about the family key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyStep {
    Keep,
    /// The newest key does not reach exactly the recipients of today.
    Reissue,
    /// Use the first of these keys that opens, the best one first.
    Adopt {
        /// Who wrote the newest update.
        newest_author: DeviceId,
        wrapped_keys: Vec<(DeviceId, WrappedKey)>,
    },
}

#[derive(Debug)]
pub struct KeyRotationRules;

impl KeyRotationRules {
    /// Every active device, and the recovery sheet while it counts, as far as
    /// their public keys are usable.
    pub fn choose_recipients(household: &Household, usable: &UsablePublicKeys) -> KeyRecipients {
        let (devices, left_out): (Vec<_>, Vec<_>) = household
            .devices
            .iter()
            .filter(|device| device.removal.is_none())
            .cloned()
            .partition(|device| usable.devices.contains(&device.device_id));
        let sheet =
            RecoverySheetRules::find_valid_sheet(household.recovery.as_ref(), &household.devices)
                .filter(|sheet| usable.sheet == Some(sheet.sheet_id))
                .cloned();
        KeyRecipients {
            devices,
            sheet,
            left_out_devices: left_out.iter().map(|device| device.device_id).collect(),
        }
    }

    /// What to do with these updates. A device that was removed does nothing.
    pub fn decide_key_step(
        updates: &[FamilyKeyUpdate],
        household: &Household,
        recipients: &KeyRecipients,
        keyring: &Keyring,
    ) -> KeyStep {
        if !is_active(household, keyring.device_id) {
            return KeyStep::Keep;
        }
        let countable = Self::order(updates, household, keyring.family_key.version);
        let Some(newest) = countable.first() else {
            // The founding key: every device that was removed knows it.
            let is_anybody_removed = household.devices.iter().any(|d| d.removal.is_some());
            return if is_anybody_removed {
                KeyStep::Reissue
            } else {
                KeyStep::Keep
            };
        };
        if Self::needs_reissue(newest, recipients) {
            return KeyStep::Reissue;
        }
        if !Self::is_newer(newest, keyring, household) {
            return KeyStep::Keep;
        }
        KeyStep::Adopt {
            newest_author: newest.author,
            wrapped_keys: countable
                .iter()
                .filter(|update| Self::is_newer(update, keyring, household))
                .filter(|update| !Self::needs_reissue(update, recipients))
                .filter_map(|update| {
                    let area_id = keyring.family_key.area_id;
                    let wrapped = Self::find_wrapped_key(update, area_id, keyring.device_id)?;
                    Some((update.author, wrapped.clone()))
                })
                .collect(),
        }
    }

    /// Whether the recovery sheet was left behind by a change of the key. The
    /// key it was confirmed with can always be opened.
    pub fn is_sheet_outdated(
        household: &Household,
        usable: &UsablePublicKeys,
        keyring: &Keyring,
    ) -> bool {
        household.recovery.as_ref().is_some_and(|sheet| {
            usable.sheet != Some(sheet.sheet_id) && sheet.key_version != keyring.family_key.version
        })
    }

    /// The update whose key the household uses, see [`KeyRotationRules::order`].
    /// `own_version` is the version of the key this device has.
    pub fn select<'a>(
        updates: &'a [FamilyKeyUpdate],
        household: &Household,
        own_version: u32,
    ) -> Option<&'a FamilyKeyUpdate> {
        Self::order(updates, household, own_version)
            .first()
            .copied()
    }

    /// The updates that count: the highest version first, and the smaller
    /// author if two are equal.
    ///
    /// Updates of removed devices do not count. Otherwise a lost device could
    /// block every further change of the key, for example with the highest
    /// possible version. Nor does a version far above the own one.
    fn order<'a>(
        updates: &'a [FamilyKeyUpdate],
        household: &Household,
        own_version: u32,
    ) -> Vec<&'a FamilyKeyUpdate> {
        let mut countable: Vec<_> = updates
            .iter()
            .filter(|update| is_active(household, update.author))
            .filter(|update| update.version.saturating_sub(own_version) <= MOST_VERSIONS_AHEAD)
            .collect();
        countable.sort_by_key(|update| (Reverse(update.version), update.author));
        countable
    }

    /// Whether the selected update replaces the key this device uses. A key
    /// from a removed device gives way to any other.
    pub fn is_newer(update: &FamilyKeyUpdate, keyring: &Keyring, household: &Household) -> bool {
        let Some(author) = keyring
            .family_key_author
            .filter(|author| is_active(household, *author))
        else {
            return true;
        };
        let own = (keyring.family_key.version, Reverse(author));
        (update.version, Reverse(update.author)) > own
    }

    /// Whether the update reaches anybody else than these recipients, or not
    /// all of them.
    pub fn needs_reissue(update: &FamilyKeyUpdate, recipients: &KeyRecipients) -> bool {
        let has_a_key = |device_id| update.devices.iter().any(|(id, _)| *id == device_id);
        let may_have_one = |device_id| {
            let mut devices = recipients.devices.iter();
            devices.any(|device| device.device_id == device_id)
        };
        let everybody_has_a_key = recipients.devices.iter().all(|d| has_a_key(d.device_id));
        let nobody_else_has_a_key = update.devices.iter().all(|(id, _)| may_have_one(*id));
        let same_sheet = update.recovery.as_ref().map(|(id, _)| *id)
            == recipients.sheet.as_ref().map(|sheet| sheet.sheet_id);
        !(everybody_has_a_key && nobody_else_has_a_key && same_sheet)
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

/// Whether the device belongs to the household and was not removed.
fn is_active(household: &Household, device_id: DeviceId) -> bool {
    let mut devices = household.devices.iter();
    devices.any(|device| device.device_id == device_id && device.removal.is_none())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mentalibra_core::device_log::EntryId;
    use mentalibra_core::{
        household::{Device, DeviceRemoval, HouseholdDraft, SheetId, Timestamp},
        household_factory::HouseholdFactory,
    };
    use mentalibra_store::{
        key_wrapper::KeyWrapper, pin_key_deriver::PinKeyDeriver, secret_provider::SecretProvider,
    };

    fn needs_reissue(update: &FamilyKeyUpdate, household: &Household) -> bool {
        let usable = KeyWrapper::check_public_keys(household);
        let recipients = KeyRotationRules::choose_recipients(household, &usable);
        KeyRotationRules::needs_reissue(update, &recipients)
    }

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
            EntryId([1; 32]),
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
        assert!(!needs_reissue(&update, &household));
        update.devices.pop();
        assert!(needs_reissue(&update, &household));
        household.devices[1].removal = Some(DeviceRemoval {
            removed_at: now,
            removed_by: keys.ids.member_id,
        });
        assert!(!needs_reissue(&update, &household));
        update.devices.push((other_id, wrap()));
        assert!(needs_reissue(&update, &household));
        update.devices.pop();

        let code = crate::recovery_code_factory::RecoveryCodeFactory::create(
            &SecretProvider::draw_recovery_digits(),
        );
        let sheet = KeyWrapper::wrap_with_recovery_code(&code, &keys.family_key, now);
        household.recovery = Some(sheet.clone());
        assert!(needs_reissue(&update, &household));
        update.recovery = Some((SheetId::from_bytes([42; 16]), wrap()));
        assert!(needs_reissue(&update, &household));
        update.recovery = Some((sheet.sheet_id, wrap()));
        assert!(!needs_reissue(&update, &household));

        // Once its creator is removed, the sheet gets no new key.
        let mut created = sheet;
        created.created_by = Some(other_id);
        household.recovery = Some(created);
        assert!(needs_reissue(&update, &household));
        update.recovery = None;
        assert!(!needs_reissue(&update, &household));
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
        let mut household = HouseholdFactory::create(&draft, &ids, EntryId([1; 32]), now);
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
        let own = keyring(1, None);
        let updates = [update(1, 2), update(4, 3), update(2, 3)];
        assert_eq!(
            KeyRotationRules::select(&updates, &all, own.family_key.version),
            Some(&updates[2])
        );
        assert_eq!(
            KeyRotationRules::select(&[], &all, own.family_key.version),
            None
        );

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
        let selected = KeyRotationRules::select(&updates, &without_four, 1);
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
    /// An update that reaches these devices. Nothing in it can be opened.
    fn update_for(device: u8, version: u32, recipients: &[u8]) -> FamilyKeyUpdate {
        let wrapped = WrappedKey {
            area_id: AreaId::from_bytes([7; 16]),
            version,
            ephemeral_public: [1; 32],
            nonce: [2; 24],
            ciphertext: vec![device],
        };
        FamilyKeyUpdate {
            devices: recipients
                .iter()
                .map(|number| (author(*number), wrapped.clone()))
                .collect(),
            ..update(device, version)
        }
    }

    const EVERYBODY: [u8; 9] = [1, 2, 3, 4, 5, 6, 7, 8, 9];

    /// The step of device 3, which uses this version of device 1.
    fn decide(updates: &[FamilyKeyUpdate], household: &Household, version: u32) -> KeyStep {
        let mut ring = keyring(version, Some(1));
        ring.device_id = author(3);
        ring.family_key.area_id = AreaId::from_bytes([7; 16]);
        let usable = KeyWrapper::check_public_keys(household);
        let recipients = KeyRotationRules::choose_recipients(household, &usable);
        KeyRotationRules::decide_key_step(updates, household, &recipients, &ring)
    }

    fn adopted_from(step: &KeyStep) -> Vec<DeviceId> {
        match step {
            KeyStep::Adopt { wrapped_keys, .. } => {
                wrapped_keys.iter().map(|(author, _)| *author).collect()
            }
            KeyStep::Keep | KeyStep::Reissue => panic!("{step:?}"),
        }
    }

    #[test]
    fn the_founding_key_stays_until_somebody_is_removed() {
        assert_eq!(decide(&[], &household(&[]), 1), KeyStep::Keep);
        assert_eq!(decide(&[], &household(&[4]), 1), KeyStep::Reissue);
        assert_eq!(decide(&[], &household(&[3]), 1), KeyStep::Keep, "itself");
    }

    #[test]
    fn a_key_for_other_recipients_is_replaced_and_the_right_one_kept() {
        let all = household(&[]);
        let right = [update_for(1, 2, &EVERYBODY)];
        assert_eq!(decide(&right, &all, 2), KeyStep::Keep);
        assert_eq!(adopted_from(&decide(&right, &all, 1)), [author(1)]);
        assert_eq!(decide(&right, &household(&[4]), 2), KeyStep::Reissue);
        assert_eq!(decide(&right, &household(&[4]), 1), KeyStep::Reissue);
    }

    #[test]
    fn older_usable_keys_follow_the_newest_one() {
        let all = household(&[]);
        let updates = [
            update_for(1, 2, &EVERYBODY),
            update_for(5, 3, &EVERYBODY),
            update_for(6, 5, &EVERYBODY[1..]),
            update_for(7, 6, &EVERYBODY),
            update_for(8, 6, &EVERYBODY),
        ];
        let step = decide(&updates, &all, 2);
        assert_eq!(adopted_from(&step), [author(7), author(8), author(5)]);
        assert!(matches!(step, KeyStep::Adopt { newest_author, .. } if newest_author == author(7)));
    }

    #[test]
    fn a_version_far_ahead_does_not_count() {
        let all = household(&[]);
        let ahead = |version| decide(&[update_for(5, version, &EVERYBODY)], &all, 7);
        assert_eq!(adopted_from(&ahead(1007)), [author(5)]);
        assert_eq!(ahead(1008), KeyStep::Keep);
        assert_eq!(ahead(u32::MAX), KeyStep::Keep);
        let highest = [update_for(5, u32::MAX, &EVERYBODY)];
        let step = decide(&highest, &all, u32::MAX - 1);
        assert_eq!(adopted_from(&step), [author(5)], "no overflow");
    }

    #[test]
    fn a_sheet_is_outdated_once_the_key_changed_without_it() {
        let mut household = household(&[]);
        let is_outdated = |household: &Household, version| {
            let usable = KeyWrapper::check_public_keys(household);
            KeyRotationRules::is_sheet_outdated(household, &usable, &keyring(version, None))
        };
        assert!(!is_outdated(&household, 2), "there is none");
        let code = crate::recovery_code_factory::RecoveryCodeFactory::create(
            &SecretProvider::draw_recovery_digits(),
        );
        let key = SecretProvider::draw_personal_key();
        let now = Timestamp { unix_millis: 0 };
        let sheet = KeyWrapper::wrap_with_recovery_code(&code, &key, now);
        household.recovery = Some(sheet.clone());
        assert!(!is_outdated(&household, key.version + 1));
        household.recovery = Some(RecoveryWrap {
            sealing_public_key: None,
            ..sheet
        });
        assert!(!is_outdated(&household, key.version));
        assert!(is_outdated(&household, key.version + 1));
    }

    #[test]
    fn unusable_recipients_are_left_out_and_named() {
        let mut household = household(&[4]);
        household.devices[1].public_keys.sealing = [0; 32];
        household.devices[3].public_keys.sealing = [0; 32];
        let choose = |household: &Household| {
            let usable = KeyWrapper::check_public_keys(household);
            KeyRotationRules::choose_recipients(household, &usable)
        };
        let recipients = choose(&household);
        let devices: Vec<_> = recipients.devices.iter().map(|d| d.device_id).collect();
        assert_eq!(devices, [1, 3, 5, 6, 7, 8, 9].map(author));
        assert_eq!(recipients.left_out_devices, [author(2)]);
        assert_eq!(recipients.sheet, None);

        let code = crate::recovery_code_factory::RecoveryCodeFactory::create(
            &SecretProvider::draw_recovery_digits(),
        );
        let now = Timestamp { unix_millis: 0 };
        let key = SecretProvider::draw_personal_key();
        let sheet = KeyWrapper::wrap_with_recovery_code(&code, &key, now);
        household.recovery = Some(sheet.clone());
        assert_eq!(choose(&household).sheet, Some(sheet.clone()));
        household.recovery = Some(RecoveryWrap {
            sealing_public_key: Some([0; 32]),
            ..sheet
        });
        assert_eq!(choose(&household).sheet, None);
    }
}
