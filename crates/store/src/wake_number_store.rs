//! Which numbers of wake endpoints this device has seen. In the household
//! somebody could turn them back, so they never sync.

use mentalibra_core::wake_endpoint_rules::WakeNumbers;

use crate::{
    household_file_provider::HouseholdFileProvider, keyring_protector::KeyringProtector,
    keystore_provider::KeystoreProvider, save_error::SaveError,
};

/// First byte of the encoded record. Raise it when the layout changes.
const FORMAT: u8 = 1;

/// Keeps [`WakeNumbers`] encrypted with the device's master key and replaces
/// the file whole.
#[derive(Debug, Clone)]
pub struct WakeNumberStore {
    files: HouseholdFileProvider,
    protector: KeyringProtector,
}

impl WakeNumberStore {
    pub fn new(files: HouseholdFileProvider, keystore: KeystoreProvider) -> Self {
        Self {
            files,
            protector: KeyringProtector::new(keystore),
        }
    }

    /// Empty if nothing was recorded yet, or the record cannot be read any
    /// more, for example after the app was installed again.
    pub fn load(&self) -> WakeNumbers {
        self.find_saved().unwrap_or_default()
    }

    pub fn save(&self, numbers: &WakeNumbers) -> Result<(), SaveError> {
        let bytes =
            postcard::to_extend(numbers, vec![FORMAT]).expect("a record always has a byte form");
        let blob = self.protector.protect_bytes(&bytes)?;
        self.files.write_wake_numbers_file(&blob)?;
        Ok(())
    }

    fn find_saved(&self) -> Option<WakeNumbers> {
        let blob = self.files.read_wake_numbers_file()?;
        let bytes = self.protector.unprotect_bytes(&blob).ok()?;
        let content = bytes.strip_prefix(&[FORMAT])?;
        match postcard::take_from_bytes(content) {
            Ok((numbers, [])) => Some(numbers),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use mentalibra_core::household::DeviceId;
    use tempfile::tempdir;

    use super::*;
    use crate::keystore_provider::test_data::memory_keystore;

    #[test]
    fn a_record_opens_only_on_the_same_device() {
        let folder = tempdir().unwrap();
        let files = || HouseholdFileProvider::new(folder.path());
        let store = WakeNumberStore::new(files(), memory_keystore());
        assert_eq!(store.load(), WakeNumbers::new());
        let numbers = WakeNumbers::from([(DeviceId::from_bytes([3; 16]), 7)]);
        store.save(&numbers).unwrap();
        assert_eq!(store.load(), numbers);
        let on_disk = fs::read(folder.path().join("wake")).unwrap();
        assert!(!on_disk.windows(16).any(|window| window == [3; 16]));
        let reinstalled = WakeNumberStore::new(files(), memory_keystore());
        assert_eq!(reinstalled.load(), WakeNumbers::new());
    }

    #[test]
    fn another_layout_counts_as_nothing() {
        let folder = tempdir().unwrap();
        let store =
            WakeNumberStore::new(HouseholdFileProvider::new(folder.path()), memory_keystore());
        for bytes in [&[FORMAT + 1, 0][..], &[FORMAT, 0, 0], &[]] {
            let blob = store.protector.protect_bytes(bytes).unwrap();
            store.files.write_wake_numbers_file(&blob).unwrap();
            assert_eq!(store.find_saved(), None, "{bytes:?}");
        }
    }
}
