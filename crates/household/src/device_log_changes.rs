//! The one way for every change to the device log, from this device or another
//! one.

use mentalibra_core::{
    device_log::{
        DeviceLog, HouseholdAccess, LogChange, RemovalDecisions, SignedEntry, VerifiedEntry,
    },
    device_log_merge::DeviceLogMerge,
    device_log_rules::DeviceLogRules,
    disputed_removals::DisputedRemovals,
    household::DeviceId,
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

    /// Whether this device may write the change now. That can be over by the
    /// time it is written.
    ///
    /// # Panics
    /// If no household is held yet.
    pub fn check(&self, change: &LogChange) -> Result<(), LogProblem> {
        let access = self.session.read_known_devices().access;
        let device_id = self.session.read_locked_keyring().device_id;
        if is_possible(&access, device_id, change) {
            Ok(())
        } else {
            Err(LogProblem::Unavailable)
        }
    }

    /// Writes one entry for each change, all or none. They count once they
    /// are saved.
    ///
    /// # Panics
    /// If no household is held yet.
    pub fn write(&self, changes: Vec<LogChange>) -> Result<(), LogProblem> {
        let _saving = self.session.wait_for_saving();
        let known = self.session.read_known_devices();
        let KnownDevices {
            log,
            decisions,
            access,
            ..
        } = known.clone();
        let keyring = self.session.read_locked_keyring();
        let all_possible = changes
            .iter()
            .all(|change| is_possible(&access, keyring.device_id, change));
        if !all_possible {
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
        let is_saved = match self.save(&log) {
            Ok(is_saved) => is_saved,
            Err(error) => {
                // Nobody knows what the file holds now. The next sync writes
                // what counts here, so that a restart changes nothing.
                self.session.install_known_devices(KnownDevices {
                    is_saved: false,
                    ..known
                });
                return Err(error.into());
            }
        };
        self.session.install_known_devices(KnownDevices {
            log,
            decisions,
            access,
            is_saved,
        });
        Ok(())
    }

    /// A write can fail after the file was replaced. The entries count after a
    /// restart then, so they count now as well. Returns whether the log is
    /// safe on the disk; if not, it is saved again with the next change.
    fn save(&self, log: &DeviceLog) -> Result<bool, SaveError> {
        match self.store.save_log(log) {
            Ok(()) => Ok(true),
            Err(_) if self.store.load_log().as_ref() == Ok(log) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Adds what another device sent, as far as it is valid. Whatever it says
    /// counts at once, even if it cannot be saved. Saves also what could not
    /// be saved earlier.
    ///
    /// # Panics
    /// If no household is held yet.
    pub fn receive(&self, entries: Vec<SignedEntry>) -> Result<(), SaveError> {
        // Slow with many entries, so nobody waits for it.
        let verified: Vec<VerifiedEntry> = entries
            .into_iter()
            .filter_map(|entry| MessageSigner::verify_entry(entry).ok())
            .collect();
        let _saving = self.session.wait_for_saving();
        let known = self.session.read_known_devices();
        let count = known.log.entries.len();
        let log = DeviceLogMerge::add(known.log, verified);
        if log.entries.len() == count && known.is_saved {
            return Ok(());
        }
        let access = DeviceLogRules::decide_access(&log, &known.decisions);
        let saved = self.store.save_log(&log);
        self.session.install_known_devices(KnownDevices {
            log,
            decisions: known.decisions,
            access,
            is_saved: saved.is_ok(),
        });
        saved
    }

    /// Takes the answers of the person about disputed removals. Answers about
    /// anything else are dropped. They count once they are saved.
    ///
    /// # Panics
    /// If no household is held yet.
    pub fn save_decisions(&self, answers: &RemovalDecisions) -> Result<(), SaveError> {
        let _saving = self.session.wait_for_saving();
        let mut known = self.session.read_known_devices();
        known.decisions = DisputedRemovals::decide(known.decisions, answers, &known.access);
        known.access = DeviceLogRules::decide_access(&known.log, &known.decisions);
        self.store.save_decisions(&known.decisions)?;
        self.session.install_known_devices(known);
        Ok(())
    }
}

fn is_possible(access: &HouseholdAccess, own_id: DeviceId, change: &LogChange) -> bool {
    DeviceLogRules::check_change(access, own_id, change).is_ok() && has_usable_key(change)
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
    use mentalibra_store::{keys::DeviceSecrets, secret_provider::SecretProvider};

    use super::*;
    use crate::setup_interactors::test_data::*;

    fn founded() -> (TestDevice, Session, DeviceLogChanges) {
        let device = TestDevice::new();
        let session = Session::default();
        device
            .launch_app(&session)
            .create_household(&draft(), PIN)
            .unwrap();
        let changes = device.log_changes(&session);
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

    /// The folder can be written to but not read, so making the new name safe
    /// fails after the file was replaced. Does nothing special as root.
    #[cfg(unix)]
    #[test]
    fn a_change_that_was_saved_despite_an_error_counts() {
        use std::os::unix::fs::PermissionsExt;

        let (device, session, changes) = founded();
        let folder = device.folder.path();
        let secrets = SecretProvider::draw_device_secrets();
        let addition = adding(&session, &secrets, secrets.public_keys().sealing);
        let readable = fs::metadata(folder).unwrap().permissions();
        fs::set_permissions(folder, fs::Permissions::from_mode(0o300)).unwrap();
        let is_root = fs::read_dir(folder).is_ok();
        let written = changes.write(vec![addition]);
        fs::set_permissions(folder, readable).unwrap();
        assert!(written.is_ok(), "{written:?}");
        let known = session.read_known_devices();
        assert_eq!(known.is_saved, is_root);
        assert_eq!(known.access.devices.len(), 2);
        assert_eq!(known_after_a_restart(&device).access, known.access);

        changes.receive(Vec::new()).unwrap();
        assert!(session.read_known_devices().is_saved, "saved again");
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
        changes.check(&good).unwrap();
        for bad in [&weak_key, &itself] {
            let checked = changes.check(bad);
            assert!(matches!(checked, Err(LogProblem::Unavailable)));
        }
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
        let known = session.read_known_devices();
        assert_eq!((&known.log, &known.access), (&before.log, &before.access));

        fs::remove_dir(&file).unwrap();
        changes.receive(Vec::new()).unwrap();
        assert_eq!(known_after_a_restart(&device), before, "written again");
        changes.write(vec![addition]).unwrap();
        assert_eq!(known_after_a_restart(&device), session.read_known_devices());
    }

    /// What another device of the household would send. The other one knows
    /// more than this one: it added a device.
    fn sent_by_another(device: &TestDevice, session: &Session) -> (Session, Vec<SignedEntry>) {
        let other = Session::default();
        let mut app = device.launch_app(&other);
        app.start();
        app.unlock_app(PIN).unwrap();
        let elsewhere = TestDevice::new();
        let store = elsewhere.log_changes(&other);
        let secrets = SecretProvider::draw_device_secrets();
        let addition = adding(session, &secrets, secrets.public_keys().sealing);
        store.write(vec![addition]).unwrap();
        let entries = other.read_known_devices().log.entries.into_values();
        let entries = entries.map(|entry| entry.signed).collect();
        (other, entries)
    }

    #[test]
    fn received_entries_count_and_are_saved() {
        let (device, session, changes) = founded();
        let (other, entries) = sent_by_another(&device, &session);
        let mut altered = entries.clone();
        for entry in &mut altered {
            entry.signature[0] ^= 1;
        }
        let before = session.read_known_devices();
        changes.receive(altered.clone()).unwrap();
        assert_eq!(session.read_known_devices(), before);

        changes.receive([altered, entries].concat()).unwrap();
        assert_eq!(session.read_known_devices(), other.read_known_devices());
        assert_eq!(known_after_a_restart(&device), other.read_known_devices());
    }

    #[test]
    fn received_entries_count_even_if_they_cannot_be_saved() {
        let (device, session, changes) = founded();
        let (other, entries) = sent_by_another(&device, &session);
        let file = device.folder.path().join("devices");
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        assert!(changes.receive(entries).is_err());
        let known = session.read_known_devices();
        assert_eq!(known.access, other.read_known_devices().access);
        assert!(!known.is_saved);
        assert!(changes.receive(Vec::new()).is_err(), "still not");

        fs::remove_dir(&file).unwrap();
        changes.receive(Vec::new()).unwrap();
        assert!(session.read_known_devices().is_saved);
        assert_eq!(known_after_a_restart(&device), other.read_known_devices());
    }

    /// A household in which two other devices removed each other.
    fn disputed(session: &Session, changes: &DeviceLogChanges) {
        let phone = session.read_locked_keyring().device_secrets;
        let [tablet, laptop] = [(); 2].map(|()| SecretProvider::draw_device_secrets());
        let log = session.read_known_devices().log;
        let log = add_to_log(&log, &phone, &tablet, Ownership::NewPerson);
        let log = add_to_log(&log, &phone, &laptop, Ownership::NewPerson);
        for (author, target) in [(&tablet, &laptop), (&laptop, &tablet)] {
            let log = remove_from_log(&log, author, &[id_of(target)]);
            let entries = log.entries.into_values().map(|entry| entry.signed);
            changes.receive(entries.collect()).unwrap();
        }
    }

    #[test]
    fn an_answer_counts_once_it_is_saved() {
        let (device, session, changes) = founded();
        disputed(&session, &changes);
        let before = session.read_known_devices();
        assert_eq!(before.access.disputed.len(), 2);
        let disputed = before.access.disputed.iter();
        let mut answers = RemovalDecisions {
            decisions: disputed.map(|removal| (removal.entry_id, false)).collect(),
        };
        let expected = answers.clone();
        // Not disputed, so there is nothing to decide.
        let founding = before.log.household_anchor;
        answers.decisions.insert(founding, true);
        let file = device.folder.path().join("decisions");
        let _ = fs::remove_file(&file);
        fs::create_dir(&file).unwrap();
        assert!(changes.save_decisions(&answers).is_err());
        assert_eq!(session.read_known_devices(), before);

        fs::remove_dir(&file).unwrap();
        changes.save_decisions(&answers).unwrap();
        let known = session.read_known_devices();
        assert_eq!(known.decisions, expected);
        let mut devices = known.access.devices.iter();
        assert!(devices.all(|device| device.state == DeviceState::Active));
        assert_eq!(known_after_a_restart(&device), known);
    }

    #[test]
    fn nothing_is_written_if_nothing_is_new() {
        let (device, session, changes) = founded();
        let entries = session.read_known_devices().log.entries.into_values();
        let entries = entries.map(|entry| entry.signed).collect();
        fs::remove_file(device.folder.path().join("devices")).unwrap();
        changes.receive(entries).unwrap();
        assert!(!device.folder.path().join("devices").exists());
    }
}
