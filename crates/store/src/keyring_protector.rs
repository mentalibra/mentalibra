//! Encrypts the keyring with the device's master key.

use keyring_core::Error;
use mentalibra_core::household::StoreProblem;
use zeroize::Zeroizing;

use crate::{encryptor::Encryptor, keys::ProtectedBlob, keystore_provider::KeystoreProvider};

/// Protects bytes so that only this device can read them.
#[derive(Debug, Clone)]
pub struct KeyringProtector {
    keystore: KeystoreProvider,
}

impl KeyringProtector {
    pub const fn new(keystore: KeystoreProvider) -> Self {
        Self { keystore }
    }

    /// Encrypts the bytes, creating the master key on first use.
    pub fn protect_bytes(&self, bytes: &[u8]) -> Result<ProtectedBlob, Error> {
        let master_key = self.keystore.fetch_or_create_master_key()?;
        Ok(Encryptor::seal_bytes(bytes, &master_key))
    }

    /// Opens what [`KeyringProtector::protect_bytes`] encrypted.
    pub fn unprotect_bytes(
        &self,
        blob: &ProtectedBlob,
    ) -> Result<Zeroizing<Vec<u8>>, StoreProblem> {
        let master_key = self.keystore.fetch_master_key()?;
        Encryptor::open_sealed_bytes(blob, &master_key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keystore_provider::test_data::{memory_keystore, no_keystore};

    #[test]
    fn protected_bytes_open_only_on_the_same_device() {
        let device = KeyringProtector::new(memory_keystore());
        let blob = device.protect_bytes(b"made-up keyring").unwrap();
        assert_eq!(
            device.unprotect_bytes(&blob).unwrap().as_slice(),
            b"made-up keyring"
        );

        let reinstalled = KeyringProtector::new(memory_keystore());
        assert_eq!(
            reinstalled.unprotect_bytes(&blob).err(),
            Some(StoreProblem::KeystoreUnavailable)
        );
        reinstalled.protect_bytes(b"").unwrap();
        assert_eq!(
            reinstalled.unprotect_bytes(&blob).err(),
            Some(StoreProblem::KeyringDamaged)
        );
    }

    #[test]
    fn nothing_is_protected_without_a_key_store() {
        assert!(
            KeyringProtector::new(no_keystore())
                .protect_bytes(b"made-up keyring")
                .is_err()
        );
    }
}
