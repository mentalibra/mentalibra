//! Keeps the device log and the answers about disputed removals on this
//! device.

use std::collections::BTreeMap;

use mentalibra_core::{
    device_log::{DeviceLog, RemovalDecisions},
    device_log_codec::DeviceLogCodec,
    device_log_merge::DeviceLogMerge,
    household::StoreProblem,
};
use zeroize::Zeroizing;

use crate::{
    household_file_provider::HouseholdFileProvider, keyring_protector::KeyringProtector,
    keys::ProtectedBlob, message_signer::MessageSigner, save_error::SaveError,
};

/// Saves and loads the device log, protected like the keyring.
#[derive(Debug, Clone)]
pub struct DeviceLogStore {
    files: HouseholdFileProvider,
    protector: KeyringProtector,
}

impl DeviceLogStore {
    pub const fn new(files: HouseholdFileProvider, protector: KeyringProtector) -> Self {
        Self { files, protector }
    }

    pub fn save_log(&self, log: &DeviceLog) -> Result<(), SaveError> {
        let bytes = DeviceLogCodec::encode_log(log);
        let blob = self.protector.protect_bytes(&bytes)?;
        self.files.write_device_log_file(&blob)?;
        Ok(())
    }

    /// Checks every entry again. A log that lacks one is damaged: it could be
    /// the one that removed a device.
    pub fn load_log(&self) -> Result<DeviceLog, StoreProblem> {
        let blob = self.files.read_device_log_file()?;
        let bytes = self.unprotect(&blob)?;
        let (household_anchor, entries) =
            DeviceLogCodec::decode_log(&bytes).ok_or(StoreProblem::DeviceLogDamaged)?;
        let count = entries.len();
        let verified = entries
            .into_iter()
            .filter_map(|entry| MessageSigner::verify_entry(entry).ok());
        let empty = DeviceLog {
            household_anchor,
            entries: BTreeMap::new(),
        };
        let log = DeviceLogMerge::add(empty, verified);
        if count > 0 && log.entries.len() == count {
            Ok(log)
        } else {
            Err(StoreProblem::DeviceLogDamaged)
        }
    }

    pub fn save_decisions(&self, decisions: &RemovalDecisions) -> Result<(), SaveError> {
        let bytes = DeviceLogCodec::encode_decisions(decisions);
        let blob = self.protector.protect_bytes(&bytes)?;
        self.files.write_decisions_file(&blob)?;
        Ok(())
    }

    /// Empty if nothing was answered on this device yet.
    pub fn load_decisions(&self) -> Result<RemovalDecisions, StoreProblem> {
        let Some(blob) = self.files.read_decisions_file()? else {
            return Ok(RemovalDecisions::default());
        };
        let bytes = self.unprotect(&blob)?;
        DeviceLogCodec::decode_decisions(&bytes).ok_or(StoreProblem::DeviceLogDamaged)
    }

    fn unprotect(&self, blob: &ProtectedBlob) -> Result<Zeroizing<Vec<u8>>, StoreProblem> {
        self.protector
            .unprotect_bytes(blob)
            .map_err(|problem| match problem {
                StoreProblem::KeyringDamaged => StoreProblem::DeviceLogDamaged,
                other => other,
            })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use mentalibra_core::{
        device_log::{EntryId, LogChange, LogEntry},
        household::{DeviceId, Timestamp},
    };
    use tempfile::{TempDir, tempdir};

    use super::*;
    use crate::{
        keystore_provider::{
            KeystoreProvider,
            test_data::{memory_keystore, no_keystore},
        },
        secret_provider::SecretProvider,
    };

    fn store(folder: &TempDir, keystore: &KeystoreProvider) -> DeviceLogStore {
        DeviceLogStore::new(
            HouseholdFileProvider::new(folder.path()),
            KeyringProtector::new(keystore.clone()),
        )
    }

    /// A founding and a removal.
    fn log() -> DeviceLog {
        let secrets = SecretProvider::draw_device_secrets();
        let public_keys = secrets.public_keys();
        let mut entry = LogEntry {
            household_anchor: None,
            author: public_keys.endpoint,
            parents: Vec::new(),
            affects_access: true,
            change: LogChange::Founded {
                device_name: "Test phone".into(),
                public_keys,
                nonce: [1; 32],
            },
            written_at: Timestamp { unix_millis: 1 },
        };
        let founding = MessageSigner::sign_entry(&entry, &secrets.endpoint).unwrap();
        entry.household_anchor = Some(founding.entry_id);
        entry.parents = vec![founding.entry_id];
        entry.change = LogChange::DevicesRemoved {
            device_ids: vec![DeviceId::from_bytes([7; 16])],
        };
        let removal = MessageSigner::sign_entry(&entry, &secrets.endpoint).unwrap();
        let empty = DeviceLog {
            household_anchor: founding.entry_id,
            entries: BTreeMap::new(),
        };
        DeviceLogMerge::add(empty, [founding, removal])
    }

    #[test]
    fn log_and_answers_are_back_after_a_restart() {
        let (folder, keystore) = (tempdir().unwrap(), memory_keystore());
        let log = log();
        store(&folder, &keystore).save_log(&log).unwrap();
        assert_eq!(store(&folder, &keystore).load_log(), Ok(log));

        let none = store(&folder, &keystore).load_decisions();
        assert_eq!(none, Ok(RemovalDecisions::default()));
        let decisions = RemovalDecisions {
            decisions: BTreeMap::from([(EntryId([3; 32]), true)]),
        };
        store(&folder, &keystore)
            .save_decisions(&decisions)
            .unwrap();
        assert_eq!(store(&folder, &keystore).load_decisions(), Ok(decisions));
    }

    #[test]
    fn missing_log_is_not_damaged() {
        let (folder, keystore) = (tempdir().unwrap(), memory_keystore());
        let loaded = store(&folder, &keystore).load_log();
        assert_eq!(loaded, Err(StoreProblem::DeviceLogMissing));
    }

    #[test]
    fn log_without_all_its_entries_is_damaged() {
        let (folder, keystore) = (tempdir().unwrap(), memory_keystore());
        let store = store(&folder, &keystore);
        let log = log();
        let anchor = log.household_anchor;

        let mut altered = log.clone();
        let removal = altered.entries.values_mut().find(|e| e.entry_id != anchor);
        removal.unwrap().signed.signature[0] ^= 1;
        let mut without_founding = log.clone();
        without_founding.entries.remove(&anchor);
        let mut empty = log;
        empty.entries.clear();
        for damaged in [altered, without_founding, empty] {
            store.save_log(&damaged).unwrap();
            assert_eq!(store.load_log(), Err(StoreProblem::DeviceLogDamaged));
        }
    }

    #[test]
    fn altered_or_swapped_files_are_damaged() {
        let (folder, keystore) = (tempdir().unwrap(), memory_keystore());
        let store = store(&folder, &keystore);
        store.save_log(&log()).unwrap();
        store.save_decisions(&RemovalDecisions::default()).unwrap();
        let path = |name: &str| folder.path().join(name);
        let (log, decisions) = (path("devices"), path("decisions"));

        let content = fs::read(&log).unwrap();
        fs::copy(&decisions, &log).unwrap();
        fs::write(&decisions, &content).unwrap();
        assert_eq!(store.load_log(), Err(StoreProblem::DeviceLogDamaged));
        assert_eq!(store.load_decisions(), Err(StoreProblem::DeviceLogDamaged));

        for damaged in [&content[..content.len() - 1], &[]] {
            fs::write(&log, damaged).unwrap();
            assert_eq!(store.load_log(), Err(StoreProblem::DeviceLogDamaged));
        }
        fs::remove_file(&log).unwrap();
        fs::create_dir(&log).unwrap();
        assert_eq!(store.load_log(), Err(StoreProblem::DeviceLogDamaged));
    }

    #[test]
    fn nothing_on_disk_is_readable() {
        let (folder, keystore) = (tempdir().unwrap(), memory_keystore());
        store(&folder, &keystore).save_log(&log()).unwrap();
        let file = fs::read(folder.path().join("devices")).unwrap();
        let name = b"Test phone";
        assert!(!file.windows(name.len()).any(|part| part == name));
    }

    #[test]
    fn without_the_system_key_store_nothing_is_saved_or_read() {
        let (folder, keystore) = (tempdir().unwrap(), memory_keystore());
        store(&folder, &keystore).save_log(&log()).unwrap();
        let without = store(&folder, &no_keystore());
        assert!(without.save_log(&log()).is_err());
        assert!(
            without
                .save_decisions(&RemovalDecisions::default())
                .is_err()
        );
        assert_eq!(without.load_log(), Err(StoreProblem::KeystoreUnavailable));
    }
}
