//! What this device remembers of its backups. Nobody else needs to know, so it
//! never syncs and only this device can read it.

use std::sync::{Arc, Mutex, PoisonError};

use crate::{
    backup::BackupSettings, household_file_provider::HouseholdFileProvider,
    keyring_protector::KeyringProtector, keystore_provider::KeystoreProvider,
    save_error::SaveError, secret_provider::SecretProvider,
};

/// First byte of the encoded settings. Raise it when the layout changes.
const FORMAT: u8 = 2;
/// It ends before the three values about the private area.
const FORMAT_WITHOUT_PRIVATE_AREA: u8 = 1;

/// Keeps [`BackupSettings`] encrypted with the device's master key. Clones
/// change the same settings one after another.
#[derive(Debug, Clone)]
pub struct BackupSettingsStore {
    files: HouseholdFileProvider,
    protector: KeyringProtector,
    changing: Arc<Mutex<()>>,
}

impl BackupSettingsStore {
    pub fn new(files: HouseholdFileProvider, keystore: KeystoreProvider) -> Self {
        Self {
            files,
            protector: KeyringProtector::new(keystore),
            changing: Arc::default(),
        }
    }

    /// Settings without a folder if there are none yet, or they cannot be
    /// read any more. Then the person chooses the folder again.
    pub fn load_settings(&self) -> BackupSettings {
        self.read().unwrap_or_else(|| BackupSettings {
            label: SecretProvider::draw_backup_label(),
            folder: None,
            last_backup: None,
            last_failure: None,
            former_sheets: Vec::new(),
            written_files: Vec::new(),
            notice_dismissed_at: None,
            personal_key: None,
            last_personal_sheet: None,
            last_private_file: None,
        })
    }

    /// Saves what `change` makes of the settings.
    pub fn change_settings(
        &self,
        change: impl FnOnce(&mut BackupSettings),
    ) -> Result<BackupSettings, SaveError> {
        let _changing = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        let mut settings = self.load_settings();
        change(&mut settings);
        let bytes =
            postcard::to_extend(&settings, vec![FORMAT]).expect("settings always have a byte form");
        let blob = self.protector.protect_bytes(&bytes)?;
        self.files.write_backups_file(&blob)?;
        Ok(settings)
    }

    fn read(&self) -> Option<BackupSettings> {
        let blob = self.files.read_backups_file()?;
        let bytes = self.protector.unprotect_bytes(&blob).ok()?;
        let bytes = match bytes.split_first()? {
            (&FORMAT, bytes) => bytes.to_vec(),
            // None of the three is there yet.
            (&FORMAT_WITHOUT_PRIVATE_AREA, bytes) => [bytes, &[0, 0, 0]].concat(),
            _ => return None,
        };
        match postcard::take_from_bytes(&bytes) {
            Ok((settings, [])) => Some(settings),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use mentalibra_core::household::{SheetId, Timestamp};
    use tempfile::{TempDir, tempdir};

    use super::*;
    use crate::{
        backup::{
            BackupFailure, BackupFolder, BackupProblem, BackupRecord, FormerSheet, WrittenFile,
        },
        keystore_provider::test_data::memory_keystore,
    };

    const NOW: Timestamp = Timestamp { unix_millis: 5 };

    fn store(folder: &TempDir, keystore: &KeystoreProvider) -> BackupSettingsStore {
        BackupSettingsStore::new(HouseholdFileProvider::new(folder.path()), keystore.clone())
    }

    #[test]
    fn settings_are_back_after_a_restart() {
        let (folder, keystore) = (tempdir().unwrap(), memory_keystore());
        let saved = store(&folder, &keystore)
            .change_settings(|settings| {
                settings.folder = Some(BackupFolder {
                    location: "D:\\Backups".into(),
                    display_name: "Backups".into(),
                });
                settings.last_backup = Some(BackupRecord {
                    saved_at: NOW,
                    fingerprint: [1; 32],
                    sheet_id: SheetId::from_bytes([2; 16]),
                });
                settings.last_failure = Some(BackupFailure {
                    problem: BackupProblem::NoSpace,
                    failed_at: NOW,
                    sheet_id: Some(SheetId::from_bytes([2; 16])),
                });
                settings.former_sheets = vec![FormerSheet {
                    sheet_id: SheetId::from_bytes([3; 16]),
                    replaced_at: NOW,
                }];
                settings.written_files = vec![WrittenFile {
                    digest: [4; 32],
                    sheet_id: SheetId::from_bytes([2; 16]),
                }];
            })
            .unwrap();
        assert_eq!(saved.label.len(), 8);
        assert_eq!(store(&folder, &keystore).load_settings(), saved);

        let changed = store(&folder, &keystore)
            .change_settings(|settings| settings.notice_dismissed_at = Some(NOW))
            .unwrap();
        assert_eq!(
            changed,
            BackupSettings {
                notice_dismissed_at: Some(NOW),
                ..saved
            }
        );
        let file = fs::read(folder.path().join("backups")).unwrap();
        assert!(!file.windows(7).any(|part| part == b"Backups"));
    }

    #[test]
    fn whatever_cannot_be_read_counts_as_not_set_up() {
        let (folder, keystore) = (tempdir().unwrap(), memory_keystore());
        let store = store(&folder, &keystore);
        let empty = store.load_settings();
        assert_eq!((empty.folder, empty.last_backup), (None, None));
        assert_ne!(empty.label, store.load_settings().label, "drawn at random");

        let saved = store.change_settings(|_| {}).unwrap();
        assert_eq!(store.load_settings(), saved);
        let protector = KeyringProtector::new(keystore);
        for content in [vec![], vec![FORMAT], vec![FORMAT + 1, 0, 0, 0, 0, 0, 0]] {
            let blob = protector.protect_bytes(&content).unwrap();
            store.files.write_backups_file(&blob).unwrap();
            assert_ne!(store.load_settings().label, saved.label);
        }
        let bytes = postcard::to_extend(&saved, vec![FORMAT]).unwrap();
        let blob = protector
            .protect_bytes(&[&bytes[..], &[0]].concat())
            .unwrap();
        store.files.write_backups_file(&blob).unwrap();
        assert_ne!(store.load_settings().label, saved.label, "too long");
    }

    /// Before the private area was backed up, three values were missing at the
    /// end.
    #[test]
    fn earlier_settings_go_on() {
        let (folder, keystore) = (tempdir().unwrap(), memory_keystore());
        let store = store(&folder, &keystore);
        let saved = store
            .change_settings(|settings| settings.notice_dismissed_at = Some(NOW))
            .unwrap();
        let mut bytes = postcard::to_extend(&saved, vec![1]).unwrap();
        bytes.truncate(bytes.len() - 3);
        let blob = KeyringProtector::new(keystore)
            .protect_bytes(&bytes)
            .unwrap();
        store.files.write_backups_file(&blob).unwrap();
        assert_eq!(store.load_settings(), saved);
    }
}
