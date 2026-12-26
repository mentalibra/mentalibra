//! What has to be decided when a device joins.

use ed25519_dalek::{Signature, VerifyingKey};
use mentalibra_core::{
    device_log::{DeviceState, HouseholdAccess, JoinOffer, LogChange, LogEntry, Ownership},
    household::{DeviceId, JoinRequest, RecoveryRequest, SheetId},
    log_identifiers::LogIdentifiers,
    recovery_request_codec::RecoveryRequestCodec,
};
use mentalibra_store::{key_wrapper::KeyWrapper, message_signer::MessageSigner};
use serde::Serialize;

use crate::{
    household_invitation_rules::HouseholdInvitationPurpose,
    open_household_invitations::WaitingJoin, pending_join_approval::ApprovedDevice,
};

/// The private area has to be opened first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrivateAreaLocked;

/// The offer does not belong to an invitation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidOffer;

/// The approval is about something else than the offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OtherOffer;

/// What the person at the new device agrees to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum JoiningAs {
    /// Another device of the person who invites.
    OwnDevice,
    /// The first device of somebody new.
    NewPerson,
}

/// The request is not signed for this call, or cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidRequest;

/// How a valid recovery request fits the household as it is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HouseholdFit {
    /// Let it in as a new device of a new person, with this sheet.
    New(SheetId),
    /// Exactly this device is in the household already.
    Known(DeviceId),
    /// The sheet changed, this device was removed, or the keys belong to
    /// another device.
    Conflict,
}

/// Decides about a device that wants to join.
#[derive(Debug)]
pub struct JoinRules;

impl JoinRules {
    /// Who this device joins as. An invitation offers nothing else.
    pub const fn check_offer(offer: &JoinOffer) -> Result<JoiningAs, InvalidOffer> {
        match offer.ownership {
            Ownership::OwnDevice => Ok(JoiningAs::OwnDevice),
            Ownership::NewPerson => Ok(JoiningAs::NewPerson),
            Ownership::WithSheet(_) => Err(InvalidOffer),
        }
    }

    /// Whether the new device agreed to exactly this offer and can be let in.
    pub fn check_join_request(
        request: &JoinRequest,
        offer: &JoinOffer,
    ) -> Result<(), InvalidRequest> {
        let has_consent =
            MessageSigner::verify_consent(offer, &request.public_keys, &request.consent);
        let has_name = !request.device_name.trim().is_empty();
        if has_consent && has_name && KeyWrapper::accepts_sealing_key(&request.public_keys.sealing)
        {
            Ok(())
        } else {
            Err(InvalidRequest)
        }
    }

    /// Whether the approval keeps to the offer this device agreed to: the same
    /// household, let in by the same device and for the same person.
    pub fn check_approval(approved: &ApprovedDevice, offer: &JoinOffer) -> Result<(), OtherOffer> {
        let own_keys = approved.device_secrets.public_keys();
        let log = &approved.known_devices.log;
        let is_own_entry = |entry: &LogEntry| {
            entry.author == offer.added_by
                && matches!(&entry.change, LogChange::DeviceAdded { public_keys, ownership, .. }
                    if *public_keys == own_keys && *ownership == offer.ownership)
        };
        if log.household_anchor == offer.household_anchor
            && log.entries.values().any(|entry| is_own_entry(&entry.entry))
        {
            Ok(())
        } else {
            Err(OtherOffer)
        }
    }

    /// Another device of the same member also gets the private area, so that
    /// one has to be open. Somebody new does not.
    pub fn check_shared_areas(
        waiting: &WaitingJoin,
        is_private_area_open: bool,
    ) -> Result<(), PrivateAreaLocked> {
        let needs_private_area = waiting.purpose == HouseholdInvitationPurpose::OwnDevice;
        if needs_private_area && !is_private_area_open {
            Err(PrivateAreaLocked)
        } else {
            Ok(())
        }
    }

    /// Whether the device that holds the sheet signed the request for this
    /// caller and this sheet, with the endpoint key it asks to join with, and
    /// agreed to the offer.
    /// Both names must be given, and keys wrapped for it must stay secret.
    pub fn check_recovery_request(
        request: &RecoveryRequest,
        caller_endpoint: &[u8; 32],
        proof_public_key: &[u8; 32],
        offer: &JoinOffer,
    ) -> Result<(), InvalidRequest> {
        let signed =
            RecoveryRequestCodec::encode_signed_part(request, caller_endpoint, proof_public_key);
        let is_signed = VerifyingKey::from_bytes(&request.public_keys.endpoint)
            .and_then(|key| key.verify_strict(&signed, &Signature::from_bytes(&request.signature)))
            .is_ok();
        let has_consent =
            MessageSigner::verify_consent(offer, &request.public_keys, &request.consent);
        let has_names =
            !request.person_name.trim().is_empty() && !request.device_name.trim().is_empty();
        if is_signed
            && has_consent
            && has_names
            && KeyWrapper::accepts_sealing_key(&request.public_keys.sealing)
        {
            Ok(())
        } else {
            Err(InvalidRequest)
        }
    }

    /// Whether the device may join by the device log, which nobody can alter.
    /// The called sheet must still be the valid one, and the sealing key must
    /// not belong to another device.
    pub fn check_against_device_log(
        request: &RecoveryRequest,
        proof_public_key: &[u8; 32],
        access: &HouseholdAccess,
    ) -> HouseholdFit {
        let device_id = LogIdentifiers::device_id(&request.public_keys.endpoint);
        let mut devices = access.devices.iter();
        match devices.find(|device| device.device_id == device_id) {
            Some(known)
                if known.state == DeviceState::Active
                    && known.public_keys == request.public_keys =>
            {
                HouseholdFit::Known(device_id)
            }
            Some(_) => HouseholdFit::Conflict,
            None => access
                .valid_sheet
                .map(|valid| valid.sheet)
                .filter(|sheet| sheet.proof_public_key == *proof_public_key)
                .filter(|_| !is_sealing_key_known(access, &request.public_keys.sealing))
                .map_or(HouseholdFit::Conflict, |sheet| {
                    HouseholdFit::New(sheet.sheet_id)
                }),
        }
    }
}

fn is_sealing_key_known(access: &HouseholdAccess, sealing: &[u8; 32]) -> bool {
    let mut devices = access.devices.iter();
    devices.any(|device| device.public_keys.sealing == *sealing)
}

#[cfg(test)]
mod tests {
    use ed25519_dalek::{Signer, SigningKey};
    use mentalibra_core::{device_log::EntryId, household::Timestamp};
    use mentalibra_store::secret_provider::SecretProvider;

    use super::*;
    use crate::{
        join_request_factory::JoinRequestFactory,
        setup_interactors::test_data::{consent_with, known_devices, valid_sheet},
    };

    const CALLER: [u8; 32] = [7; 32];
    const PROOF: [u8; 32] = [8; 32];

    fn offer() -> JoinOffer {
        JoinOffer {
            household_anchor: EntryId([1; 32]),
            added_by: [2; 32],
            ownership: Ownership::WithSheet(SheetId::from_bytes([3; 16])),
        }
    }

    struct Joiner {
        signing: SigningKey,
        request: RecoveryRequest,
    }

    impl Joiner {
        fn new() -> Self {
            let secrets = SecretProvider::draw_device_secrets();
            let signing = SigningKey::from_bytes(secrets.endpoint.expose());
            let request = RecoveryRequest {
                person_name: "Alex".into(),
                device_name: "Phone".into(),
                public_keys: secrets.public_keys(),
                requested_at: Timestamp { unix_millis: 5 },
                consent: MessageSigner::sign_consent(&offer(), &secrets),
                signature: [0; 64],
            };
            let mut joiner = Self { signing, request };
            joiner.sign_for(&CALLER, &PROOF);
            joiner
        }

        fn sign_for(&mut self, caller: &[u8; 32], proof: &[u8; 32]) {
            let bytes = RecoveryRequestCodec::encode_signed_part(&self.request, caller, proof);
            self.request.signature = self.signing.sign(&bytes).to_bytes();
        }

        fn check(&self) -> Result<(), InvalidRequest> {
            JoinRules::check_recovery_request(&self.request, &CALLER, &PROOF, &offer())
        }
    }

    #[test]
    fn a_request_signed_for_this_call_is_valid() {
        assert_eq!(Joiner::new().check(), Ok(()));
    }

    #[test]
    fn a_changed_request_is_invalid() {
        let mut joiner = Joiner::new();
        joiner.request.device_name.push('x');
        assert_eq!(joiner.check(), Err(InvalidRequest));
    }

    #[test]
    fn a_request_signed_for_another_caller_or_sheet_is_invalid() {
        let mut joiner = Joiner::new();
        joiner.sign_for(&[9; 32], &PROOF);
        assert_eq!(joiner.check(), Err(InvalidRequest));
        joiner.sign_for(&CALLER, &[9; 32]);
        assert_eq!(joiner.check(), Err(InvalidRequest));
    }

    #[test]
    fn a_request_without_a_name_is_invalid() {
        for (person, device) in [(" ", "Phone"), ("Alex", "\t")] {
            let mut joiner = Joiner::new();
            joiner.request.person_name = person.into();
            joiner.request.device_name = device.into();
            joiner.sign_for(&CALLER, &PROOF);
            assert_eq!(joiner.check(), Err(InvalidRequest));
        }
    }

    #[test]
    fn a_sealing_key_of_low_order_is_invalid() {
        let mut joiner = Joiner::new();
        joiner.request.public_keys.sealing = [0; 32];
        joiner.sign_for(&CALLER, &PROOF);
        assert_eq!(joiner.check(), Err(InvalidRequest));
    }

    #[test]
    fn an_endpoint_key_that_is_no_point_is_invalid() {
        let mut joiner = Joiner::new();
        // Not the encoding of any point on the curve.
        joiner.request.public_keys.endpoint = [0xff; 32];
        assert_eq!(joiner.check(), Err(InvalidRequest));
    }

    #[test]
    fn an_invitation_offers_no_place_by_the_sheet() {
        let check = |ownership| {
            JoinRules::check_offer(&JoinOffer {
                ownership,
                ..offer()
            })
        };
        assert_eq!(check(Ownership::OwnDevice), Ok(JoiningAs::OwnDevice));
        assert_eq!(check(Ownership::NewPerson), Ok(JoiningAs::NewPerson));
        assert_eq!(check(offer().ownership), Err(InvalidOffer));
    }

    #[test]
    fn a_join_request_needs_a_name_a_consent_and_a_usable_key() {
        let secrets = SecretProvider::draw_device_secrets();
        let device = JoinRequestFactory::create_device(secrets.clone(), "Laptop");
        let offer = JoinOffer {
            ownership: Ownership::OwnDevice,
            ..offer()
        };
        let request = JoinRequestFactory::create(&device, &offer);
        let check = |request: &JoinRequest| JoinRules::check_join_request(request, &offer);
        assert_eq!(check(&request), Ok(()));

        let as_somebody_new = JoinOffer {
            ownership: Ownership::NewPerson,
            ..offer
        };
        let other_offer = JoinRequestFactory::create(&device, &as_somebody_new);
        assert_eq!(check(&other_offer), Err(InvalidRequest));
        let mut nameless = request.clone();
        nameless.device_name = "  ".into();
        assert_eq!(check(&nameless), Err(InvalidRequest));
        let mut weak_key = request;
        weak_key.public_keys.sealing = [0; 32];
        weak_key.consent = consent_with(&offer, &secrets.endpoint, [0; 32]);
        assert_eq!(check(&weak_key), Err(InvalidRequest));
    }

    #[test]
    fn a_recovery_request_needs_the_consent_to_this_offer() {
        let mut joiner = Joiner::new();
        joiner.request.consent[0] ^= 1;
        joiner.sign_for(&CALLER, &PROOF);
        assert_eq!(joiner.check(), Err(InvalidRequest));
    }

    #[test]
    fn the_device_log_decides_who_may_use_the_sheet() {
        let mut access = known_devices().access;
        let joiner = Joiner::new();
        let fit = |access: &HouseholdAccess, proof: &[u8; 32]| {
            JoinRules::check_against_device_log(&joiner.request, proof, access)
        };
        assert_eq!(fit(&access, &PROOF), HouseholdFit::Conflict, "no sheet");
        let sheet_id = SheetId::from_bytes([4; 16]);
        access.valid_sheet = Some(valid_sheet(4, access.devices[0].device_id));
        assert_eq!(fit(&access, &PROOF), HouseholdFit::New(sheet_id));
        assert_eq!(fit(&access, &[9; 32]), HouseholdFit::Conflict);
        let mut same_sealing = access.clone();
        same_sealing.devices[0].public_keys.sealing = joiner.request.public_keys.sealing;
        assert_eq!(fit(&same_sealing, &PROOF), HouseholdFit::Conflict);

        let mut known = access.devices[0].clone();
        known.public_keys = joiner.request.public_keys;
        known.device_id = LogIdentifiers::device_id(&known.public_keys.endpoint);
        access.devices.push(known.clone());
        assert_eq!(fit(&access, &PROOF), HouseholdFit::Known(known.device_id));
        for state in [DeviceState::Suspended, DeviceState::Removed] {
            access.devices[1].state = state;
            assert_eq!(fit(&access, &PROOF), HouseholdFit::Conflict);
        }
        access.devices[1].state = DeviceState::Active;
        access.devices[1].public_keys.sealing = [5; 32];
        assert_eq!(fit(&access, &PROOF), HouseholdFit::Conflict, "another key");
    }
}
