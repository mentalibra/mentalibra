//! Saves a household that is new on this device.

use mentalibra_core::{
    device_log::{DeviceLog, RemovalDecisions},
    household::AreaDocument,
};

use crate::{
    area_store::AreaStore,
    device_log_store::DeviceLogStore,
    key_matcher::KeyMatcher,
    keyring_store::{KeyringStore, LoadedKeyring},
    keys::{DeviceKeys, Keyring},
    save_error::SaveError,
};

/// Saves everything a founded or joined household needs on this device.
#[derive(Debug, Clone)]
pub struct HouseholdStore {
    areas: AreaStore,
    device_log: DeviceLogStore,
    keyring: KeyringStore,
}

impl HouseholdStore {
    pub const fn new(areas: AreaStore, device_log: DeviceLogStore, keyring: KeyringStore) -> Self {
        Self {
            areas,
            device_log,
            keyring,
        }
    }

    /// Saves the areas and the device log first and the keyring last. If this is interrupted,
    /// there is no keyring yet, and the app correctly finds no household.
    /// A household that is already there, readable or not, is never replaced.
    pub fn persist_household(
        &self,
        pin: &str,
        keys: &DeviceKeys,
        documents: Vec<AreaDocument>,
        log: &DeviceLog,
        decisions: &RemovalDecisions,
    ) -> Result<Keyring, SaveError> {
        if !matches!(self.keyring.load_keyring(), LoadedKeyring::Missing) {
            return Err(SaveError::HouseholdExists);
        }
        let area_keys = [keys.family_key.clone(), keys.personal_key.clone()];
        let mut areas = KeyMatcher::match_keys_to_areas(documents, &area_keys);
        self.areas.save_areas(&mut areas)?;
        self.device_log.save_log(log)?;
        self.device_log.save_decisions(decisions)?;
        self.keyring.save_keyring(pin, keys)
    }
}

#[cfg(test)]
pub(crate) mod test_data {
    use mentalibra_core::{
        device_log::EntryId,
        household::{AreaDocument, HouseholdDraft, Timestamp},
        household_document_mapper::HouseholdDocumentMapper,
        household_factory::HouseholdFactory,
    };

    use crate::keys::NewHouseholdKeys;

    pub const HOUSEHOLD_NAME: &str = "Sample household";
    pub const MEMBER_NAME: &str = "Sample member";

    pub fn founding_documents(keys: &NewHouseholdKeys) -> Vec<AreaDocument> {
        let household = HouseholdFactory::create(
            &HouseholdDraft {
                household_name: HOUSEHOLD_NAME.into(),
                member_name: MEMBER_NAME.into(),
                device_name: "Test phone".into(),
            },
            &keys.ids,
            EntryId([1; 32]),
            Timestamp {
                unix_millis: 1_800_000_000_000,
            },
        );
        HouseholdDocumentMapper::write_household(keys.ids.family_area_id, &household)
    }
}

/// The stores working together on real files.
#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use mentalibra_core::{
        device_log::{LogChange, LogEntry},
        household::{StoreProblem, Timestamp},
        household_document_mapper::HouseholdDocumentMapper,
    };
    use tempfile::{TempDir, tempdir};

    use super::{
        test_data::{HOUSEHOLD_NAME, MEMBER_NAME, founding_documents},
        *,
    };
    use crate::{
        household_file_provider::HouseholdFileProvider,
        key_wrapper::{KeyWrapper, WrongPin},
        keyring_protector::KeyringProtector,
        keys::{AreaKey, NewHouseholdKeys},
        keystore_provider::{
            KeystoreProvider,
            test_data::{memory_keystore, no_keystore},
        },
        message_signer::MessageSigner,
        pin_key_deriver::PinKeyDeriver,
        secret_provider::SecretProvider,
    };

    const PIN: &str = "123456";

    struct Device {
        folder: TempDir,
        keystore: KeystoreProvider,
    }

    impl Device {
        fn new(keystore: KeystoreProvider) -> Self {
            Self {
                folder: tempdir().unwrap(),
                keystore,
            }
        }

        /// New store objects each time, as after a restart of the app.
        fn areas(&self) -> AreaStore {
            AreaStore::new(HouseholdFileProvider::new(self.folder.path()))
        }

        fn keyring(&self) -> KeyringStore {
            KeyringStore::new(
                HouseholdFileProvider::new(self.folder.path()),
                KeyringProtector::new(self.keystore.clone()),
            )
        }

        fn device_log(&self) -> DeviceLogStore {
            DeviceLogStore::new(
                HouseholdFileProvider::new(self.folder.path()),
                KeyringProtector::new(self.keystore.clone()),
            )
        }

        fn found_household(&self) -> Result<NewHouseholdKeys, SaveError> {
            let keys = SecretProvider::draw_new_household_keys();
            let documents = founding_documents(&keys);
            let keyring = HouseholdStore::new(self.areas(), self.device_log(), self.keyring())
                .persist_household(
                    PIN,
                    &keys.device_keys(),
                    documents,
                    &founding_log(&keys),
                    &RemovalDecisions::default(),
                )?;
            assert_eq!(keyring.device_id, keys.ids.device_id);
            Ok(keys)
        }

        fn unlock(&self, pin: &str) -> Result<Vec<AreaKey>, WrongPin> {
            let LoadedKeyring::Found(keyring) = self.keyring().load_keyring() else {
                panic!("the keyring was saved");
            };
            let pin_key = PinKeyDeriver::derive(pin, &keyring.pin_parameters);
            KeyWrapper::unlock_area_keys(&keyring, &pin_key)
        }
    }

    fn founding_log(keys: &NewHouseholdKeys) -> DeviceLog {
        let entry = LogEntry {
            household_anchor: None,
            author: keys.ids.device_public_keys.endpoint,
            parents: Vec::new(),
            affects_access: true,
            change: LogChange::Founded {
                device_name: "Test phone".into(),
                public_keys: keys.ids.device_public_keys,
                nonce: keys.founding_nonce,
            },
            written_at: Timestamp { unix_millis: 1 },
        };
        let entry = MessageSigner::sign_entry(&entry, &keys.device_secrets.endpoint).unwrap();
        MessageSigner::verify_log(entry.entry_id, vec![entry.signed]).unwrap()
    }

    fn all_files(folder: &Path) -> Vec<Vec<u8>> {
        let mut files = Vec::new();
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files.extend(all_files(&path));
            } else {
                files.push(fs::read(path).unwrap());
            }
        }
        files
    }

    #[test]
    fn a_damaged_area_makes_room_for_a_new_one() {
        let device = Device::new(memory_keystore());
        let keys = device.found_household().unwrap();
        let area_id = keys.ids.family_area_id;
        device.areas().set_aside(area_id).unwrap();
        let key = device.unlock(PIN).unwrap();
        let key = key.iter().find(|key| key.area_id == area_id).unwrap();
        let loaded = device.areas().load_area(key);
        assert_eq!(loaded.err(), Some(StoreProblem::AreaMissing(area_id)));
    }

    #[test]
    fn household_is_back_after_a_restart() {
        let device = Device::new(memory_keystore());
        let keys = device.found_household().unwrap();

        let unlocked = device.unlock(PIN).unwrap();
        let areas = device.areas().load_areas(&unlocked).unwrap();
        assert_eq!(
            areas.iter().map(|area| area.area_id).collect::<Vec<_>>(),
            [keys.ids.family_area_id, keys.ids.private_area_id]
        );
        let household = HouseholdDocumentMapper::read_household(&areas);
        assert_eq!(household.name, HOUSEHOLD_NAME);
        assert_eq!(device.device_log().load_log(), Ok(founding_log(&keys)));
        let decisions = device.device_log().load_decisions();
        assert_eq!(decisions, Ok(RemovalDecisions::default()));
    }

    #[test]
    fn rewritten_keyring_keeps_its_keys_and_the_change() {
        let device = Device::new(memory_keystore());
        device.found_household().unwrap();
        let before = device.unlock(PIN).unwrap();
        let LoadedKeyring::Found(mut keyring) = device.keyring().load_keyring() else {
            panic!("the keyring was saved");
        };
        keyring.pin_attempts.failed = 4;
        device.keyring().rewrite_keyring(&keyring).unwrap();

        let LoadedKeyring::Found(reloaded) = device.keyring().load_keyring() else {
            panic!("the keyring was rewritten");
        };
        assert_eq!(reloaded.pin_attempts.failed, 4);
        let secrets = |keys: Vec<AreaKey>| {
            keys.iter()
                .map(|key| *key.secret.expose())
                .collect::<Vec<_>>()
        };
        assert_eq!(secrets(device.unlock(PIN).unwrap()), secrets(before));
    }

    #[test]
    fn rewriting_without_the_system_key_store_fails() {
        let device = Device::new(memory_keystore());
        device.found_household().unwrap();
        let LoadedKeyring::Found(keyring) = device.keyring().load_keyring() else {
            panic!("the keyring was saved");
        };
        let without = KeyringStore::new(
            HouseholdFileProvider::new(device.folder.path()),
            KeyringProtector::new(no_keystore()),
        );
        assert!(without.rewrite_keyring(&keyring).is_err());
    }

    #[test]
    fn wrong_pin_opens_no_area_key() {
        let device = Device::new(memory_keystore());
        device.found_household().unwrap();
        assert_eq!(device.unlock("654321").err(), Some(WrongPin));
    }

    #[test]
    fn nothing_on_disk_is_readable() {
        let device = Device::new(memory_keystore());
        let keys = device.found_household().unwrap();
        let files = all_files(device.folder.path());
        assert_eq!(files.len(), 5);

        let searched: [(&str, &[u8]); 6] = [
            ("household name", HOUSEHOLD_NAME.as_bytes()),
            ("member name", MEMBER_NAME.as_bytes()),
            ("endpoint secret", keys.device_secrets.endpoint.expose()),
            ("sealing secret", keys.device_secrets.sealing.expose()),
            ("family key", keys.family_key.secret.expose()),
            ("personal key", keys.personal_key.secret.expose()),
        ];
        for (name, content) in searched {
            for file in &files {
                let found = file.windows(content.len()).any(|part| part == content);
                assert!(!found, "{name} is readable");
            }
        }
    }

    #[test]
    fn interrupted_founding_leaves_no_household() {
        // Without a key store, saving stops after the areas.
        let device = Device::new(no_keystore());
        assert!(matches!(
            device.found_household(),
            Err(SaveError::Keystore(_))
        ));
        assert_eq!(all_files(device.folder.path()).len(), 2);
        assert!(matches!(
            device.keyring().load_keyring(),
            LoadedKeyring::Missing
        ));
    }

    #[test]
    fn areas_that_cannot_be_written_stop_the_founding() {
        let device = Device::new(memory_keystore());
        // A file where the folder for areas belongs.
        fs::write(device.folder.path().join("areas"), b"").unwrap();
        assert!(matches!(device.found_household(), Err(SaveError::File(_))));
        assert!(matches!(
            device.keyring().load_keyring(),
            LoadedKeyring::Missing
        ));
    }

    #[test]
    fn unreadable_keyring_is_never_a_fresh_start() {
        let mut device = Device::new(memory_keystore());
        device.found_household().unwrap();

        let problem = |device: &Device| match device.keyring().load_keyring() {
            LoadedKeyring::Unreadable(problem) => problem,
            other => panic!("{other:?}"),
        };
        let keystore = std::mem::replace(&mut device.keystore, memory_keystore());
        assert_eq!(problem(&device), StoreProblem::KeystoreUnavailable);

        // Opens, but holds no keyring.
        device.keystore = keystore;
        let blob = KeyringProtector::new(device.keystore.clone())
            .protect_bytes(b"something else")
            .unwrap();
        let files = HouseholdFileProvider::new(device.folder.path());
        files.write_keyring_file(&blob).unwrap();
        assert_eq!(problem(&device), StoreProblem::UnknownFormat);

        fs::write(device.folder.path().join("keyring"), b"").unwrap();
        assert_eq!(problem(&device), StoreProblem::KeyringDamaged);
    }

    #[test]
    fn household_is_not_replaced_even_if_unreadable() {
        let device = Device::new(memory_keystore());
        let keys = device.found_household().unwrap();
        let path = device.folder.path().join("keyring");
        for content in [fs::read(&path).unwrap(), Vec::new()] {
            fs::write(&path, &content).unwrap();
            assert!(matches!(
                device.found_household(),
                Err(SaveError::HouseholdExists)
            ));
            assert_eq!(fs::read(&path).unwrap(), content);
            assert!(device.areas().load_area(&keys.family_key).is_ok());
        }
    }

    #[test]
    fn swapped_or_missing_area_files_are_noticed() {
        let device = Device::new(memory_keystore());
        let keys = device.found_household().unwrap();
        let (family, private) = (keys.ids.family_area_id, keys.ids.private_area_id);
        let path = |id| {
            device
                .folder
                .path()
                .join("areas")
                .join(format!("{id}.area"))
        };

        fs::copy(path(private), path(family)).unwrap();
        assert_eq!(
            device.areas().load_area(&keys.family_key).err(),
            Some(StoreProblem::AreaDamaged(family))
        );
        fs::remove_file(path(family)).unwrap();
        assert_eq!(
            device
                .areas()
                .load_areas(&[keys.personal_key, keys.family_key])
                .err(),
            Some(StoreProblem::AreaMissing(family))
        );
    }
}
