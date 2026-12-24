//! Wraps area keys so that only the right PIN or device opens them.

use ed25519_dalek::SigningKey;
use hkdf::Hkdf;
use mentalibra_core::household::{
    AreaId, DeviceId, Household, RecoveryCode, RecoveryWrap, SheetId, Timestamp,
};
use sha2::Sha256;
use x25519_dalek::{PublicKey, SharedSecret, StaticSecret};
use zeroize::Zeroizing;

use crate::{
    aead::{self, NONCE_LENGTH},
    keys::{
        AreaKey, DeviceKeys, Keyring, PinAttemptRecord, PinKey, PinParameters, PinWrappedKey,
        ProofKey, Secret, VaultSecrets, VaultWrap, WrappedKey,
    },
    secret_provider::draw_bytes,
};

const PIN_CONTEXT: &[u8] = b"mentalibra pin wrap 1";
const VAULT_CONTEXT: &[u8] = b"mentalibra vault wrap 1";
const DEVICE_CONTEXT: &[u8] = b"mentalibra device wrap 1";
const RECOVERY_CONTEXT: &[u8] = b"mentalibra recovery wrap 1";
const RECOVERY_SEALING_CONTEXT: &[u8] = b"mentalibra recovery sealing 1";
const PROOF_CONTEXT: &[u8] = b"mentalibra recovery proof 1";

/// The app PIN does not open the personal key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WrongPin;

/// The password does not open the vault key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WrongPassword;

/// The key was wrapped for another device or altered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotForThisDevice;

/// The code is from another recovery sheet, or the wrapped key was altered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WrongCode;

/// Whose public keys a new key can be wrapped for. Some keys give the same
/// shared secret to everybody, so wrapping for them would protect nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsablePublicKeys {
    pub devices: Vec<DeviceId>,
    pub sheet: Option<SheetId>,
}

/// Wraps and unwraps area keys.
#[derive(Debug)]
pub struct KeyWrapper;

impl KeyWrapper {
    /// The keyring of a device, with the personal key wrapped.
    pub fn assemble_keyring(
        pin_key: &PinKey,
        pin_parameters: PinParameters,
        keys: &DeviceKeys,
    ) -> Keyring {
        let personal = &keys.personal_key;
        Keyring {
            device_id: keys.device_id,
            device_secrets: keys.device_secrets.clone(),
            family_key: keys.family_key.clone(),
            personal_key_wrapped: wrap_with_pin(PIN_CONTEXT, pin_key, personal),
            pin_parameters,
            pin_attempts: PinAttemptRecord::default(),
            family_key_author: None,
            pending_family_key: None,
            vault: None,
            vault_attempts: PinAttemptRecord::default(),
        }
    }

    /// The personal key alone, for opening the private area again.
    pub fn unlock_personal_key(keyring: &Keyring, pin_key: &PinKey) -> Result<AreaKey, WrongPin> {
        open_with_pin(PIN_CONTEXT, pin_key, &keyring.personal_key_wrapped).ok_or(WrongPin)
    }

    pub fn wrap_vault_key(pin_key: &PinKey, secrets: &VaultSecrets) -> VaultWrap {
        VaultWrap {
            pin_parameters: secrets.pin_parameters.clone(),
            wrapped: wrap_with_pin(VAULT_CONTEXT, pin_key, &secrets.area_key),
        }
    }

    pub fn unlock_vault_key(pin_key: &PinKey, wrap: &VaultWrap) -> Result<AreaKey, WrongPassword> {
        open_with_pin(VAULT_CONTEXT, pin_key, &wrap.wrapped).ok_or(WrongPassword)
    }

    /// The family key and the personal key.
    pub fn unlock_area_keys(keyring: &Keyring, pin_key: &PinKey) -> Result<Vec<AreaKey>, WrongPin> {
        let personal_key = Self::unlock_personal_key(keyring, pin_key)?;
        Ok(vec![keyring.family_key.clone(), personal_key])
    }

    /// Wraps the key for the device with this public sealing key.
    ///
    /// Anyone can do this: unwrapping does not prove who wrapped the key.
    pub fn wrap_for_device(key: &AreaKey, sealing_public_key: &[u8; 32]) -> WrappedKey {
        Self::seal_for_device(key, sealing_public_key, false)
            .expect("legacy wrapping accepts all public keys")
    }

    /// Whether keys wrapped for this public key would be secret: a key of
    /// low order gives every sender the same shared secret. Any fixed scalar
    /// tells: X25519 clamps it to a multiple of the cofactor, which turns
    /// exactly the keys of low order into zero.
    pub fn accepts_sealing_key(sealing_public_key: &[u8; 32]) -> bool {
        StaticSecret::from([1; 32])
            .diffie_hellman(&PublicKey::from(*sealing_public_key))
            .was_contributory()
    }

    /// Wraps a rotated key for a valid receiving device.
    pub fn wrap_rotated_key(key: &AreaKey, sealing_public_key: &[u8; 32]) -> Option<WrappedKey> {
        Self::seal_for_device(key, sealing_public_key, true)
    }

    /// Looks at every device and the recovery sheet. Who gets a key is decided
    /// elsewhere.
    pub fn check_public_keys(household: &Household) -> UsablePublicKeys {
        UsablePublicKeys {
            devices: household
                .devices
                .iter()
                .filter(|device| is_usable(&device.public_keys.sealing))
                .map(|device| device.device_id)
                .collect(),
            sheet: household
                .recovery
                .as_ref()
                .filter(|sheet| sheet.sealing_public_key.as_ref().is_some_and(is_usable))
                .map(|sheet| sheet.sheet_id),
        }
    }

    fn seal_for_device(
        key: &AreaKey,
        sealing_public_key: &[u8; 32],
        require_contribution: bool,
    ) -> Option<WrappedKey> {
        let recipient = PublicKey::from(*sealing_public_key);
        let ephemeral = StaticSecret::from(draw_bytes::<32>());
        let ephemeral_public = PublicKey::from(&ephemeral);
        let shared = ephemeral.diffie_hellman(&recipient);
        if require_contribution && !shared.was_contributory() {
            return None;
        }
        let wrapping_key = derive_wrapping_key(&shared, &ephemeral_public, &recipient);
        let header = header(DEVICE_CONTEXT, key.area_id, key.version);
        let (nonce, ciphertext) = aead::seal(&wrapping_key, &header, key.secret.expose());
        Some(WrappedKey {
            area_id: key.area_id,
            version: key.version,
            ephemeral_public: ephemeral_public.to_bytes(),
            nonce,
            ciphertext,
        })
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

    /// The first key that opens, with the device that wrapped it. One that
    /// does not open never hides another one.
    pub fn unwrap_first_usable(
        wrapped_keys: &[(DeviceId, WrappedKey)],
        sealing_secret: &Secret,
    ) -> Option<(AreaKey, DeviceId)> {
        wrapped_keys.iter().find_map(|(author, wrapped)| {
            let key = Self::unwrap_with_device(wrapped, sealing_secret).ok()?;
            Some((key, *author))
        })
    }

    /// Wraps the key for whoever holds the recovery sheet with this code.
    pub fn wrap_with_recovery_code(
        code: &RecoveryCode,
        key: &AreaKey,
        now: Timestamp,
    ) -> RecoveryWrap {
        let sheet_id = SheetId::from_bytes(draw_bytes());
        let salt = draw_bytes();
        let header = recovery_header(sheet_id, key.area_id, key.version);
        let wrapping_key = derive_from_code(code, Some(&salt), RECOVERY_CONTEXT);
        let (nonce, wrapped_key) = aead::seal(&wrapping_key, &header, key.secret.expose());
        RecoveryWrap {
            sheet_id,
            area_id: key.area_id,
            key_version: key.version,
            salt,
            nonce,
            wrapped_key,
            proof_public_key: derive_proof_public_key(code),
            sealing_public_key: Some(recovery_public_key(code, sheet_id)),
            rotated_key: None,
            created_at: now,
            created_by: None,
        }
    }

    /// Upgrades a confirmed legacy sheet without changing the printed digits.
    pub fn prepare_recovery_wrap(
        code: &RecoveryCode,
        wrap: &RecoveryWrap,
    ) -> Result<RecoveryWrap, WrongCode> {
        Self::unwrap_with_recovery_code(code, wrap)?;
        Ok(RecoveryWrap {
            sealing_public_key: Some(recovery_public_key(code, wrap.sheet_id)),
            ..wrap.clone()
        })
    }

    /// Seals a new family key for whoever holds the already confirmed sheet.
    pub fn wrap_for_recovery_sheet(key: &AreaKey, sheet: &RecoveryWrap) -> Option<WrappedKey> {
        Self::wrap_rotated_key(key, sheet.sealing_public_key.as_ref()?)
    }

    /// The secret a new device needs to answer at the address of the sheet.
    pub fn derive_proof_key(code: &RecoveryCode) -> ProofKey {
        ProofKey(derive_from_code(code, None, PROOF_CONTEXT))
    }

    /// Opens the most recent wrapping for this sheet.
    pub fn unwrap_with_recovery_code(
        code: &RecoveryCode,
        wrap: &RecoveryWrap,
    ) -> Result<AreaKey, WrongCode> {
        if let Some(rotated) = &wrap.rotated_key {
            if rotated.area_id != wrap.area_id {
                return Err(WrongCode);
            }
            return Self::unwrap_with_device(
                rotated,
                &recovery_sealing_secret(code, wrap.sheet_id),
            )
            .map_err(|_| WrongCode);
        }
        let wrapping_key = derive_from_code(code, Some(&wrap.salt), RECOVERY_CONTEXT);
        let header = recovery_header(wrap.sheet_id, wrap.area_id, wrap.key_version);
        let secret =
            open_secret(&wrapping_key, &header, &wrap.nonce, &wrap.wrapped_key).ok_or(WrongCode)?;
        Ok(AreaKey {
            area_id: wrap.area_id,
            version: wrap.key_version,
            secret,
        })
    }
}

fn wrap_with_pin(context: &[u8], pin_key: &PinKey, key: &AreaKey) -> PinWrappedKey {
    let header = header(context, key.area_id, key.version);
    let (nonce, ciphertext) = aead::seal(&pin_key.0, &header, key.secret.expose());
    PinWrappedKey {
        area_id: key.area_id,
        version: key.version,
        nonce,
        ciphertext,
    }
}

fn open_with_pin(context: &[u8], pin_key: &PinKey, wrapped: &PinWrappedKey) -> Option<AreaKey> {
    let header = header(context, wrapped.area_id, wrapped.version);
    let secret = open_secret(&pin_key.0, &header, &wrapped.nonce, &wrapped.ciphertext)?;
    Some(AreaKey {
        area_id: wrapped.area_id,
        version: wrapped.version,
        secret,
    })
}

/// Whether the shared secret depends on both sides.
fn is_usable(public_key: &[u8; 32]) -> bool {
    StaticSecret::from(draw_bytes::<32>())
        .diffie_hellman(&PublicKey::from(*public_key))
        .was_contributory()
}

/// Binds the purpose, the area and the version to a wrapped key.
fn header(context: &[u8], area_id: AreaId, version: u32) -> Vec<u8> {
    [context, &area_id.to_bytes(), &version.to_be_bytes()].concat()
}

fn recovery_header(sheet_id: SheetId, area_id: AreaId, version: u32) -> Vec<u8> {
    let mut header = header(RECOVERY_CONTEXT, area_id, version);
    header.extend(sheet_id.to_bytes());
    header
}

/// The code holds 249 random bits, so no slow derivation is needed.
fn derive_from_code(code: &RecoveryCode, salt: Option<&[u8]>, context: &[u8]) -> Secret {
    let digits: Zeroizing<String> =
        Zeroizing::new(code.lines.iter().map(|line| line.digits.as_str()).collect());
    let mut key = Zeroizing::new([0; 32]);
    Hkdf::<Sha256>::new(salt, digits.as_bytes())
        .expand(context, key.as_mut())
        .expect("32 bytes are within HKDF's limit");
    Secret::new(*key)
}

fn recovery_sealing_secret(code: &RecoveryCode, sheet_id: SheetId) -> Secret {
    derive_from_code(code, Some(&sheet_id.to_bytes()), RECOVERY_SEALING_CONTEXT)
}

fn recovery_public_key(code: &RecoveryCode, sheet_id: SheetId) -> [u8; 32] {
    let secret = recovery_sealing_secret(code, sheet_id);
    PublicKey::from(&StaticSecret::from(*secret.expose())).to_bytes()
}

/// Lets a new device prove that it knows the code without sending it. Without
/// a salt, because that device has nothing but the code.
fn derive_proof_public_key(code: &RecoveryCode) -> [u8; 32] {
    let ProofKey(seed) = KeyWrapper::derive_proof_key(code);
    SigningKey::from_bytes(seed.expose())
        .verifying_key()
        .to_bytes()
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
    use mentalibra_core::{
        device_log::EntryId,
        household::{CodeLine, HouseholdDraft},
        household_factory::HouseholdFactory,
    };

    use super::*;
    use crate::{
        keys::{DeviceSecrets, NewHouseholdKeys},
        pin_key_deriver::test_data::cheap_parameters,
        secret_provider::SecretProvider,
    };

    fn pin_key() -> PinKey {
        PinKey(Secret::new(draw_bytes()))
    }

    fn keyring(pin_key: &PinKey) -> (NewHouseholdKeys, Keyring) {
        let keys = SecretProvider::draw_new_household_keys();
        let keyring =
            KeyWrapper::assemble_keyring(pin_key, cheap_parameters(), &keys.device_keys());
        (keys, keyring)
    }

    fn assert_same_key(a: &AreaKey, b: &AreaKey) {
        assert_eq!((a.area_id, a.version), (b.area_id, b.version));
        assert_eq!(a.secret.expose(), b.secret.expose());
    }

    #[test]
    fn only_the_code_of_the_sheet_derives_its_proof_key() {
        let code = recovery_code();
        let wrap = KeyWrapper::wrap_with_recovery_code(
            &code,
            &SecretProvider::draw_new_household_keys().family_key,
            NOW,
        );
        let public = |code: &RecoveryCode| {
            let ProofKey(secret) = KeyWrapper::derive_proof_key(code);
            SigningKey::from_bytes(secret.expose())
                .verifying_key()
                .to_bytes()
        };
        assert_eq!(public(&code), wrap.proof_public_key);
        let other = recovery_code();
        assert_ne!(public(&other), wrap.proof_public_key);
    }

    #[test]
    fn sealing_keys_of_low_order_are_refused() {
        assert!(!KeyWrapper::accepts_sealing_key(&[0; 32]));
        let mut one = [0; 32];
        one[0] = 1;
        assert!(!KeyWrapper::accepts_sealing_key(&one));
        let public = PublicKey::from(&StaticSecret::from(draw_bytes::<32>())).to_bytes();
        assert!(KeyWrapper::accepts_sealing_key(&public));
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
    fn vault_wrap_uses_its_own_context_and_authenticates_the_envelope() {
        let pin_key = pin_key();
        let (keys, mut keyring) = keyring(&pin_key);
        let vault = SecretProvider::draw_vault_secrets();
        assert_eq!(vault.area_key.version, 1);
        assert_ne!(vault.area_key.area_id, keys.personal_key.area_id);
        assert_ne!(
            vault.area_key.secret.expose(),
            keys.personal_key.secret.expose()
        );
        assert_ne!(vault.pin_parameters.salt, keyring.pin_parameters.salt);
        let wrap = KeyWrapper::wrap_vault_key(&pin_key, &vault);
        assert_eq!(wrap.pin_parameters, vault.pin_parameters);
        assert_eq!(wrap.wrapped.ciphertext.len(), 48);
        let opened = KeyWrapper::unlock_vault_key(&pin_key, &wrap).unwrap();
        assert_same_key(&opened, &vault.area_key);
        assert_ne!(
            KeyWrapper::wrap_vault_key(&pin_key, &vault).wrapped.nonce,
            wrap.wrapped.nonce
        );
        assert!(KeyWrapper::unlock_vault_key(&self::pin_key(), &wrap).is_err());
        let mut personal = wrap.clone();
        personal.wrapped = keyring.personal_key_wrapped.clone();
        assert!(KeyWrapper::unlock_vault_key(&pin_key, &personal).is_err());
        keyring.personal_key_wrapped = wrap.wrapped.clone();
        assert!(KeyWrapper::unlock_personal_key(&keyring, &pin_key).is_err());

        let changes: [fn(&mut PinWrappedKey); 4] = [
            |w| w.area_id = AreaId::from_bytes(draw_bytes()),
            |w| w.version += 1,
            |w| w.nonce[0] ^= 1,
            |w| w.ciphertext[0] ^= 1,
        ];
        for change in changes {
            let mut changed = wrap.clone();
            change(&mut changed.wrapped);
            assert!(KeyWrapper::unlock_vault_key(&pin_key, &changed).is_err());
        }
    }

    #[test]
    fn unusable_public_keys_are_left_out() {
        let keys = SecretProvider::draw_new_household_keys();
        let draft = HouseholdDraft {
            household_name: "Test".into(),
            member_name: "Alex".into(),
            device_name: "Phone".into(),
        };
        let now = Timestamp { unix_millis: 0 };
        let mut household = HouseholdFactory::create(&draft, &keys.ids, EntryId([1; 32]), now);
        let usable = UsablePublicKeys {
            devices: vec![keys.ids.device_id],
            sheet: None,
        };
        assert_eq!(KeyWrapper::check_public_keys(&household), usable);
        let mut broken = household.devices[0].clone();
        broken.device_id = DeviceId::from_bytes([9; 16]);
        broken.public_keys.sealing = [0; 32];
        household.devices.push(broken);
        assert_eq!(KeyWrapper::check_public_keys(&household), usable);

        let code = recovery_code();
        let sheet = KeyWrapper::wrap_with_recovery_code(&code, &keys.family_key, now);
        household.recovery = Some(sheet.clone());
        let checked = KeyWrapper::check_public_keys(&household);
        assert_eq!(checked.sheet, Some(sheet.sheet_id));
        for unusable in [None, Some([0; 32])] {
            household.recovery = Some(RecoveryWrap {
                sealing_public_key: unusable,
                ..sheet.clone()
            });
            assert_eq!(KeyWrapper::check_public_keys(&household), usable);
        }
    }

    #[test]
    fn unusable_key_does_not_hide_a_usable_one() {
        let device = SecretProvider::draw_device_secrets();
        let other = SecretProvider::draw_device_secrets();
        let (one, two) = (DeviceId::from_bytes([1; 16]), DeviceId::from_bytes([2; 16]));
        let key = SecretProvider::draw_personal_key();
        let wrap = |secrets: &DeviceSecrets| {
            KeyWrapper::wrap_for_device(&key, &secrets.public_keys().sealing)
        };
        let secret = &device.sealing;
        let keys = [(one, wrap(&other)), (two, wrap(&device))];
        let (opened, author) = KeyWrapper::unwrap_first_usable(&keys, secret).unwrap();
        assert_same_key(&opened, &key);
        assert_eq!(author, two);
        assert!(KeyWrapper::unwrap_first_usable(&keys[..1], secret).is_none());
        assert!(KeyWrapper::unwrap_first_usable(&[], secret).is_none());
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
    fn personal_key_alone_is_the_second_area_key() {
        let pin_key = pin_key();
        let (_, keyring) = keyring(&pin_key);
        let both = KeyWrapper::unlock_area_keys(&keyring, &pin_key).unwrap();
        let personal = KeyWrapper::unlock_personal_key(&keyring, &pin_key).unwrap();
        assert_eq!(personal.area_id, both[1].area_id);
        assert_eq!(personal.version, both[1].version);
        assert_eq!(personal.secret.expose(), both[1].secret.expose());
        assert_eq!(
            KeyWrapper::unlock_personal_key(&keyring, &self::pin_key()).err(),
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

    fn recovery_code() -> RecoveryCode {
        let digits: String = SecretProvider::draw_recovery_digits()
            .iter()
            .map(ToString::to_string)
            .collect();
        RecoveryCode {
            lines: vec![CodeLine {
                line_number: 1,
                digits,
            }],
        }
    }

    const NOW: Timestamp = Timestamp { unix_millis: 5 };

    #[test]
    fn legacy_sheet_opens_the_rotated_key_with_the_same_digits() {
        let keys = SecretProvider::draw_new_household_keys();
        let code = recovery_code();
        let mut legacy = KeyWrapper::wrap_with_recovery_code(&code, &keys.family_key, NOW);
        legacy.sealing_public_key = None;
        assert!(KeyWrapper::prepare_recovery_wrap(&recovery_code(), &legacy).is_err());
        let mut prepared = KeyWrapper::prepare_recovery_wrap(&code, &legacy).unwrap();
        assert_eq!(prepared.sheet_id, legacy.sheet_id);
        let mut new_key = SecretProvider::draw_personal_key();
        new_key.area_id = keys.family_key.area_id;
        new_key.version = keys.family_key.version + 1;
        prepared.rotated_key = KeyWrapper::wrap_for_recovery_sheet(&new_key, &prepared);
        let opened = KeyWrapper::unwrap_with_recovery_code(&code, &prepared).unwrap();
        assert_same_key(&opened, &new_key);
        assert!(KeyWrapper::unwrap_with_recovery_code(&recovery_code(), &prepared).is_err());
        prepared.sheet_id = SheetId::from_bytes(draw_bytes());
        assert!(KeyWrapper::unwrap_with_recovery_code(&code, &prepared).is_err());
    }

    #[test]
    fn only_its_own_code_opens_a_recovery_wrap() {
        let (keys, _) = keyring(&pin_key());
        let code = recovery_code();
        let wrap = KeyWrapper::wrap_with_recovery_code(&code, &keys.family_key, NOW);
        assert_eq!(wrap.created_at, NOW);
        let opened = KeyWrapper::unwrap_with_recovery_code(&code, &wrap).unwrap();
        assert_same_key(&opened, &keys.family_key);
        assert_eq!(
            KeyWrapper::unwrap_with_recovery_code(&recovery_code(), &wrap).err(),
            Some(WrongCode)
        );
    }

    #[test]
    fn every_part_of_a_recovery_wrap_is_protected() {
        let (keys, _) = keyring(&pin_key());
        let code = recovery_code();
        let changes: [fn(&mut RecoveryWrap); 6] = [
            |w| w.sheet_id = SheetId::from_bytes([0; 16]),
            |w| w.area_id = AreaId::from_bytes([0; 16]),
            |w| w.key_version += 1,
            |w| w.salt[0] ^= 1,
            |w| w.nonce[0] ^= 1,
            |w| w.wrapped_key[0] ^= 1,
        ];
        for (index, change) in changes.into_iter().enumerate() {
            let mut wrap = KeyWrapper::wrap_with_recovery_code(&code, &keys.family_key, NOW);
            change(&mut wrap);
            assert!(
                KeyWrapper::unwrap_with_recovery_code(&code, &wrap).is_err(),
                "change {index}"
            );
        }
    }

    #[test]
    fn proof_key_depends_on_nothing_but_the_code() {
        let code = recovery_code();
        let wrap = |code| {
            let (keys, _) = keyring(&pin_key());
            KeyWrapper::wrap_with_recovery_code(code, &keys.family_key, NOW)
        };
        let (one, again, other) = (wrap(&code), wrap(&code), wrap(&recovery_code()));
        assert_eq!(one.proof_public_key, again.proof_public_key);
        assert_ne!(one.proof_public_key, other.proof_public_key);
        assert_ne!(one.sheet_id, again.sheet_id);
        assert_ne!(one.salt, again.salt);
    }
}
