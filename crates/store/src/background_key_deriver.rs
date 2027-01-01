//! Derives the keys of the background area from the personal key.

use hkdf::Hkdf;
use mentalibra_core::household::{AreaId, OfferId, TaskId};
use sha2::Sha256;
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroizing;

use crate::keys::{AreaKey, BackgroundKeys, InboxSecret, Secret};

// Never change one of these: every device of a person has to arrive at the
// same keys.
const AREA_ID_CONTEXT: &[u8] = b"mentalibra background area id 1";
const AREA_KEY_CONTEXT: &[u8] = b"mentalibra background area key 1";
const INBOX_CONTEXT: &[u8] = b"mentalibra background inbox 1";
const RELIEF_OFFER_CONTEXT: &[u8] = b"mentalibra relief offer 1";

/// All own devices have the personal key, so nothing has to be handed over,
/// and two of them never come up with different keys. The other way round,
/// nothing derived here tells anything about the personal key.
#[derive(Debug)]
pub struct BackgroundKeyDeriver;

impl BackgroundKeyDeriver {
    /// What the background area needs while the app is locked.
    pub fn derive(personal_key: &AreaKey) -> BackgroundKeys {
        let area_id: Zeroizing<[u8; 16]> = expand(personal_key, AREA_ID_CONTEXT);
        let area_secret: Zeroizing<[u8; 32]> = expand(personal_key, AREA_KEY_CONTEXT);
        let InboxSecret(inbox) = Self::derive_inbox_secret(personal_key);
        BackgroundKeys {
            area_key: AreaKey {
                area_id: AreaId::from_bytes(*area_id),
                version: 1,
                secret: Secret::new(*area_secret),
            },
            inbox_public_key: PublicKey::from(&StaticSecret::from(*inbox.expose())).to_bytes(),
        }
    }

    /// Opens what was sealed for the inbox while the app was locked. Only
    /// derive it while the private area is open, and never store it.
    pub fn derive_inbox_secret(personal_key: &AreaKey) -> InboxSecret {
        let secret: Zeroizing<[u8; 32]> = expand(personal_key, INBOX_CONTEXT);
        InboxSecret(Secret::new(*secret))
    }

    /// Names the offer that goes out by itself for this occurrence. All own
    /// devices come up with the same one, so that it is made only once.
    /// Nobody else can tell it from one that was drawn.
    pub fn derive_relief_offer_id(
        background_key: &AreaKey,
        task_id: TaskId,
        number: u32,
    ) -> OfferId {
        let context = [
            RELIEF_OFFER_CONTEXT,
            &task_id.to_bytes(),
            &number.to_be_bytes(),
        ];
        OfferId::from_bytes(*expand(background_key, &context.concat()))
    }
}

/// Bound to the purpose and to the area the key belongs to. The key is
/// random, so no slow derivation is needed.
fn expand<const LENGTH: usize>(key: &AreaKey, context: &[u8]) -> Zeroizing<[u8; LENGTH]> {
    let info = [context, &key.area_id.to_bytes()].concat();
    let mut derived = Zeroizing::new([0; LENGTH]);
    Hkdf::<Sha256>::new(None, key.secret.expose())
        .expand(&info, derived.as_mut())
        .expect("so few bytes are within HKDF's limit");
    derived
}

#[cfg(test)]
mod tests {
    use super::*;

    fn personal_key(area: u8, secret: u8) -> AreaKey {
        AreaKey {
            area_id: AreaId::from_bytes([area; 16]),
            version: 1,
            secret: Secret::new([secret; 32]),
        }
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// If this fails, devices of one person stop finding each other's area.
    /// Computed independently of this code, with Python's `hmac`.
    #[test]
    fn the_keys_are_the_same_in_every_version() {
        let personal = personal_key(7, 42);
        let keys = BackgroundKeyDeriver::derive(&personal);
        let InboxSecret(inbox) = BackgroundKeyDeriver::derive_inbox_secret(&personal);
        assert_eq!(
            hex(&keys.area_key.area_id.to_bytes()),
            "34e0c4aa14ec562372541bca654ccaab"
        );
        assert_eq!(
            hex(keys.area_key.secret.expose()),
            "6f21bf0d4b16b85b8018f9ae013bbddd87c463a83ce164c4c60e06f73fc20be6"
        );
        assert_eq!(
            hex(inbox.expose()),
            "d73a192ff62df5236ef8dae1d14c3a5303642add6f2e069060c8f5f885bfee5d"
        );
        assert_eq!(
            hex(&keys.inbox_public_key),
            "554b699c5feda154bc6e6382c459319bf34a5d8f22c41f760194071b2f1e8914"
        );
        assert_eq!(keys.area_key.version, 1);
    }

    /// If this fails, two devices ask twice. Computed with Python's `hmac`.
    #[test]
    fn a_relief_offer_has_one_name_on_all_own_devices() {
        let derive = |area, secret, task, number| {
            let key = personal_key(area, secret);
            let task_id = TaskId::from_bytes([task; 16]);
            BackgroundKeyDeriver::derive_relief_offer_id(&key, task_id, number)
        };
        let expected = "093fad7bab9efa0eaacea38319d4f639";
        assert_eq!(derive(7, 42, 1, 1).to_string(), expected);
        for (area, secret, task, number) in
            [(8, 42, 1, 1), (7, 43, 1, 1), (7, 42, 2, 1), (7, 42, 1, 2)]
        {
            assert_ne!(derive(area, secret, task, number).to_string(), expected);
        }
    }

    #[test]
    fn another_person_gets_other_keys() {
        let mine = BackgroundKeyDeriver::derive(&personal_key(1, 1));
        for other in [personal_key(1, 2), personal_key(2, 1)] {
            let theirs = BackgroundKeyDeriver::derive(&other);
            assert_ne!(mine.area_key.area_id, theirs.area_key.area_id);
            assert_ne!(
                mine.area_key.secret.expose(),
                theirs.area_key.secret.expose()
            );
            assert_ne!(mine.inbox_public_key, theirs.inbox_public_key);
        }
    }

    #[test]
    fn debug_output_hides_the_inbox_secret() {
        let secret = BackgroundKeyDeriver::derive_inbox_secret(&personal_key(1, 1));
        assert_eq!(format!("{secret:?}"), "InboxSecret(Secret(hidden))");
    }
}
