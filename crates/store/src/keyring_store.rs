//! Keeps the keyring on this device.

use mentalibra_core::household::StoreProblem;

use crate::{
    household_file_provider::{HouseholdFileProvider, KeyringFile},
    key_wrapper::KeyWrapper,
    keyring_codec::KeyringCodec,
    keyring_protector::KeyringProtector,
    keys::{Keyring, NewHouseholdKeys},
    pin_key_deriver::PinKeyDeriver,
    save_error::SaveError,
    secret_provider::SecretProvider,
};

/// The keyring of this device, if it has one.
#[derive(Debug)]
#[expect(clippy::large_enum_variant, reason = "loaded once per start")]
pub enum LoadedKeyring {
    Found(Keyring),
    /// No household was founded or joined on this device yet.
    Missing,
    Unreadable(StoreProblem),
}

/// Saves and loads the keyring.
#[derive(Debug, Clone)]
pub struct KeyringStore {
    files: HouseholdFileProvider,
    protector: KeyringProtector,
}

impl KeyringStore {
    pub const fn new(files: HouseholdFileProvider, protector: KeyringProtector) -> Self {
        Self { files, protector }
    }

    /// Creates the keyring of a new household and saves it.
    pub fn save_keyring(&self, pin: &str, keys: &NewHouseholdKeys) -> Result<Keyring, SaveError> {
        let parameters = SecretProvider::draw_pin_parameters();
        let pin_key = PinKeyDeriver::derive_pin_key(pin, &parameters);
        let keyring = KeyWrapper::assemble_keyring(&pin_key, parameters, keys);
        self.rewrite_keyring(&keyring)?;
        Ok(keyring)
    }

    /// Saves a changed keyring in place of the old one. Asks for no PIN: the
    /// personal key in it stays wrapped as it is.
    pub fn rewrite_keyring(&self, keyring: &Keyring) -> Result<(), SaveError> {
        let bytes = KeyringCodec::encode_keyring(keyring);
        let blob = self.protector.protect_bytes(&bytes)?;
        self.files.write_keyring_file(&blob)?;
        Ok(())
    }

    /// The saved keyring. The personal key in it still needs the app PIN.
    pub fn load_keyring(&self) -> LoadedKeyring {
        let blob = match self.files.read_keyring_file() {
            KeyringFile::Found(blob) => blob,
            KeyringFile::Missing => return LoadedKeyring::Missing,
            KeyringFile::Unreadable(problem) => return LoadedKeyring::Unreadable(problem),
        };
        let keyring = self
            .protector
            .unprotect_bytes(&blob)
            .and_then(|bytes| KeyringCodec::decode_keyring(&bytes));
        match keyring {
            Ok(keyring) => LoadedKeyring::Found(keyring),
            Err(problem) => LoadedKeyring::Unreadable(problem),
        }
    }
}
