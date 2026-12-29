//! The source of randomness: the operating system.

use std::iter;

use mentalibra_core::{
    hand_over::OfferIds,
    household::{
        AreaId, AssignmentId, BusyId, DoingId, EventId, FeedId, ItemId, ListId, MemberId,
        NewHouseholdIds, NextStepId, OfferId, ResetId, ResponsibilityId, RoutineId, SizeId, StepId,
        TaskId,
    },
    log_identifiers::LogIdentifiers,
    number_comparison::ComparisonNonce,
    responsibility::ResponsibilityIds,
};

use crate::backup::{BackupId, BackupKey};
use crate::keys::{
    AreaKey, DeviceSecrets, HouseholdInvitationSecret, NewHouseholdKeys, PinParameters, Secret,
    VaultSecrets,
};
use crate::pin_key_deriver::{PIN_ITERATIONS, PIN_LANES, PIN_MEMORY_KIB};

/// Version of an area's first key.
const FIRST_KEY_VERSION: u32 = 1;

/// Five lines of 15 digits.
const RECOVERY_DIGITS: usize = 75;

/// Draws keys, identifiers and salts.
#[derive(Debug)]
pub struct SecretProvider;

impl SecretProvider {
    /// An independent area key and salt for a new vault.
    pub fn draw_vault_secrets() -> VaultSecrets {
        VaultSecrets {
            area_key: draw_area_key(AreaId::from_bytes(draw_bytes())),
            pin_parameters: Self::draw_pin_parameters(),
        }
    }

    /// New identifiers and keys for a household, its first member and device.
    pub fn draw_new_household_keys() -> NewHouseholdKeys {
        let device_secrets = Self::draw_device_secrets();
        let public_keys = device_secrets.public_keys();
        let ids = NewHouseholdIds {
            member_id: LogIdentifiers::member_id(&public_keys.endpoint),
            device_id: LogIdentifiers::device_id(&public_keys.endpoint),
            family_area_id: AreaId::from_bytes(draw_bytes()),
            private_area_id: AreaId::from_bytes(draw_bytes()),
            device_public_keys: public_keys,
        };
        NewHouseholdKeys {
            family_key: draw_area_key(ids.family_area_id),
            personal_key: draw_area_key(ids.private_area_id),
            device_secrets,
            founding_nonce: draw_bytes(),
            ids,
        }
    }

    /// The two key pairs of a new device.
    pub fn draw_device_secrets() -> DeviceSecrets {
        DeviceSecrets {
            endpoint: Secret::new(draw_bytes()),
            sealing: Secret::new(draw_bytes()),
        }
    }

    /// Draws a new independent key for an existing area.
    pub fn draw_rotated_key(area_id: AreaId, version: u32) -> AreaKey {
        AreaKey {
            version,
            ..draw_area_key(area_id)
        }
    }

    /// The key for one part of one backup.
    pub fn draw_backup_key() -> BackupKey {
        BackupKey(Secret::new(draw_bytes()))
    }

    /// Eight characters that tell the backups of this device from others.
    pub fn draw_backup_label() -> String {
        let bytes: [u8; 4] = draw_bytes();
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// Names a backup.
    pub fn draw_backup_id() -> BackupId {
        BackupId(draw_bytes())
    }

    /// The key of a private area that does not exist yet.
    pub fn draw_personal_key() -> AreaKey {
        draw_area_key(AreaId::from_bytes(draw_bytes()))
    }

    /// Names a cared-for person.
    pub fn draw_person_id() -> MemberId {
        MemberId::from_bytes(draw_bytes())
    }

    /// Names a list.
    pub fn draw_list_id() -> ListId {
        ListId::from_bytes(draw_bytes())
    }

    /// Names a routine.
    pub fn draw_routine_id() -> RoutineId {
        RoutineId::from_bytes(draw_bytes())
    }

    /// Names a step of a routine.
    pub fn draw_step_id() -> StepId {
        StepId::from_bytes(draw_bytes())
    }

    /// Names an entry of a list.
    pub fn draw_reset_id() -> ResetId {
        ResetId::from_bytes(draw_bytes())
    }

    pub fn draw_item_id() -> ItemId {
        ItemId::from_bytes(draw_bytes())
    }

    /// Names what follows once a task is done.
    pub fn draw_next_step_id() -> NextStepId {
        NextStepId::from_bytes(draw_bytes())
    }

    /// Names a size.
    pub fn draw_size_id() -> SizeId {
        SizeId::from_bytes(draw_bytes())
    }

    /// Names a feed.
    pub fn draw_feed_id() -> FeedId {
        FeedId::from_bytes(draw_bytes())
    }

    /// Names an event.
    pub fn draw_event_id() -> EventId {
        EventId::from_bytes(draw_bytes())
    }

    /// Names a busy block. Nothing leads from it to its event.
    pub fn draw_busy_id() -> BusyId {
        BusyId::from_bytes(draw_bytes())
    }

    /// Tells an assignment from every other one.
    pub fn draw_assignment_id() -> AssignmentId {
        AssignmentId::from_bytes(draw_bytes())
    }

    /// Names a responsibility and what comes with it.
    pub fn draw_responsibility_ids() -> ResponsibilityIds {
        ResponsibilityIds {
            responsibility_id: ResponsibilityId::from_bytes(draw_bytes()),
            assignment_id: Self::draw_assignment_id(),
            doing_id: DoingId::from_bytes(draw_bytes()),
            offer_id: OfferId::from_bytes(draw_bytes()),
        }
    }

    /// Names an offer and the assignment that may come of it.
    pub fn draw_offer_ids() -> OfferIds {
        OfferIds {
            offer_id: OfferId::from_bytes(draw_bytes()),
            assignment_id: Self::draw_assignment_id(),
            doing_id: DoingId::from_bytes(draw_bytes()),
        }
    }

    /// Names a task.
    pub fn draw_task_id() -> TaskId {
        TaskId::from_bytes(draw_bytes())
    }

    /// A new salt with the current cost of guessing a PIN.
    ///
    /// The cost is the second recommended option of RFC 9106, section 4, meant
    /// for devices with little memory: 64 MiB, 3 iterations, 4 lanes.
    pub fn draw_pin_parameters() -> PinParameters {
        PinParameters {
            salt: draw_bytes(),
            memory_kib: PIN_MEMORY_KIB,
            iterations: PIN_ITERATIONS,
            lanes: PIN_LANES,
        }
    }

    /// The secret of a new invitation.
    pub fn draw_invitation_secret() -> HouseholdInvitationSecret {
        HouseholdInvitationSecret::new(draw_bytes().map(|byte| byte % 32))
    }

    /// The share of this device in a comparison number.
    pub fn draw_comparison_nonce() -> ComparisonNonce {
        ComparisonNonce(draw_bytes())
    }

    /// Random digits for a recovery code: 75 of them hold 249 bits.
    pub fn draw_recovery_digits() -> [u8; RECOVERY_DIGITS] {
        let fair_digits = iter::repeat_with(draw_bytes::<RECOVERY_DIGITS>)
            .flatten()
            .filter_map(fair_digit);
        let mut digits = [0; RECOVERY_DIGITS];
        for (digit, drawn) in digits.iter_mut().zip(fair_digits) {
            *digit = drawn;
        }
        digits
    }
}

fn draw_area_key(area_id: AreaId) -> AreaKey {
    AreaKey {
        area_id,
        version: FIRST_KEY_VERSION,
        secret: Secret::new(draw_bytes()),
    }
}

/// A digit from a random byte. 250 to 255 give none: they would make the
/// digits 0 to 5 more likely than the rest.
fn fair_digit(byte: u8) -> Option<u8> {
    (byte < 250).then_some(byte % 10)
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

    use ed25519_dalek::SigningKey;

    use super::*;

    #[test]
    fn a_rotated_key_keeps_its_area_and_version_but_not_its_secret() {
        let area_id = AreaId::from_bytes([7; 16]);
        let one = SecretProvider::draw_rotated_key(area_id, 5);
        let two = SecretProvider::draw_rotated_key(area_id, 5);
        assert_eq!((one.area_id, one.version), (area_id, 5));
        assert_ne!(one.secret.expose(), two.secret.expose());
    }

    #[test]
    fn each_digit_has_the_same_number_of_bytes() {
        for digit in 0..10 {
            let bytes = (0..=u8::MAX).filter(|&byte| fair_digit(byte) == Some(digit));
            assert_eq!(bytes.count(), 25, "{digit}");
        }
    }

    #[test]
    fn invitation_secrets_use_every_symbol() {
        let symbols: HashSet<u8> = (0..200)
            .flat_map(|_| *SecretProvider::draw_invitation_secret().expose())
            .collect();
        // 3,000 draws miss one of 32 symbols with a chance below 10^-38.
        assert_eq!(symbols, (0..32).collect());
    }

    #[test]
    fn every_recovery_digit_is_equally_likely() {
        let draws = 4_000;
        let mut counts = [0_u32; 10];
        for _ in 0..draws {
            for digit in SecretProvider::draw_recovery_digits() {
                counts[usize::from(digit)] += 1;
            }
        }
        // 30,000 of each digit are expected, with a standard deviation of 164.
        // Taking any byte modulo 10 would give 30,469 and 29,297.
        assert!(
            counts.iter().all(|count| count.abs_diff(30_000) < 1_200),
            "{counts:?}"
        );
        assert_ne!(
            SecretProvider::draw_recovery_digits(),
            SecretProvider::draw_recovery_digits()
        );
    }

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
