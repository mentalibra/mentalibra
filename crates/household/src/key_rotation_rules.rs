//! Decides which family key counts and who gets it.

use std::{cmp::Reverse, collections::BTreeSet};

use mentalibra_core::{
    device_log::{
        DeviceAccess, DeviceLog, DeviceState, EntryId, HouseholdAccess, LogChange, LogSheet,
    },
    device_log_order::DeviceLogOrder,
    household::{AreaId, DeviceId, FamilyKeyUpdate, VerifiedKeyUpdate, WrappedKey},
    log_identifiers::LogIdentifiers,
};
use mentalibra_store::{
    key_wrapper::UsablePublicKeys,
    keys::{AreaKey, Keyring},
};

use crate::session::KnownDevices;

/// Who gets the family key, and which devices should but cannot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyRecipients {
    pub devices: Vec<DeviceAccess>,
    pub sheet: Option<LogSheet>,
    /// Active devices without a usable public key.
    pub left_out_devices: Vec<DeviceId>,
}

/// What this device does about the family key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyStep {
    Keep,
    /// No key fits the household of today.
    Reissue,
    /// Use the first of these keys that opens, the best one first.
    Adopt(Vec<(DeviceId, WrappedKey)>),
}

#[derive(Debug)]
pub struct KeyRotationRules;

impl KeyRotationRules {
    /// Every active device, and the recovery sheet while it counts, as far as
    /// their public keys are usable.
    pub fn choose_recipients(access: &HouseholdAccess, usable: &UsablePublicKeys) -> KeyRecipients {
        let active = access.devices.iter();
        let active = active.filter(|device| device.state == DeviceState::Active);
        let (devices, left_out): (Vec<_>, Vec<_>) = active
            .cloned()
            .partition(|device| usable.devices.contains(&device.device_id));
        let sheet = access.valid_sheet.map(|valid| valid.sheet);
        KeyRecipients {
            devices,
            sheet: sheet.filter(|sheet| usable.sheet == Some(sheet.sheet_id)),
            left_out_devices: left_out.iter().map(|device| device.device_id).collect(),
        }
    }

    /// What to do with these updates. A device that is not active does
    /// nothing.
    pub fn decide_key_step(
        updates: &[VerifiedKeyUpdate],
        known: &KnownDevices,
        recipients: &KeyRecipients,
        keyring: &Keyring,
    ) -> KeyStep {
        if !is_active(&known.access, keyring.device_id) {
            return KeyStep::Keep;
        }
        let mut fitting: Vec<_> = updates
            .iter()
            .filter(|verified| fits(&verified.update, known, recipients))
            .map(|verified| {
                let author = LogIdentifiers::device_id(&verified.update.author);
                (author, verified)
            })
            .collect();
        fitting.sort_by_key(|(author, verified)| {
            (
                Reverse(verified.update.version),
                *author,
                verified.update_id,
            )
        });
        if !fitting.is_empty() {
            let area_id = keyring.family_key.area_id;
            let wrapped_keys = fitting.into_iter().filter_map(|(author, verified)| {
                let wrapped = find_wrapped_key(&verified.update, area_id, keyring.device_id)?;
                Some((author, wrapped.clone()))
            });
            return KeyStep::Adopt(wrapped_keys.collect());
        }
        if Self::may_reissue(&known.access) && !is_founding_key_enough(known, keyring) {
            KeyStep::Reissue
        } else {
            KeyStep::Keep
        }
    }

    /// Nobody issues a key while a removal is disputed: the two sides would
    /// go on replacing the key of each other.
    pub fn may_reissue(access: &HouseholdAccess) -> bool {
        access
            .disputed
            .iter()
            .all(|disputed| disputed.counts.is_some())
    }

    /// Whether this device uses the key already.
    pub fn is_in_use(key: &AreaKey, keyring: &Keyring) -> bool {
        let own = &keyring.family_key;
        key.version == own.version && key.secret.expose() == own.secret.expose()
    }

    /// Whether the valid recovery sheet cannot get the family key.
    pub fn is_sheet_unusable(access: &HouseholdAccess, usable: &UsablePublicKeys) -> bool {
        let sheet = access.valid_sheet.map(|valid| valid.sheet.sheet_id);
        sheet.is_some() && usable.sheet != sheet
    }
}

/// Whether the key of this update is right for the household of today:
///
/// - Its author is active, and counted the entries it knew correctly.
/// - It reaches exactly these recipients.
/// - Its author knew every removal. Otherwise a device that came and went
///   since would still know the key.
fn fits(update: &FamilyKeyUpdate, known: &KnownDevices, recipients: &KeyRecipients) -> bool {
    let author = LogIdentifiers::device_id(&update.author);
    if update.household_anchor != known.log.household_anchor || !is_active(&known.access, author) {
        return false;
    }
    let Some(history) = DeviceLogOrder::collect_history(&known.log, &update.parents) else {
        return false;
    };
    usize::try_from(update.version) == Ok(history.len())
        && knows_every_removal(&history, &known.log)
        && reaches_exactly(update, recipients)
}

fn knows_every_removal(history: &BTreeSet<EntryId>, log: &DeviceLog) -> bool {
    log.entries
        .iter()
        .filter(|(_, entry)| matches!(entry.entry.change, LogChange::DevicesRemoved { .. }))
        .all(|(entry_id, _)| history.contains(entry_id))
}

fn reaches_exactly(update: &FamilyKeyUpdate, recipients: &KeyRecipients) -> bool {
    let reached: BTreeSet<DeviceId> = update.devices.iter().map(|(id, _)| *id).collect();
    let wanted: BTreeSet<DeviceId> = recipients
        .devices
        .iter()
        .map(|device| device.device_id)
        .collect();
    let sheet = update.recovery.as_ref().map(|(sheet_id, _)| *sheet_id);
    reached == wanted && sheet == recipients.sheet.map(|sheet| sheet.sheet_id)
}

/// The key from the founding went to every device that joined. It is enough
/// until one of them leaves or a recovery sheet needs a key.
fn is_founding_key_enough(known: &KnownDevices, keyring: &Keyring) -> bool {
    let mut entries = known.log.entries.values();
    let is_anybody_removed =
        entries.any(|entry| matches!(entry.entry.change, LogChange::DevicesRemoved { .. }));
    keyring.family_key_author.is_none() && !is_anybody_removed && known.access.valid_sheet.is_none()
}

/// The wrapping for this device, if it belongs to this update and area.
fn find_wrapped_key(
    update: &FamilyKeyUpdate,
    area_id: AreaId,
    device_id: DeviceId,
) -> Option<&WrappedKey> {
    let mut devices = update.devices.iter();
    devices
        .find(|(id, _)| *id == device_id)
        .map(|(_, wrapped)| wrapped)
        .filter(|wrapped| wrapped.version == update.version && wrapped.area_id == area_id)
}

fn is_active(access: &HouseholdAccess, device_id: DeviceId) -> bool {
    let mut devices = access.devices.iter();
    devices.any(|device| device.device_id == device_id && device.state == DeviceState::Active)
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        device_log::{Ownership, RemovalDecisions},
        device_log_merge::DeviceLogMerge,
        device_log_rules::DeviceLogRules,
        family_key_update_codec::FamilyKeyUpdateCodec,
        household::SheetId,
    };
    use mentalibra_store::{
        key_wrapper::KeyWrapper, keys::DeviceSecrets, pin_key_deriver::PinKeyDeriver,
        secret_provider::SecretProvider,
    };

    use super::*;
    use crate::{
        family_key_update_factory::FamilyKeyUpdateFactory,
        recovery_code_factory::RecoveryCodeFactory, setup_interactors::test_data::*,
    };

    const AREA: AreaId = AreaId::from_bytes([7; 16]);

    /// Three devices of one household: the founder first.
    struct Household {
        devices: [DeviceSecrets; 3],
        log: DeviceLog,
    }

    impl Household {
        fn new() -> Self {
            let (phone, log) = founding_log();
            let [tablet, laptop] = [(); 2].map(|()| SecretProvider::draw_device_secrets());
            let log = add_to_log(&log, &phone, &tablet, Ownership::NewPerson);
            let log = add_to_log(&log, &phone, &laptop, Ownership::NewPerson);
            Self {
                devices: [phone, tablet, laptop],
                log,
            }
        }

        fn id(&self, device: usize) -> DeviceId {
            id_of(&self.devices[device])
        }

        fn remove(&mut self, author: usize, target: usize) {
            self.log = remove_from_log(&self.log, &self.devices[author], &[self.id(target)]);
        }

        fn replace_sheet(&mut self, author: usize) -> LogSheet {
            let digits = SecretProvider::draw_recovery_digits();
            let sheet = KeyWrapper::create_sheet(&RecoveryCodeFactory::create(&digits));
            let change = LogChange::SheetReplaced(sheet);
            self.log = write_log(&self.log, &self.devices[author], change);
            sheet
        }

        fn update(&self, author: usize) -> FamilyKeyUpdate {
            update_for(&self.log, &self.devices[author])
        }

        /// The step of a device that uses the founding key.
        fn decide(&self, device: usize, updates: &[FamilyKeyUpdate]) -> KeyStep {
            self.decide_with(&keyring(&self.devices[device]), updates)
        }

        fn decide_with(&self, keyring: &Keyring, updates: &[FamilyKeyUpdate]) -> KeyStep {
            let known = known_by(&self.log);
            let updates: Vec<_> = updates
                .iter()
                .map(|update| VerifiedKeyUpdate {
                    update_id: FamilyKeyUpdateCodec::identify(&FamilyKeyUpdateCodec::encode(
                        update,
                    )),
                    update: update.clone(),
                })
                .collect();
            KeyRotationRules::decide_key_step(&updates, &known, &recipients(&known), keyring)
        }
    }

    fn known_by(log: &DeviceLog) -> KnownDevices {
        let decisions = RemovalDecisions::default();
        KnownDevices {
            access: DeviceLogRules::decide_access(log, &decisions),
            log: log.clone(),
            decisions,
            is_saved: true,
        }
    }

    fn recipients(known: &KnownDevices) -> KeyRecipients {
        let usable = KeyWrapper::check_public_keys(&known.access);
        KeyRotationRules::choose_recipients(&known.access, &usable)
    }

    /// The update an honest device issues that knows exactly this log.
    fn update_for(log: &DeviceLog, author: &DeviceSecrets) -> FamilyKeyUpdate {
        let version = FamilyKeyUpdateFactory::count_version(log).unwrap();
        let key = SecretProvider::draw_rotated_key(AREA, version);
        let endpoint = author.public_keys().endpoint;
        FamilyKeyUpdateFactory::create(log, endpoint, &key, &recipients(&known_by(log)))
    }

    fn keyring(secrets: &DeviceSecrets) -> Keyring {
        let parameters = SecretProvider::draw_pin_parameters();
        let mut ring = KeyWrapper::assemble_keyring(
            &PinKeyDeriver::derive("1234", &parameters),
            parameters,
            &SecretProvider::draw_new_household_keys().device_keys(),
        );
        ring.device_id = id_of(secrets);
        ring.device_secrets = secrets.clone();
        ring.family_key.area_id = AREA;
        ring.family_key_author = None;
        ring
    }

    fn adopted_from(step: &KeyStep) -> Vec<DeviceId> {
        match step {
            KeyStep::Adopt(wrapped_keys) => {
                wrapped_keys.iter().map(|(author, _)| *author).collect()
            }
            KeyStep::Keep | KeyStep::Reissue => panic!("{step:?}"),
        }
    }

    #[test]
    fn the_founding_key_stays_until_somebody_leaves_or_a_sheet_counts() {
        let mut household = Household::new();
        assert_eq!(household.decide(0, &[]), KeyStep::Keep);
        let mut later_key = keyring(&household.devices[0]);
        later_key.family_key_author = Some(household.id(1));
        assert_eq!(household.decide_with(&later_key, &[]), KeyStep::Reissue);
        household.remove(0, 2);
        assert_eq!(household.decide(0, &[]), KeyStep::Reissue);
        assert_eq!(household.decide(2, &[]), KeyStep::Keep, "removed itself");

        let mut household = Household::new();
        household.replace_sheet(1);
        assert_eq!(household.decide(0, &[]), KeyStep::Reissue);
    }

    #[test]
    fn an_honest_update_fits_until_the_household_changes() {
        let mut household = Household::new();
        let update = household.update(1);
        assert_eq!(update.version, 3);
        let updates = [update];
        let step = household.decide(0, &updates);
        assert_eq!(adopted_from(&step), [household.id(1)]);
        household.replace_sheet(0);
        assert_eq!(household.decide(0, &updates), KeyStep::Reissue);
        let updates = [household.update(0)];
        household.remove(0, 2);
        assert_eq!(household.decide(0, &updates), KeyStep::Reissue);
        assert_eq!(household.decide(2, &updates), KeyStep::Keep);
    }

    #[test]
    fn a_wrong_count_or_unknown_parents_do_not_fit() {
        let mut household = Household::new();
        household.remove(0, 2);
        let right = household.update(1);
        let change = |change: &dyn Fn(&mut FamilyKeyUpdate)| {
            let mut update = right.clone();
            change(&mut update);
            household.decide(0, &[update])
        };
        assert!(matches!(change(&|_| {}), KeyStep::Adopt(_)));
        let wrong: [&dyn Fn(&mut FamilyKeyUpdate); 7] = [
            &|update| update.version += 1,
            &|update| update.version = u32::MAX,
            &|update| update.version -= 1,
            &|update| update.parents = vec![EntryId([9; 32])],
            &|update| update.parents = Vec::new(),
            &|update| update.household_anchor = EntryId([9; 32]),
            &|update| update.author = [9; 32],
        ];
        for wrong in wrong {
            assert_eq!(change(wrong), KeyStep::Reissue);
        }
    }

    #[test]
    fn an_update_of_a_removed_device_does_not_fit() {
        let mut household = Household::new();
        household.remove(0, 2);
        let mut update = household.update(1);
        update.author = household.devices[2].public_keys().endpoint;
        assert_eq!(household.decide(0, &[update]), KeyStep::Reissue);
    }

    #[test]
    fn exactly_the_active_devices_and_the_valid_sheet_are_reached() {
        let mut household = Household::new();
        household.remove(0, 2);
        household.replace_sheet(0);
        let right = household.update(1);
        let step = household.decide(0, std::slice::from_ref(&right));
        assert!(matches!(step, KeyStep::Adopt(_)));

        let mut one_less = right.clone();
        one_less.devices.pop();
        let mut one_more = right.clone();
        let wrapped = right.devices[0].1.clone();
        one_more.devices.push((household.id(2), wrapped));
        let mut without_sheet = right.clone();
        without_sheet.recovery = None;
        let mut other_sheet = right;
        other_sheet.recovery.as_mut().unwrap().0 = SheetId::from_bytes([9; 16]);
        for wrong in [one_less, one_more, without_sheet, other_sheet] {
            assert_eq!(household.decide(0, &[wrong]), KeyStep::Reissue);
        }
    }

    #[test]
    fn a_device_that_came_and_went_does_not_bring_back_an_older_key() {
        let mut household = Household::new();
        household.remove(0, 2);
        let before = household.update(1);
        let guest = SecretProvider::draw_device_secrets();
        household.log = add_to_log(
            &household.log,
            &household.devices[0],
            &guest,
            Ownership::NewPerson,
        );
        household.log = remove_from_log(&household.log, &household.devices[0], &[id_of(&guest)]);
        // The recipients are the same as before, but the guest got that key.
        assert_eq!(household.decide(0, &[before]), KeyStep::Reissue);
        let after = [household.update(1)];
        assert!(matches!(household.decide(0, &after), KeyStep::Adopt(_)));
    }

    #[test]
    fn the_best_informed_update_comes_first_then_the_smaller_device() {
        let mut household = Household::new();
        let older = household.update(0);
        // An entry that changes neither the devices nor the sheet.
        let author = &household.devices[0];
        household.log = write_log(&household.log, author, LogChange::EntriesCombined);
        let mut updates: Vec<_> = (1..3).map(|device| household.update(device)).collect();
        updates.insert(0, older.clone());
        let mut best = [household.id(1), household.id(2)];
        best.sort();
        let expected = [best[0], best[1], household.id(0)];
        assert_eq!(adopted_from(&household.decide(0, &updates)), expected);
        updates.reverse();
        assert_eq!(adopted_from(&household.decide(0, &updates)), expected);
    }

    #[test]
    fn two_updates_of_one_device_have_the_same_order_everywhere() {
        let household = Household::new();
        let mut updates = [household.update(1), household.update(1)];
        let step = household.decide(0, &updates);
        assert_eq!(adopted_from(&step), [household.id(1); 2]);
        updates.reverse();
        assert_eq!(household.decide(0, &updates), step);
    }

    #[test]
    fn nobody_issues_a_key_while_a_removal_is_disputed() {
        let mut household = Household::new();
        household.remove(0, 2);
        let update = household.update(0);
        let [phone, tablet, _] = household.devices.each_ref();
        let guest = SecretProvider::draw_device_secrets();
        let log = add_to_log(&household.log, phone, &guest, Ownership::NewPerson);
        // Both remove each other without knowing.
        let one = remove_from_log(&log, tablet, &[id_of(&guest)]);
        let two = remove_from_log(&log, &guest, &[id_of(tablet)]);
        household.log = DeviceLogMerge::add(one, two.entries.into_values());
        let access = known_by(&household.log).access;
        assert!(!KeyRotationRules::may_reissue(&access));
        assert_eq!(household.decide(0, &[update]), KeyStep::Keep);
        let mut answered = access;
        for disputed in &mut answered.disputed {
            disputed.counts = Some(true);
        }
        assert!(KeyRotationRules::may_reissue(&answered));
    }

    #[test]
    fn only_a_wrapping_for_this_device_area_and_version_counts() {
        let household = Household::new();
        let right = household.update(1);
        let own = household.id(0);
        let find =
            |update: &FamilyKeyUpdate, area_id| find_wrapped_key(update, area_id, own).cloned();
        let expected = right.devices.iter().find(|(id, _)| *id == own);
        assert_eq!(find(&right, AREA), expected.map(|(_, key)| key.clone()));
        assert_eq!(find(&right, AreaId::from_bytes([8; 16])), None);
        let mut other_version = right.clone();
        for (_, wrapped) in &mut other_version.devices {
            wrapped.version += 1;
        }
        assert_eq!(find(&other_version, AREA), None);
        let mut not_for_us = right;
        not_for_us.devices.retain(|(id, _)| *id != own);
        assert_eq!(find(&not_for_us, AREA), None);
    }

    #[test]
    fn a_key_is_in_use_only_with_the_same_version_and_secret() {
        let household = Household::new();
        let ring = keyring(&household.devices[0]);
        let mut key = ring.family_key.clone();
        assert!(KeyRotationRules::is_in_use(&key, &ring));
        key.version += 1;
        assert!(!KeyRotationRules::is_in_use(&key, &ring));
        let other = SecretProvider::draw_rotated_key(AREA, ring.family_key.version);
        assert!(!KeyRotationRules::is_in_use(&other, &ring));
    }

    #[test]
    fn unusable_recipients_are_left_out_and_named() {
        let household = Household::new();
        let mut access = known_by(&household.log).access;
        let choose = |access: &HouseholdAccess| {
            let usable = KeyWrapper::check_public_keys(access);
            let is_sheet_unusable = KeyRotationRules::is_sheet_unusable(access, &usable);
            let recipients = KeyRotationRules::choose_recipients(access, &usable);
            (recipients, is_sheet_unusable)
        };
        let (recipients, is_sheet_unusable) = choose(&access);
        assert_eq!(recipients.devices, access.devices);
        assert_eq!((recipients.sheet, is_sheet_unusable), (None, false));

        access.devices[1].public_keys.sealing = [0; 32];
        access.devices[2].state = DeviceState::Suspended;
        let mut valid_sheet = valid_sheet(4, access.devices[0].device_id);
        valid_sheet.sheet.sealing_public_key = access.devices[0].public_keys.sealing;
        access.valid_sheet = Some(valid_sheet);
        let (recipients, is_sheet_unusable) = choose(&access);
        assert_eq!(recipients.devices, access.devices[..1]);
        assert_eq!(recipients.left_out_devices, [access.devices[1].device_id]);
        assert_eq!(recipients.sheet, Some(valid_sheet.sheet));
        assert!(!is_sheet_unusable);

        valid_sheet.sheet.sealing_public_key = [0; 32];
        access.valid_sheet = Some(valid_sheet);
        let (recipients, is_sheet_unusable) = choose(&access);
        assert_eq!((recipients.sheet, is_sheet_unusable), (None, true));
    }
}
