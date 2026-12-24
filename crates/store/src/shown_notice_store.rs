//! What "Today" has already shown on this device. Nobody else needs to know,
//! so it never syncs and only this device can read it.

use mentalibra_core::household::{DeviceId, SheetId};
use serde::{Deserialize, Serialize};

use crate::{
    household_file_provider::HouseholdFileProvider, keyring_protector::KeyringProtector,
    keystore_provider::KeystoreProvider, save_error::SaveError,
};

/// First byte of the encoded record. Raise it when the layout changes.
const FORMAT: u8 = 2;

/// Notices this device has shown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShownNotices {
    /// Devices whose joining with a recovery sheet was shown.
    pub sheet_joins: Vec<DeviceId>,
    /// Devices of which it was shown that they left with another one.
    pub dropped_devices: Vec<DeviceId>,
    /// The recovery sheet that was valid when the notices were last read.
    pub sheet_id: Option<SheetId>,
}

/// Keeps [`ShownNotices`] encrypted with the device's master key and
/// replaces the file whole.
#[derive(Debug, Clone)]
pub struct ShownNoticeStore {
    files: HouseholdFileProvider,
    protector: KeyringProtector,
}

impl ShownNoticeStore {
    pub fn new(files: HouseholdFileProvider, keystore: KeystoreProvider) -> Self {
        Self {
            files,
            protector: KeyringProtector::new(keystore),
        }
    }

    /// `None` if nothing was recorded yet, or the record cannot be read any
    /// more, for example after the app was installed again.
    pub fn load_shown(&self) -> Option<ShownNotices> {
        let blob = self.files.read_notices_file()?;
        let bytes = self.protector.unprotect_bytes(&blob).ok()?;
        match bytes.split_first() {
            Some((&FORMAT, content)) => match postcard::take_from_bytes(content) {
                Ok((shown, [])) => Some(shown),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn save_shown(&self, shown: &ShownNotices) -> Result<(), SaveError> {
        let mut bytes = vec![FORMAT];
        bytes = postcard::to_extend(shown, bytes).expect("a record always has a byte form");
        let blob = self.protector.protect_bytes(&bytes)?;
        self.files.write_notices_file(&blob)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::*;
    use crate::keystore_provider::test_data::memory_keystore;

    #[test]
    fn a_record_opens_only_on_the_same_device() {
        let folder = tempdir().unwrap();
        let keystore = memory_keystore();
        let store = ShownNoticeStore::new(HouseholdFileProvider::new(folder.path()), keystore);
        assert_eq!(store.load_shown(), None);
        let shown = ShownNotices {
            sheet_joins: vec![DeviceId::from_bytes([3; 16])],
            dropped_devices: vec![DeviceId::from_bytes([5; 16])],
            sheet_id: Some(SheetId::from_bytes([4; 16])),
        };
        store.save_shown(&shown).unwrap();
        assert_eq!(store.load_shown(), Some(shown.clone()));
        let on_disk = fs::read(folder.path().join("notices")).unwrap();
        assert!(!on_disk.windows(16).any(|window| window == [3; 16]));

        let reinstalled =
            ShownNoticeStore::new(HouseholdFileProvider::new(folder.path()), memory_keystore());
        assert_eq!(reinstalled.load_shown(), None);
    }
}
