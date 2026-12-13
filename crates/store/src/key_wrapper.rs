//! Wraps area keys so that only the right PIN or device opens them.

use hkdf::Hkdf;
use mentalibra_core::household::AreaId;
use sha2::Sha256;
use x25519_dalek::{PublicKey, SharedSecret, StaticSecret};
use zeroize::Zeroizing;

use crate::{
    aead::{self, NONCE_LENGTH},
    keys::{
        AreaKey, Keyring, NewHouseholdKeys, PinKey, PinParameters, PinWrappedKey, Secret,
        WrappedKey,
    },
    secret_provider::draw_bytes,
};

const PIN_CONTEXT: &[u8] = b"mentalibra pin wrap 1";
const DEVICE_CONTEXT: &[u8] = b"mentalibra device wrap 1";

/// The app PIN does not open the personal key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WrongPin;

/// The key was wrapped for another device or altered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotForThisDevice;

/// Wraps and unwraps area keys.
#[derive(Debug)]
pub struct KeyWrapper;

impl KeyWrapper {
    /// The keyring of the founding device, with the personal key wrapped.
    pub fn assemble_keyring(
        pin_key: &PinKey,
        pin_parameters: PinParameters,
        keys: &NewHouseholdKeys,
    ) -> Keyring {
        let personal = &keys.personal_key;
        let header = header(PIN_CONTEXT, personal.area_id, personal.version);
        let (nonce, ciphertext) = aead::seal(&pin_key.0, &header, personal.secret.expose());
        Keyring {
            device_id: keys.ids.device_id,
            device_secrets: keys.device_secrets.clone(),
            family_key: keys.family_key.clone(),
            personal_key_wrapped: PinWrappedKey {
                area_id: personal.area_id,
                version: personal.version,
                nonce,
                ciphertext,
            },
            pin_parameters,
        }
    }

    /// The family key and the personal key.
    pub fn unlock_area_keys(keyring: &Keyring, pin_key: &PinKey) -> Result<Vec<AreaKey>, WrongPin> {
        let wrapped = &keyring.personal_key_wrapped;
        let header = header(PIN_CONTEXT, wrapped.area_id, wrapped.version);
        let secret = open_secret(&pin_key.0, &header, &wrapped.nonce, &wrapped.ciphertext)
            .ok_or(WrongPin)?;
        let personal_key = AreaKey {
            area_id: wrapped.area_id,
            version: wrapped.version,
            secret,
        };
        Ok(vec![keyring.family_key.clone(), personal_key])
    }

    /// Wraps the key for the device with this public sealing key.
    ///
    /// Anyone can do this: unwrapping does not prove who wrapped the key.
    pub fn wrap_for_device(key: &AreaKey, sealing_public_key: &[u8; 32]) -> WrappedKey {
        let recipient = PublicKey::from(*sealing_public_key);
        let ephemeral = StaticSecret::from(draw_bytes::<32>());
        let ephemeral_public = PublicKey::from(&ephemeral);
        let wrapping_key = derive_wrapping_key(
            &ephemeral.diffie_hellman(&recipient),
            &ephemeral_public,
            &recipient,
        );
        let header = header(DEVICE_CONTEXT, key.area_id, key.version);
        let (nonce, ciphertext) = aead::seal(&wrapping_key, &header, key.secret.expose());
        WrappedKey {
            area_id: key.area_id,
            version: key.version,
            ephemeral_public: ephemeral_public.to_bytes(),
            nonce,
            ciphertext,
        }
    }

    /// Opens a key wrapped by [`KeyWrapper::wrap_for_device`].
    pub fn unwrap_with_device(
        wrapped: &WrappedKey,
        sealing_secret: &Secret,
    ) -> Result<AreaKey, NotForThisDevice> {
        let sealing_secret = StaticSecret::from(*sealing_secret.expose());
        let ephemeral_public = PublicKey::from(wrapped.ephemeral_public);
        let wrapping_key = derive_wrapping_key(
            &sealing_secret.diffie_hellman(&ephemeral_public),
            &ephemeral_public,
            &PublicKey::from(&sealing_secret),
        );
        let header = header(DEVICE_CONTEXT, wrapped.area_id, wrapped.version);
        let secret = open_secret(&wrapping_key, &header, &wrapped.nonce, &wrapped.ciphertext)
            .ok_or(NotForThisDevice)?;
        Ok(AreaKey {
            area_id: wrapped.area_id,
            version: wrapped.version,
            secret,
        })
    }
}

/// Binds the purpose, the area and the version to a wrapped key.
fn header(context: &[u8], area_id: AreaId, version: u32) -> Vec<u8> {
    [context, &area_id.to_bytes(), &version.to_be_bytes()].concat()
}

/// The key both sides compute, bound to the two public keys involved.
fn derive_wrapping_key(
    shared: &SharedSecret,
    ephemeral_public: &PublicKey,
    recipient: &PublicKey,
) -> Secret {
    let info = [
        DEVICE_CONTEXT,
        ephemeral_public.as_bytes(),
        recipient.as_bytes(),
    ]
    .concat();
    let mut key = Zeroizing::new([0; 32]);
    Hkdf::<Sha256>::new(None, shared.as_bytes())
        .expand(&info, key.as_mut())
        .expect("32 bytes are within HKDF's limit");
    Secret::new(*key)
}

fn open_secret(
    key: &Secret,
    header: &[u8],
    nonce: &[u8; NONCE_LENGTH],
    ciphertext: &[u8],
) -> Option<Secret> {
    let plaintext = aead::open(key, header, nonce, ciphertext)?;
    Some(Secret::new(plaintext.as_slice().try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{pin_key_deriver::test_data::cheap_parameters, secret_provider::SecretProvider};

    fn pin_key() -> PinKey {
        PinKey(Secret::new(draw_bytes()))
    }

    fn keyring(pin_key: &PinKey) -> (NewHouseholdKeys, Keyring) {
        let keys = SecretProvider::draw_new_household_keys();
        let keyring = KeyWrapper::assemble_keyring(pin_key, cheap_parameters(), &keys);
        (keys, keyring)
    }

    fn assert_same_key(a: &AreaKey, b: &AreaKey) {
        assert_eq!((a.area_id, a.version), (b.area_id, b.version));
        assert_eq!(a.secret.expose(), b.secret.expose());
    }

    #[test]
    fn right_pin_opens_both_area_keys() {
        let pin_key = pin_key();
        let (keys, keyring) = keyring(&pin_key);
        assert_eq!(keyring.device_id, keys.ids.device_id);
        assert_eq!(keyring.pin_parameters, cheap_parameters());

        let unlocked = KeyWrapper::unlock_area_keys(&keyring, &pin_key).unwrap();
        assert_eq!(unlocked.len(), 2);
        assert_same_key(&unlocked[0], &keys.family_key);
        assert_same_key(&unlocked[1], &keys.personal_key);
    }

    #[test]
    fn wrong_pin_opens_nothing() {
        let (_, keyring) = keyring(&pin_key());
        assert_eq!(
            KeyWrapper::unlock_area_keys(&keyring, &pin_key()).err(),
            Some(WrongPin)
        );
    }

    #[test]
    fn every_part_of_a_pin_wrapped_key_is_protected() {
        let changes: [fn(&mut PinWrappedKey); 4] = [
            |w| w.area_id = AreaId::from_bytes([0; 16]),
            |w| w.version += 1,
            |w| w.nonce[0] ^= 1,
            |w| w.ciphertext[0] ^= 1,
        ];
        for (index, change) in changes.into_iter().enumerate() {
            let pin_key = pin_key();
            let (_, mut keyring) = keyring(&pin_key);
            change(&mut keyring.personal_key_wrapped);
            assert!(
                KeyWrapper::unlock_area_keys(&keyring, &pin_key).is_err(),
                "change {index}"
            );
        }
    }

    #[test]
    fn wrapped_personal_key_does_not_show_the_key() {
        let (keys, keyring) = keyring(&pin_key());
        let secret = keys.personal_key.secret.expose();
        assert!(
            !keyring
                .personal_key_wrapped
                .ciphertext
                .windows(8)
                .any(|part| secret.windows(8).any(|s| s == part))
        );
    }

    #[test]
    fn only_the_addressed_device_unwraps() {
        let (keys, _) = keyring(&pin_key());
        let wrapped =
            KeyWrapper::wrap_for_device(&keys.family_key, &keys.ids.device_public_keys.sealing);
        let opened =
            KeyWrapper::unwrap_with_device(&wrapped, &keys.device_secrets.sealing).unwrap();
        assert_same_key(&opened, &keys.family_key);

        let stranger = SecretProvider::draw_new_household_keys()
            .device_secrets
            .sealing;
        assert_eq!(
            KeyWrapper::unwrap_with_device(&wrapped, &stranger).err(),
            Some(NotForThisDevice)
        );
    }

    #[test]
    fn every_part_of_a_device_wrapped_key_is_protected() {
        let (keys, _) = keyring(&pin_key());
        let changes: [fn(&mut WrappedKey); 5] = [
            |w| w.area_id = AreaId::from_bytes([0; 16]),
            |w| w.version += 1,
            |w| w.ephemeral_public[0] ^= 1,
            |w| w.nonce[0] ^= 1,
            |w| w.ciphertext[0] ^= 1,
        ];
        for (index, change) in changes.into_iter().enumerate() {
            let mut wrapped =
                KeyWrapper::wrap_for_device(&keys.family_key, &keys.ids.device_public_keys.sealing);
            change(&mut wrapped);
            assert!(
                KeyWrapper::unwrap_with_device(&wrapped, &keys.device_secrets.sealing).is_err(),
                "change {index}"
            );
        }
    }

    #[test]
    fn each_wrapping_uses_a_new_key_pair() {
        let (keys, _) = keyring(&pin_key());
        let public = keys.ids.device_public_keys.sealing;
        let one = KeyWrapper::wrap_for_device(&keys.family_key, &public);
        let other = KeyWrapper::wrap_for_device(&keys.family_key, &public);
        assert_ne!(one.ephemeral_public, other.ephemeral_public);
        assert_ne!(one.ciphertext, other.ciphertext);
    }
}
