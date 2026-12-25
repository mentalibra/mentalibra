//! Creates the message that hands a new family key to the household.

use mentalibra_core::{
    device_log::DeviceLog, device_log_order::DeviceLogOrder, household::FamilyKeyUpdate,
};
use mentalibra_store::{key_wrapper::KeyWrapper, keys::AreaKey};

use crate::key_rotation_rules::KeyRecipients;

#[derive(Debug)]
pub struct FamilyKeyUpdateFactory;

impl FamilyKeyUpdateFactory {
    /// Wraps the key for exactly these recipients. `author` is the endpoint
    /// key of this device, which knows the whole `log`.
    pub fn create(
        log: &DeviceLog,
        author: [u8; 32],
        key: &AreaKey,
        recipients: &KeyRecipients,
    ) -> FamilyKeyUpdate {
        let devices = recipients.devices.iter().filter_map(|device| {
            let wrapped = KeyWrapper::wrap_rotated_key(key, &device.public_keys.sealing)?;
            Some((device.device_id, wrapped))
        });
        let recovery = recipients.sheet.as_ref().and_then(|sheet| {
            let wrapped = KeyWrapper::wrap_for_recovery_sheet(key, sheet)?;
            Some((sheet.sheet_id, wrapped))
        });
        FamilyKeyUpdate {
            household_anchor: log.household_anchor,
            author,
            parents: DeviceLogOrder::find_last(log),
            version: key.version,
            devices: devices.collect(),
            recovery,
        }
    }

    /// The version of a key issued now: how many entries this device knows.
    /// `None` if there are more than anybody can count.
    pub fn count_version(log: &DeviceLog) -> Option<u32> {
        log.entries.len().try_into().ok()
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        device_log::{LogChange, RemovalDecisions},
        device_log_rules::DeviceLogRules,
        household::AreaId,
    };
    use mentalibra_store::secret_provider::SecretProvider;

    use super::*;
    use crate::{
        key_rotation_rules::KeyRotationRules, recovery_code_factory::RecoveryCodeFactory,
        setup_interactors::test_data::*,
    };

    #[test]
    fn every_recipient_gets_the_same_key() {
        let (phone, log) = founding_log();
        let code = RecoveryCodeFactory::create(&SecretProvider::draw_recovery_digits());
        let sheet = KeyWrapper::create_sheet(&code);
        let log = write_log(&log, &phone, LogChange::SheetReplaced(sheet));
        let access = DeviceLogRules::decide_access(&log, &RemovalDecisions::default());
        let usable = KeyWrapper::check_public_keys(&access);
        let recipients = KeyRotationRules::choose_recipients(&access, &usable);
        let version = FamilyKeyUpdateFactory::count_version(&log).unwrap();
        assert_eq!(version, 2);
        let key = SecretProvider::draw_rotated_key(AreaId::from_bytes([7; 16]), version);
        let author = phone.public_keys().endpoint;

        let update = FamilyKeyUpdateFactory::create(&log, author, &key, &recipients);
        assert_eq!(update.household_anchor, log.household_anchor);
        assert_eq!((update.author, update.version), (author, version));
        assert_eq!(update.parents, DeviceLogOrder::find_last(&log));
        let (sheet_id, wrapped) = update.recovery.unwrap();
        assert_eq!(sheet_id, sheet.sheet_id);
        let opened = KeyWrapper::unwrap_with_recovery_code(&code, &sheet, &wrapped).unwrap();
        assert_eq!(opened.secret.expose(), key.secret.expose());
        let (opened, by) =
            KeyWrapper::unwrap_first_usable(&update.devices, &phone.sealing).unwrap();
        assert_eq!(by, id_of(&phone));
        assert_eq!(opened.secret.expose(), key.secret.expose());
    }
}
