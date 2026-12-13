//! Turns the keyring into bytes and back.

use mentalibra_core::household::StoreProblem;
use zeroize::Zeroizing;

use crate::{keys::Keyring, pin_key_deriver::argon2_cost};

/// First byte of every encoded keyring. Raise it when the layout changes.
const FORMAT: u8 = 1;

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
        let Some((&FORMAT, content)) = bytes.split_first() else {
            return Err(StoreProblem::UnknownFormat);
        };
        match postcard::take_from_bytes::<Keyring>(content) {
            Ok((keyring, [])) if argon2_cost(&keyring.pin_parameters).is_some() => Ok(keyring),
            _ => Err(StoreProblem::UnknownFormat),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        key_wrapper::KeyWrapper,
        keys::{PinKey, Secret},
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
            &SecretProvider::draw_new_household_keys(),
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
