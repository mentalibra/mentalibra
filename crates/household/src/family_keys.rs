//! Changes to the family keys held by one device.

use mentalibra_core::household::DeviceId;
use mentalibra_store::keys::{AreaKey, Keyring};

pub struct FamilyKeys;

impl FamilyKeys {
    pub fn add(mut keyring: Keyring, key: AreaKey, author: DeviceId) -> Keyring {
        keyring.pending_family_key = Some((key, author));
        keyring
    }

    pub fn only_keep_newest(mut keyring: Keyring) -> Keyring {
        if let Some((key, author)) = keyring.pending_family_key.take() {
            keyring.family_key = key;
            keyring.family_key_author = Some(author);
        }
        keyring
    }
}
