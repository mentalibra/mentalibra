//! The one way for every change this device makes to the device log.

use mentalibra_core::{
    device_log::{LogChange, VerifiedEntry},
    device_log_merge::DeviceLogMerge,
    device_log_rules::DeviceLogRules,
};
use mentalibra_store::{
    device_log_store::DeviceLogStore, key_wrapper::KeyWrapper, message_signer::MessageSigner,
    save_error::SaveError,
};

use crate::{
    clock_provider::ClockProvider,
    log_entry_factory::LogEntryFactory,
    session::{KnownDevices, Session},
};

/// Why the log stayed as it was.
#[derive(Debug)]
pub enum LogProblem {
    /// This device may not do that now, or a device or key in the change is
    /// not usable.
    Unavailable,
    Save(SaveError),
}

impl From<SaveError> for LogProblem {
    fn from(error: SaveError) -> Self {
        Self::Save(error)
    }
}

/// Brings changes into the device log and saves it.
#[derive(Debug, Clone)]
pub struct DeviceLogChanges {
    session: Session,
    store: DeviceLogStore,
}

impl DeviceLogChanges {
    pub const fn new(session: Session, store: DeviceLogStore) -> Self {
        Self { session, store }
    }

    /// Writes one entry for each change, all or none. They count once they
    /// are saved.
    ///
    /// # Panics
    /// If no household is held yet.
    pub fn write(&self, changes: Vec<LogChange>) -> Result<(), LogProblem> {
        let _saving = self.session.wait_for_saving();
        let KnownDevices {
            log,
            decisions,
            access,
        } = self.session.read_known_devices();
        let keyring = self.session.read_locked_keyring();
        let is_possible = changes.iter().all(|change| {
            DeviceLogRules::check_change(&access, keyring.device_id, change).is_ok()
                && has_usable_key(change)
        });
        if !is_possible {
            return Err(LogProblem::Unavailable);
        }
        let endpoint = &keyring.device_secrets.endpoint;
        let author = keyring.device_secrets.public_keys().endpoint;
        let entries = LogEntryFactory::create(&log, changes, author, ClockProvider::read_clock())
            .iter()
            .map(|entry| MessageSigner::sign_entry(entry, endpoint))
            .collect::<Result<Vec<VerifiedEntry>, _>>()
            .map_err(|_| LogProblem::Unavailable)?;
        let log = DeviceLogMerge::add(log, entries);
        let access = DeviceLogRules::decide_access(&log, &decisions);
        self.store.save_log(&log)?;
        self.session.install_known_devices(KnownDevices {
            log,
            decisions,
            access,
        });
        Ok(())
    }
}

/// Whatever is wrapped for a new device must stay secret.
fn has_usable_key(change: &LogChange) -> bool {
    match change {
        LogChange::DeviceAdded { public_keys, .. } => {
            KeyWrapper::accepts_sealing_key(&public_keys.sealing)
        }
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use mentalibra_core::{
        device_log::{DeviceState, Ownership},
        log_identifiers::LogIdentifiers,
    };
    use mentalibra_store::{
        household_file_provider::HouseholdFileProvider, keyring_protector::KeyringProtector,
        keys::DeviceSecrets, secret_provider::SecretProvider,
    };

    use super::*;
    use crate::setup_interactors::test_data::*;

    fn founded() -> (TestDevice, Session, DeviceLogChanges) {
        let device = TestDevice::new();
        let session = Session::default();
        device
            .launch_app(&session)
            .create_household(&draft(), PIN)
            .unwrap();
        let store = DeviceLogStore::new(
            HouseholdFileProvider::new(device.folder.path()),
            KeyringProtector::new(device.keystore.clone()),
        );
        let changes = DeviceLogChanges::new(session.clone(), store);
        (device, session, changes)
    }

    fn adding(session: &Session, secrets: &DeviceSecrets, sealing: [u8; 32]) -> LogChange {
        let offer = offer(session, Ownership::NewPerson);
        let mut public_keys = secrets.public_keys();
        public_keys.sealing = sealing;
        let consent = consent_with(&offer, &secrets.endpoint, sealing);
        LogEntryFactory::create_addition("Tablet", public_keys, offer.ownership, consent)
    }

    fn known_after_a_restart(device: &TestDevice) -> KnownDevices {
        let session = Session::default();
        device.launch_app(&session).start();
        session.read_known_devices()
    }

    #[test]
    fn a_written_change_counts_and_is_saved() {
        let (device, session, changes) = founded();
        let secrets = SecretProvider::draw_device_secrets();
        let keys = secrets.public_keys();
        let addition = adding(&session, &secrets, keys.sealing);
        changes.write(vec![addition.clone()]).unwrap();
        let known = session.read_known_devices();
        assert_eq!(known.log.entries.len(), 2);
        let device_id = LogIdentifiers::device_id(&keys.endpoint);
        let mut added = known.access.devices.iter();
        let added = added.find(|device| device.device_id == device_id).unwrap();
        assert_eq!(added.state, DeviceState::Active);
        assert_eq!(known_after_a_restart(&device), known);

        let again = changes.write(vec![addition]);
        assert!(matches!(again, Err(LogProblem::Unavailable)), "known");
        assert_eq!(session.read_known_devices(), known);
    }

    #[test]
    fn one_impossible_change_keeps_all_of_them_out() {
        let (device, session, changes) = founded();
        let before = session.read_known_devices();
        let (one, other) = (
            SecretProvider::draw_device_secrets(),
            SecretProvider::draw_device_secrets(),
        );
        let good = adding(&session, &one, one.public_keys().sealing);
        let weak_key = adding(&session, &other, [0; 32]);
        let mut without_consent = adding(&session, &other, other.public_keys().sealing);
        if let LogChange::DeviceAdded { consent, .. } = &mut without_consent {
            consent[0] ^= 1;
        }
        let itself = LogChange::DevicesRemoved {
            device_ids: vec![session.read_locked_keyring().device_id],
        };
        for bad in [weak_key, without_consent, itself] {
            let written = changes.write(vec![good.clone(), bad]);
            assert!(matches!(written, Err(LogProblem::Unavailable)));
        }
        assert_eq!(session.read_known_devices(), before);
        assert_eq!(known_after_a_restart(&device), before);
    }

    #[test]
    fn a_change_that_was_not_saved_does_not_count() {
        let (device, session, changes) = founded();
        let before = session.read_known_devices();
        let secrets = SecretProvider::draw_device_secrets();
        let addition = adding(&session, &secrets, secrets.public_keys().sealing);
        let file = device.folder.path().join("devices");
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        let written = changes.write(vec![addition.clone()]);
        assert!(matches!(written, Err(LogProblem::Save(_))));
        assert_eq!(session.read_known_devices(), before);

        fs::remove_dir(&file).unwrap();
        changes.write(vec![addition]).unwrap();
        assert_eq!(known_after_a_restart(&device), session.read_known_devices());
    }
}
