//! Data types for keys: plain data without behaviour.

use std::fmt;

use ed25519_dalek::SigningKey;
pub use mentalibra_core::household::WrappedKey;
use mentalibra_core::household::{
    AreaDocument, AreaId, DeviceId, DevicePublicKeys, NewHouseholdIds, Timestamp,
};
use serde::{Deserialize, Serialize};
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::aead::NONCE_LENGTH;

/// 32 secret bytes. Overwritten when dropped and never printed.
#[derive(Clone, Zeroize, ZeroizeOnDrop, Serialize, Deserialize)]
pub struct Secret([u8; 32]);

impl Secret {
    pub const fn new(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// The bytes themselves. Never log or store them unencrypted.
    pub const fn expose(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(hidden)")
    }
}

/// Everything drawn at random when a household is founded.
#[derive(Debug, Clone)]
pub struct NewHouseholdKeys {
    pub ids: NewHouseholdIds,
    /// Makes the founding entry unlike any other.
    pub founding_nonce: [u8; 32],
    pub device_secrets: DeviceSecrets,
    pub family_key: AreaKey,
    pub personal_key: AreaKey,
}

impl NewHouseholdKeys {
    /// What the founding device keeps of them.
    pub fn device_keys(&self) -> DeviceKeys {
        DeviceKeys {
            device_id: self.ids.device_id,
            device_secrets: self.device_secrets.clone(),
            family_key: self.family_key.clone(),
            personal_key: self.personal_key.clone(),
        }
    }
}

/// What a device needs for its keyring, whether it founded the household or
/// joined it.
#[derive(Debug, Clone)]
pub struct DeviceKeys {
    pub device_id: DeviceId,
    pub device_secrets: DeviceSecrets,
    pub family_key: AreaKey,
    pub personal_key: AreaKey,
}

/// The secret halves of a device's two key pairs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceSecrets {
    /// Proves the device's identity when it connects (iroh).
    pub endpoint: Secret,
    /// Opens area keys wrapped for the device (X25519).
    pub sealing: Secret,
}

impl DeviceSecrets {
    /// The halves other devices may know.
    pub fn public_keys(&self) -> DevicePublicKeys {
        DevicePublicKeys {
            endpoint: SigningKey::from_bytes(self.endpoint.expose())
                .verifying_key()
                .to_bytes(),
            sealing: PublicKey::from(&StaticSecret::from(*self.sealing.expose())).to_bytes(),
        }
    }
}

/// Encrypts one area.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AreaKey {
    pub area_id: AreaId,
    /// Counts up whenever the key of the area is replaced.
    pub version: u32,
    pub secret: Secret,
}

/// Random symbols in an invitation, worth five bits each.
pub const INVITATION_SYMBOLS: usize = 15;

/// Lets an invited device find the inviting one.
#[derive(Clone, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct HouseholdInvitationSecret([u8; INVITATION_SYMBOLS]);

impl HouseholdInvitationSecret {
    /// Every symbol is below 32.
    pub const fn new(symbols: [u8; INVITATION_SYMBOLS]) -> Self {
        Self(symbols)
    }

    /// The symbols themselves. Never log or store them.
    pub const fn expose(&self) -> &[u8; INVITATION_SYMBOLS] {
        &self.0
    }
}

impl fmt::Debug for HouseholdInvitationSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("HouseholdInvitationSecret(hidden)")
    }
}

/// A device that asks to join, on its own side.
#[derive(Debug, Clone)]
pub struct JoiningDevice {
    pub device_secrets: DeviceSecrets,
    pub device_name: String,
    pub public_keys: DevicePublicKeys,
}

/// The answer to a join request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum JoinApproval {
    Approved(SealedJoinApproval),
    Rejected,
}

/// What an approved device gets: the areas it may read and their keys,
/// wrapped so that only this device can open them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SealedJoinApproval {
    pub keys: Vec<WrappedKey>,
    pub areas: Vec<EncryptedArea>,
    /// The whole device log and the answers about disputed removals, see
    /// `DeviceLogCodec`. The new device checks both itself.
    pub device_log: Vec<u8>,
    pub decisions: Vec<u8>,
}

/// An area document with the key that encrypts it.
#[derive(Debug, Clone)]
pub struct KeyedArea {
    pub document: AreaDocument,
    pub key: AreaKey,
}

/// Derived from the app PIN.
#[derive(Debug, Clone)]
pub struct PinKey(pub Secret);

/// The secret behind the `proof_public_key` of a recovery sheet. Only a device
/// that knows the code can derive it; it is never stored.
#[derive(Debug)]
pub struct ProofKey(pub Secret);

/// How the key is derived from the PIN (Argon2id).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinParameters {
    pub salt: [u8; 16],
    pub memory_kib: u32,
    pub iterations: u32,
    pub lanes: u32,
}

/// The keys of this device.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Keyring {
    pub device_id: DeviceId,
    pub device_secrets: DeviceSecrets,
    pub family_key: AreaKey,
    pub personal_key_wrapped: PinWrappedKey,
    pub pin_parameters: PinParameters,
    pub pin_attempts: PinAttemptRecord,
    /// The author distinguishes keys from concurrent rotations of the same version.
    pub family_key_author: Option<DeviceId>,
    /// Retained across the file replacement so that either file can be opened.
    pub pending_family_key: Option<(AreaKey, DeviceId)>,
    /// The device-local vault, if it has been set up.
    pub vault: Option<VaultWrap>,
    pub vault_attempts: PinAttemptRecord,
    /// Added when the personal key is open for the first time.
    pub background: Option<BackgroundKeys>,
}

/// Opens the background area without the app PIN. Derived from the personal
/// key, see `BackgroundKeyDeriver`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackgroundKeys {
    pub area_key: AreaKey,
    /// Seals entries that only the open private area can read. Never take it
    /// from a document: another device could put its own key there.
    pub inbox_public_key: [u8; 32],
}

/// The other half of the `inbox_public_key`.
#[derive(Debug)]
pub struct InboxSecret(pub Secret);

/// Newly drawn secrets for the vault.
#[derive(Debug)]
pub struct VaultSecrets {
    pub area_key: AreaKey,
    pub pin_parameters: PinParameters,
}

/// The vault key protected by its own password.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultWrap {
    pub pin_parameters: PinParameters,
    pub wrapped: PinWrappedKey,
}

/// Failed PIN attempts since the last right one. Kept in the keyring, so
/// that a restart does not end a wait.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinAttemptRecord {
    pub failed: u32,
    /// No attempt before this time.
    pub wait_until: Option<Timestamp>,
}

/// An area key protected by a PIN or password.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PinWrappedKey {
    pub area_id: AreaId,
    pub version: u32,
    pub nonce: [u8; NONCE_LENGTH],
    pub ciphertext: Vec<u8>,
}

/// Protects the keyring. Kept in the key store of the operating system.
#[derive(Debug, Clone)]
pub struct MasterKey(pub Secret);

/// The encrypted keyring as it lies on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtectedBlob {
    pub format: u8,
    pub nonce: [u8; NONCE_LENGTH],
    pub ciphertext: Vec<u8>,
}

/// An encrypted area document as it lies on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedArea {
    pub format: u8,
    pub area_id: AreaId,
    pub key_version: u32,
    pub nonce: [u8; NONCE_LENGTH],
    pub ciphertext: Vec<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_hides_the_invitation() {
        let secret = HouseholdInvitationSecret::new([7; INVITATION_SYMBOLS]);
        assert_eq!(format!("{secret:?}"), "HouseholdInvitationSecret(hidden)");
    }

    #[test]
    fn debug_output_hides_the_secret() {
        let key = AreaKey {
            area_id: AreaId::from_bytes([1; 16]),
            version: 1,
            secret: Secret::new([0xab; 32]),
        };
        let printed = format!("{key:?}");
        assert!(printed.contains("Secret(hidden)"), "{printed}");
        assert!(!printed.contains("171"), "{printed}");
    }
}
