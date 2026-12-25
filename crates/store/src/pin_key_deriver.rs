//! Turns the app PIN into a key.

use argon2::{Algorithm, Argon2, Params, Version};

use zeroize::Zeroizing;

use crate::keys::{PinKey, PinParameters, Secret};

/// Derives keys from the app PIN with Argon2id.
#[derive(Debug)]
pub struct PinKeyDeriver;

impl PinKeyDeriver {
    /// Bounds the cost read from a vault entry before attempting derivation.
    pub fn is_vault_cost_allowed(parameters: &PinParameters) -> bool {
        parameters.memory_kib <= PIN_MEMORY_KIB
            && parameters.iterations <= PIN_ITERATIONS
            && parameters.lanes <= PIN_LANES
            && argon2_cost(parameters).is_some()
    }

    /// The key for `pin`. Slow on purpose, so run it off the UI thread.
    ///
    /// # Panics
    /// If Argon2 does not allow the parameters. `KeyringCodec` rejects those.
    pub fn derive(pin: &str, parameters: &PinParameters) -> PinKey {
        let cost = argon2_cost(parameters).expect("stored parameters were checked");
        let mut key = Zeroizing::new([0; 32]);
        Argon2::new(Algorithm::Argon2id, Version::V0x13, cost)
            .hash_password_into(pin.as_bytes(), &parameters.salt, key.as_mut())
            .expect("salt and key length are fixed and allowed");
        PinKey(Secret::new(*key))
    }
}

pub(crate) const PIN_MEMORY_KIB: u32 = 64 * 1024;
pub(crate) const PIN_ITERATIONS: u32 = 3;
pub(crate) const PIN_LANES: u32 = 4;

/// The cost as Argon2 takes it, `None` if it is outside the allowed range.
pub(crate) fn argon2_cost(parameters: &PinParameters) -> Option<Params> {
    Params::new(
        parameters.memory_kib,
        parameters.iterations,
        parameters.lanes,
        Some(32),
    )
    .ok()
}

#[cfg(test)]
pub(crate) mod test_data {
    use super::*;

    /// The cheapest allowed cost, to keep the tests fast.
    pub fn cheap_parameters() -> PinParameters {
        PinParameters {
            salt: [9; 16],
            memory_kib: 8,
            iterations: 1,
            lanes: 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{test_data::cheap_parameters, *};

    fn derive(pin: &str, parameters: &PinParameters) -> [u8; 32] {
        *PinKeyDeriver::derive(pin, parameters).0.expose()
    }

    #[test]
    fn a_vault_may_cost_at_most_what_the_app_pin_costs() {
        let most = PinParameters {
            memory_kib: PIN_MEMORY_KIB,
            iterations: PIN_ITERATIONS,
            lanes: PIN_LANES,
            ..cheap_parameters()
        };
        assert!(PinKeyDeriver::is_vault_cost_allowed(&most));
        assert!(PinKeyDeriver::is_vault_cost_allowed(&cheap_parameters()));
        let over = [
            PinParameters {
                memory_kib: PIN_MEMORY_KIB + 1,
                ..most.clone()
            },
            PinParameters {
                iterations: PIN_ITERATIONS + 1,
                ..most.clone()
            },
            PinParameters {
                lanes: PIN_LANES + 1,
                ..most.clone()
            },
            // Argon2 needs at least eight kibibytes per lane.
            PinParameters {
                memory_kib: 8,
                lanes: 2,
                ..cheap_parameters()
            },
        ];
        for parameters in over {
            assert!(!PinKeyDeriver::is_vault_cost_allowed(&parameters));
        }
    }

    #[test]
    fn every_input_changes_the_key() {
        let parameters = cheap_parameters();
        let key = derive("123456", &parameters);
        assert_eq!(key, derive("123456", &parameters));
        assert_ne!(key, derive("123457", &parameters));

        let changes: [fn(&mut PinParameters); 4] = [
            |p| p.salt[0] ^= 1,
            |p| p.memory_kib = 16,
            |p| p.iterations = 2,
            |p| p.lanes = 2,
        ];
        for (index, change) in changes.into_iter().enumerate() {
            let mut changed = PinParameters {
                memory_kib: 32,
                ..cheap_parameters()
            };
            let before = derive("123456", &changed);
            change(&mut changed);
            assert_ne!(before, derive("123456", &changed), "change {index}");
        }
    }

    #[test]
    fn key_stays_the_same_across_versions() {
        // Computed once with the reference implementation's Python binding
        // (argon2-cffi): a different result would lock everyone out.
        let parameters = PinParameters {
            salt: *b"0123456789abcdef",
            memory_kib: 1024,
            iterations: 3,
            lanes: 4,
        };
        let expected: [u8; 32] = [
            0x46, 0x5f, 0x3a, 0xc1, 0x28, 0xc4, 0x9e, 0x6f, 0x52, 0x97, 0x9a, 0xf1, 0x34, 0x30,
            0xe1, 0x23, 0xb3, 0x01, 0x11, 0x84, 0x2e, 0xdf, 0x9f, 0xf1, 0x44, 0xc8, 0xda, 0x8c,
            0x9b, 0x7c, 0xb6, 0xbb,
        ];
        assert_eq!(derive("123456", &parameters), expected);
    }
}
