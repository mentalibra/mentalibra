//! The source of randomness: the operating system.

use ed25519_dalek::SigningKey;
use mentalibra_core::household::{
    AreaId, DeviceId, DevicePublicKeys, HouseholdId, MemberId, NewHouseholdIds,
};
use x25519_dalek::{PublicKey, StaticSecret};

use crate::keys::{AreaKey, DeviceSecrets, NewHouseholdKeys, PinParameters, Secret};

/// Version of an area's first key.
const FIRST_KEY_VERSION: u32 = 1;

/// Draws keys, identifiers and salts.
#[derive(Debug)]
pub struct SecretProvider;

impl SecretProvider {
    /// New identifiers and keys for a household, its first member and device.
    pub fn draw_new_household_keys() -> NewHouseholdKeys {
        let endpoint = Secret::new(draw_bytes());
        let sealing = Secret::new(draw_bytes());
        let ids = NewHouseholdIds {
            household_id: HouseholdId::from_bytes(draw_bytes()),
            member_id: MemberId::from_bytes(draw_bytes()),
            device_id: DeviceId::from_bytes(draw_bytes()),
            family_area_id: AreaId::from_bytes(draw_bytes()),
            private_area_id: AreaId::from_bytes(draw_bytes()),
            device_public_keys: DevicePublicKeys {
                endpoint: SigningKey::from_bytes(endpoint.expose())
                    .verifying_key()
                    .to_bytes(),
                sealing: PublicKey::from(&StaticSecret::from(*sealing.expose())).to_bytes(),
            },
        };
        NewHouseholdKeys {
            family_key: draw_area_key(ids.family_area_id),
            personal_key: draw_area_key(ids.private_area_id),
            device_secrets: DeviceSecrets { endpoint, sealing },
            ids,
        }
    }

    /// A new salt with the current cost of guessing a PIN.
    ///
    /// The cost is the second recommended option of RFC 9106, section 4, meant
    /// for devices with little memory: 64 MiB, 3 iterations, 4 lanes.
    pub fn draw_pin_parameters() -> PinParameters {
        PinParameters {
            salt: draw_bytes(),
            memory_kib: 64 * 1024,
            iterations: 3,
            lanes: 4,
        }
    }
}

fn draw_area_key(area_id: AreaId) -> AreaKey {
    AreaKey {
        area_id,
        version: FIRST_KEY_VERSION,
        secret: Secret::new(draw_bytes()),
    }
}

/// Random bytes for a key, nonce, salt or identifier.
///
/// # Panics
/// If the operating system has no randomness. Continuing would be unsafe.
pub(crate) fn draw_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("the operating system provides randomness");
    bytes
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn nothing_is_drawn_twice() {
        let (a, b) = (
            SecretProvider::draw_new_household_keys(),
            SecretProvider::draw_new_household_keys(),
        );
        let mut seen = HashSet::new();
        for keys in [&a, &b] {
            let ids = &keys.ids;
            for id in [
                ids.household_id.to_bytes(),
                ids.member_id.to_bytes(),
                ids.device_id.to_bytes(),
                ids.family_area_id.to_bytes(),
                ids.private_area_id.to_bytes(),
            ] {
                assert!(seen.insert(id.to_vec()));
            }
            for secret in [
                &keys.device_secrets.endpoint,
                &keys.device_secrets.sealing,
                &keys.family_key.secret,
                &keys.personal_key.secret,
            ] {
                assert!(seen.insert(secret.expose().to_vec()));
            }
        }
        assert_ne!(
            SecretProvider::draw_pin_parameters().salt,
            SecretProvider::draw_pin_parameters().salt
        );
    }

    #[test]
    fn keys_belong_to_their_areas() {
        let keys = SecretProvider::draw_new_household_keys();
        assert_eq!(keys.family_key.area_id, keys.ids.family_area_id);
        assert_eq!(keys.personal_key.area_id, keys.ids.private_area_id);
        assert_eq!((keys.family_key.version, keys.personal_key.version), (1, 1));
    }

    #[test]
    fn public_keys_match_the_secret_ones() {
        let keys = SecretProvider::draw_new_household_keys();
        let public = keys.ids.device_public_keys;
        assert_eq!(
            SigningKey::from_bytes(keys.device_secrets.endpoint.expose())
                .verifying_key()
                .to_bytes(),
            public.endpoint
        );
        assert_eq!(
            x25519_dalek::x25519(
                *keys.device_secrets.sealing.expose(),
                x25519_dalek::X25519_BASEPOINT_BYTES
            ),
            public.sealing
        );
    }

    #[test]
    fn pin_cost_follows_rfc_9106() {
        let drawn = SecretProvider::draw_pin_parameters();
        assert_eq!(
            (drawn.memory_kib, drawn.iterations, drawn.lanes),
            (64 * 1024, 3, 4)
        );
    }
}
