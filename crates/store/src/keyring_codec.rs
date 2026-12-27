//! Turns the keyring into bytes and back.

use mentalibra_core::household::StoreProblem;
use zeroize::Zeroizing;

use mentalibra_core::household::DeviceId;
use serde::Deserialize;

use crate::{
    keys::{
        AreaKey, DeviceSecrets, Keyring, PinAttemptRecord, PinParameters, PinWrappedKey, VaultWrap,
    },
    pin_key_deriver::argon2_cost,
};

/// First byte of every encoded keyring. Raise it when the layout changes.
const FORMAT: u8 = 5;
const FORMAT_WITHOUT_BACKGROUND: u8 = 4;
const FORMAT_WITHOUT_VAULT: u8 = 3;
const FORMAT_WITHOUT_ROTATION: u8 = 2;

/// Format 1 had no PIN attempts. Nightly builds wrote it until December 2026.
const FORMAT_WITHOUT_ATTEMPTS: u8 = 1;

/// Larger than any keyring, so that no partial copy is left in memory.
const CAPACITY: usize = 1024;

/// Encodes keyrings for storage.
#[derive(Debug)]
pub struct KeyringCodec;

impl KeyringCodec {
    /// The keyring as bytes. They contain secrets: encrypt before storing.
    pub fn encode_keyring(keyring: &Keyring) -> Zeroizing<Vec<u8>> {
        let mut bytes = Zeroizing::new(Vec::with_capacity(CAPACITY));
        bytes.push(FORMAT);
        let filled = postcard::to_extend(keyring, std::mem::take(&mut *bytes))
            .expect("a keyring always has a byte form");
        Zeroizing::new(filled)
    }

    /// Reads what [`KeyringCodec::encode_keyring`] wrote.
    pub fn decode_keyring(bytes: &[u8]) -> Result<Keyring, StoreProblem> {
        let keyring = match bytes.split_first() {
            Some((&FORMAT, content)) => decode_whole::<Keyring>(content),
            Some((&FORMAT_WITHOUT_BACKGROUND, content)) => {
                decode_whole::<KeyringBeforeBackground>(content).map(Keyring::from)
            }
            Some((&FORMAT_WITHOUT_VAULT, content)) => {
                decode_whole::<KeyringBeforeVault>(content).map(Keyring::from)
            }
            Some((&FORMAT_WITHOUT_ROTATION, content)) => {
                decode_whole::<KeyringBeforeRotation>(content).map(Keyring::from)
            }
            Some((&FORMAT_WITHOUT_ATTEMPTS, content)) => {
                decode_whole::<KeyringWithoutAttempts>(content).map(Keyring::from)
            }
            _ => None,
        };
        match keyring {
            Some(keyring) if argon2_cost(&keyring.pin_parameters).is_some() => Ok(keyring),
            _ => Err(StoreProblem::UnknownFormat),
        }
    }
}

/// `None` unless `content` is exactly one `T`.
fn decode_whole<'a, T: Deserialize<'a>>(content: &'a [u8]) -> Option<T> {
    match postcard::take_from_bytes::<T>(content) {
        Ok((value, [])) => Some(value),
        _ => None,
    }
}

/// Format 4 added the vault.
#[derive(Deserialize)]
struct KeyringBeforeBackground {
    base: KeyringBeforeVault,
    vault: Option<VaultWrap>,
    vault_attempts: PinAttemptRecord,
}

impl From<KeyringBeforeBackground> for Keyring {
    fn from(old: KeyringBeforeBackground) -> Self {
        Self {
            vault: old.vault,
            vault_attempts: old.vault_attempts,
            ..Self::from(old.base)
        }
    }
}

/// Format 3 added family key rotation.
#[derive(Deserialize)]
struct KeyringBeforeVault {
    base: KeyringBeforeRotation,
    family_key_author: Option<DeviceId>,
    pending_family_key: Option<(AreaKey, DeviceId)>,
}

impl From<KeyringBeforeVault> for Keyring {
    fn from(old: KeyringBeforeVault) -> Self {
        Self {
            family_key_author: old.family_key_author,
            pending_family_key: old.pending_family_key,
            ..Self::from(old.base)
        }
    }
}

/// Format 2 had one family key and a PIN attempt record.
#[derive(Deserialize)]
struct KeyringBeforeRotation {
    device_id: DeviceId,
    device_secrets: DeviceSecrets,
    family_key: AreaKey,
    personal_key_wrapped: PinWrappedKey,
    pin_parameters: PinParameters,
    pin_attempts: PinAttemptRecord,
}

impl From<KeyringBeforeRotation> for Keyring {
    fn from(old: KeyringBeforeRotation) -> Self {
        Self {
            device_id: old.device_id,
            device_secrets: old.device_secrets,
            family_key: old.family_key,
            personal_key_wrapped: old.personal_key_wrapped,
            pin_parameters: old.pin_parameters,
            pin_attempts: old.pin_attempts,
            family_key_author: None,
            pending_family_key: None,
            vault: None,
            vault_attempts: PinAttemptRecord::default(),
            background: None,
        }
    }
}

/// The keyring as format 1 stored it.
#[derive(Deserialize)]
struct KeyringWithoutAttempts {
    device_id: DeviceId,
    device_secrets: DeviceSecrets,
    family_key: AreaKey,
    personal_key_wrapped: PinWrappedKey,
    pin_parameters: PinParameters,
}

impl From<KeyringWithoutAttempts> for Keyring {
    fn from(old: KeyringWithoutAttempts) -> Self {
        Self {
            device_id: old.device_id,
            device_secrets: old.device_secrets,
            family_key: old.family_key,
            personal_key_wrapped: old.personal_key_wrapped,
            pin_parameters: old.pin_parameters,
            pin_attempts: PinAttemptRecord::default(),
            family_key_author: None,
            pending_family_key: None,
            vault: None,
            vault_attempts: PinAttemptRecord::default(),
            background: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::household::Timestamp;

    use super::*;
    use crate::{
        background_key_deriver::BackgroundKeyDeriver,
        key_wrapper::KeyWrapper,
        keys::{BackgroundKeys, PinAttemptRecord, PinKey, Secret},
        pin_key_deriver::test_data::cheap_parameters,
        secret_provider::{SecretProvider, draw_bytes},
    };

    fn pin_key() -> PinKey {
        PinKey(Secret::new(draw_bytes()))
    }

    fn keyring(pin_key: &PinKey) -> Keyring {
        KeyWrapper::assemble_keyring(
            pin_key,
            cheap_parameters(),
            &SecretProvider::draw_new_household_keys().device_keys(),
        )
    }

    fn assert_unknown_format(bytes: &[u8]) {
        assert_eq!(
            KeyringCodec::decode_keyring(bytes).err(),
            Some(StoreProblem::UnknownFormat),
            "{} bytes",
            bytes.len()
        );
    }

    #[test]
    fn decoded_keyring_opens_the_same_keys() {
        let pin_key = pin_key();
        let keyring = keyring(&pin_key);
        let bytes = KeyringCodec::encode_keyring(&keyring);
        assert!(bytes.len() < CAPACITY, "{}", bytes.len());

        let decoded = KeyringCodec::decode_keyring(&bytes).unwrap();
        assert_eq!(decoded.device_id, keyring.device_id);
        assert_eq!(decoded.pin_parameters, keyring.pin_parameters);
        let secrets = |k: &Keyring| {
            let keys = KeyWrapper::unlock_area_keys(k, &pin_key).unwrap();
            [
                *k.device_secrets.endpoint.expose(),
                *k.device_secrets.sealing.expose(),
                *keys[0].secret.expose(),
                *keys[1].secret.expose(),
            ]
        };
        assert_eq!(secrets(&decoded), secrets(&keyring));
    }

    #[test]
    fn truncated_or_extended_bytes_are_rejected() {
        let bytes = KeyringCodec::encode_keyring(&keyring(&pin_key()));
        for length in 0..bytes.len() {
            assert_unknown_format(&bytes[..length]);
        }
        let mut extended = bytes.to_vec();
        extended.push(0);
        assert_unknown_format(&extended);
    }

    #[test]
    fn keyring_of_format_1_is_read_without_attempts() {
        let pin_key = pin_key();
        let mut keyring = keyring(&pin_key);
        keyring.pin_attempts.failed = 3;
        let mut bytes = KeyringCodec::encode_keyring(&keyring).to_vec();
        // The PIN attempts, rotation fields and vault fields, and the missing
        // background keys occupy eight bytes.
        bytes.truncate(bytes.len() - 8);
        bytes[0] = 1;

        let decoded = KeyringCodec::decode_keyring(&bytes).unwrap();
        assert_eq!(decoded.pin_attempts, PinAttemptRecord::default());
        assert_eq!(decoded.device_id, keyring.device_id);
        assert!(KeyWrapper::unlock_personal_key(&decoded, &pin_key).is_ok());
    }

    #[test]
    fn format_2_keeps_its_pin_attempts_without_pending_keys() {
        let mut original = keyring(&pin_key());
        original.pin_attempts.failed = 3;
        let mut bytes = KeyringCodec::encode_keyring(&original).to_vec();
        bytes.truncate(bytes.len() - 6);
        bytes[0] = 2;
        let decoded = KeyringCodec::decode_keyring(&bytes).unwrap();
        assert_eq!(decoded.pin_attempts.failed, 3);
        assert!(decoded.pending_family_key.is_none());
        assert_eq!(
            decoded.family_key.secret.expose(),
            original.family_key.secret.expose()
        );
    }

    #[test]
    fn attempts_survive_encoding() {
        let mut keyring = keyring(&pin_key());
        keyring.pin_attempts = PinAttemptRecord {
            failed: 7,
            wait_until: Some(Timestamp {
                unix_millis: 1_800_000_000_000,
            }),
        };
        let bytes = KeyringCodec::encode_keyring(&keyring);
        let decoded = KeyringCodec::decode_keyring(&bytes).unwrap();
        assert_eq!(decoded.pin_attempts, keyring.pin_attempts);
    }

    #[test]
    fn format_3_loads_without_vault_fields_and_keeps_rotation() {
        let pin_key = pin_key();
        let mut original = keyring(&pin_key);
        original.family_key_author = Some(original.device_id);
        original.pending_family_key = Some((original.family_key.clone(), original.device_id));
        let mut bytes = KeyringCodec::encode_keyring(&original).to_vec();
        bytes.truncate(bytes.len() - 4);
        bytes[0] = 3;
        let decoded = KeyringCodec::decode_keyring(&bytes).unwrap();
        assert!(decoded.vault.is_none());
        assert_eq!(decoded.vault_attempts, PinAttemptRecord::default());
        assert_eq!(decoded.family_key_author, original.family_key_author);
        assert!(decoded.pending_family_key.is_some());
        assert!(KeyWrapper::unlock_personal_key(&decoded, &pin_key).is_ok());
    }

    #[test]
    fn vault_cost_and_attempts_round_trip_without_affecting_the_app_pin() {
        let pin_key = pin_key();
        let mut original = keyring(&pin_key);
        let mut wrap = KeyWrapper::wrap_vault_key(&pin_key, &SecretProvider::draw_vault_secrets());
        wrap.pin_parameters.memory_kib = u32::MAX;
        original.vault = Some(wrap.clone());
        original.vault_attempts = PinAttemptRecord {
            failed: 6,
            wait_until: Some(Timestamp { unix_millis: 42 }),
        };
        let decoded =
            KeyringCodec::decode_keyring(&KeyringCodec::encode_keyring(&original)).unwrap();
        assert_eq!(decoded.vault_attempts, original.vault_attempts);
        assert_eq!(decoded.pin_attempts, PinAttemptRecord::default());
        assert!(KeyWrapper::unlock_personal_key(&decoded, &pin_key).is_ok());
        let restored = decoded.vault.unwrap();
        assert_eq!(restored.pin_parameters, wrap.pin_parameters);
        assert_eq!(restored.wrapped.area_id, wrap.wrapped.area_id);
        assert_eq!(restored.wrapped.version, wrap.wrapped.version);
        assert_eq!(restored.wrapped.nonce, wrap.wrapped.nonce);
        assert_eq!(restored.wrapped.ciphertext, wrap.wrapped.ciphertext);
    }

    #[test]
    fn format_4_keeps_the_vault_and_has_no_background_keys_yet() {
        let mut original = keyring(&pin_key());
        original.family_key_author = Some(original.device_id);
        original.vault = Some(KeyWrapper::wrap_vault_key(
            &pin_key(),
            &SecretProvider::draw_vault_secrets(),
        ));
        original.vault_attempts.failed = 4;
        let mut bytes = KeyringCodec::encode_keyring(&original).to_vec();
        bytes.pop();
        bytes[0] = 4;
        let decoded = KeyringCodec::decode_keyring(&bytes).unwrap();
        assert!(decoded.background.is_none());
        assert_eq!(decoded.vault_attempts, original.vault_attempts);
        assert_eq!(decoded.family_key_author, original.family_key_author);
        let ciphertext = |keyring: Keyring| keyring.vault.unwrap().wrapped.ciphertext;
        assert_eq!(ciphertext(decoded), ciphertext(original));
    }

    #[test]
    fn the_fullest_keyring_fits_and_keeps_its_background_keys() {
        let pin_key = pin_key();
        let mut original = keyring(&pin_key);
        let personal = KeyWrapper::unlock_personal_key(&original, &pin_key).unwrap();
        let keys = BackgroundKeyDeriver::derive(&personal);
        original.background = Some(keys.clone());
        original.family_key_author = Some(original.device_id);
        original.pending_family_key = Some((original.family_key.clone(), original.device_id));
        original.vault = Some(KeyWrapper::wrap_vault_key(
            &pin_key,
            &SecretProvider::draw_vault_secrets(),
        ));
        let bytes = KeyringCodec::encode_keyring(&original);
        assert!(bytes.len() < CAPACITY, "{}", bytes.len());
        let decoded = KeyringCodec::decode_keyring(&bytes).unwrap();
        let decoded = decoded.background.unwrap();
        assert_eq!(decoded.area_key.area_id, keys.area_key.area_id);
        assert_eq!(decoded.area_key.version, keys.area_key.version);
        let secret = |keys: &BackgroundKeys| *keys.area_key.secret.expose();
        assert_eq!(secret(&decoded), secret(&keys));
        assert_eq!(decoded.inbox_public_key, keys.inbox_public_key);
    }

    #[test]
    fn other_format_is_rejected() {
        let mut bytes = KeyringCodec::encode_keyring(&keyring(&pin_key()));
        bytes[0] = FORMAT + 1;
        assert_unknown_format(&bytes);
    }

    #[test]
    fn impossible_pin_cost_is_rejected() {
        let mut keyring = keyring(&pin_key());
        keyring.pin_parameters.iterations = 0;
        assert_unknown_format(&KeyringCodec::encode_keyring(&keyring));
    }
}
