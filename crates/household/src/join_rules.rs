//! What has to be decided when a device joins.

use ed25519_dalek::{Signature, VerifyingKey};
use mentalibra_core::{
    device_log::{DeviceState, HouseholdAccess, JoinOffer, Ownership},
    household::{Device, DeviceId, JoinRequest, RecoveryRequest, RecoveryWrap, SheetId},
    log_identifiers::LogIdentifiers,
    recovery_request_codec::RecoveryRequestCodec,
};
use mentalibra_store::{key_wrapper::KeyWrapper, message_signer::MessageSigner};
use serde::Serialize;

use crate::{
    household_invitation_rules::HouseholdInvitationPurpose,
    recovery_sheet_rules::RecoverySheetRules, waiting_request::WaitingJoin,
};

/// The private area has to be opened first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrivateAreaLocked;

/// The offer does not belong to an invitation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidOffer;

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

    /// The same decision by the device log, which nobody can alter.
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
                .filter(|sheet| sheet.proof_public_key == *proof_public_key)
                .map_or(HouseholdFit::Conflict, |sheet| {
                    HouseholdFit::New(sheet.sheet_id)
                }),
        }
    }

    /// Decides on the current state, right before saving. The called sheet
    /// must still be the valid one, and this device must still be active.
    pub fn check_against_household(
        request: &RecoveryRequest,
        proof_public_key: &[u8; 32],
        this_device: DeviceId,
        sheet: Option<&RecoveryWrap>,
        devices: &[Device],
    ) -> HouseholdFit {
        let Some(sheet) = RecoverySheetRules::find_valid_sheet(sheet, devices)
            .filter(|sheet| sheet.proof_public_key == *proof_public_key)
        else {
            return HouseholdFit::Conflict;
        };
        let is_active = |id| {
            devices
                .iter()
                .any(|device| device.device_id == id && device.removal.is_none())
        };
        if !is_active(this_device) {
            return HouseholdFit::Conflict;
        }
        let keys = request.public_keys;
        let device_id = LogIdentifiers::device_id(&keys.endpoint);
        let mut clashes = devices.iter().filter(|device| {
            device.public_keys.endpoint == keys.endpoint
                || device.public_keys.sealing == keys.sealing
        });
        match devices.iter().find(|device| device.device_id == device_id) {
            Some(known) if known.removal.is_none() && known.public_keys == keys => {
                if clashes.all(|device| device.device_id == device_id) {
                    HouseholdFit::Known(device_id)
                } else {
                    HouseholdFit::Conflict
                }
            }
            Some(_) => HouseholdFit::Conflict,
            None if clashes.next().is_some() => HouseholdFit::Conflict,
            None => HouseholdFit::New(sheet.sheet_id),
        }
    }
}

#[cfg(test)]
mod tests {
    use ed25519_dalek::{Signer, SigningKey};
    use mentalibra_core::{
        device_log::{EntryId, LogSheet},
        household::{AreaId, DevicePublicKeys, DeviceRemoval, MemberId, Timestamp},
    };
    use mentalibra_store::secret_provider::SecretProvider;

    use super::*;
    use crate::{
        join_request_factory::JoinRequestFactory,
        setup_interactors::test_data::{consent_with, known_devices},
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

        fn as_device(&self) -> Device {
            Device {
                device_id: LogIdentifiers::device_id(&self.request.public_keys.endpoint),
                member_id: MemberId::from_bytes([3; 16]),
                name: "Phone".into(),
                public_keys: self.request.public_keys,
                removal: None,
                joined_with_sheet: None,
            }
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

    fn device(number: u8) -> Device {
        Device {
            device_id: DeviceId::from_bytes([number; 16]),
            member_id: MemberId::from_bytes([1; 16]),
            name: format!("Device {number}"),
            public_keys: DevicePublicKeys {
                endpoint: [number; 32],
                sealing: [number + 100; 32],
            },
            removal: None,
            joined_with_sheet: None,
        }
    }

    fn removed(mut device: Device) -> Device {
        device.removal = Some(DeviceRemoval {
            removed_at: Timestamp { unix_millis: 1 },
            removed_by: MemberId::from_bytes([1; 16]),
        });
        device
    }

    fn sheet(created_by: u8) -> RecoveryWrap {
        RecoveryWrap {
            sheet_id: SheetId::from_bytes([4; 16]),
            area_id: AreaId::from_bytes([5; 16]),
            key_version: 1,
            salt: [0; 32],
            nonce: [0; 24],
            wrapped_key: Vec::new(),
            proof_public_key: PROOF,
            sealing_public_key: None,
            rotated_key: None,
            created_at: Timestamp { unix_millis: 0 },
            created_by: Some(DeviceId::from_bytes([created_by; 16])),
        }
    }

    const THIS: u8 = 1;

    fn fit(joiner: &Joiner, sheet: Option<&RecoveryWrap>, devices: &[Device]) -> HouseholdFit {
        let this = DeviceId::from_bytes([THIS; 16]);
        JoinRules::check_against_household(&joiner.request, &PROOF, this, sheet, devices)
    }

    #[test]
    fn a_device_not_in_the_household_is_new() {
        let joiner = Joiner::new();
        let sheet = sheet(2);
        let devices = [device(THIS), device(2)];
        assert_eq!(
            fit(&joiner, Some(&sheet), &devices),
            HouseholdFit::New(sheet.sheet_id)
        );
    }

    #[test]
    fn the_same_device_again_is_known() {
        let joiner = Joiner::new();
        let devices = [device(THIS), joiner.as_device()];
        let id = joiner.as_device().device_id;
        assert_eq!(
            fit(&joiner, Some(&sheet(THIS)), &devices),
            HouseholdFit::Known(id)
        );
    }

    #[test]
    fn keys_of_another_device_conflict() {
        let joiner = Joiner::new();
        let mut same_endpoint = device(3);
        same_endpoint.public_keys.endpoint = joiner.request.public_keys.endpoint;
        let mut same_sealing = device(3);
        same_sealing.public_keys.sealing = joiner.request.public_keys.sealing;
        for other in [same_endpoint, same_sealing] {
            let devices = [device(THIS), other.clone()];
            assert_eq!(
                fit(&joiner, Some(&sheet(THIS)), &devices),
                HouseholdFit::Conflict
            );
            // Also if the device itself is there already.
            let devices = [device(THIS), joiner.as_device(), other];
            assert_eq!(
                fit(&joiner, Some(&sheet(THIS)), &devices),
                HouseholdFit::Conflict
            );
        }
    }

    #[test]
    fn a_removed_or_changed_entry_of_the_device_conflicts() {
        let joiner = Joiner::new();
        let devices = [device(THIS), removed(joiner.as_device())];
        assert_eq!(
            fit(&joiner, Some(&sheet(THIS)), &devices),
            HouseholdFit::Conflict
        );
        let mut changed = joiner.as_device();
        changed.public_keys.sealing = [1; 32];
        let devices = [device(THIS), changed];
        assert_eq!(
            fit(&joiner, Some(&sheet(THIS)), &devices),
            HouseholdFit::Conflict
        );
    }

    #[test]
    fn another_or_invalid_or_missing_sheet_conflicts() {
        let joiner = Joiner::new();
        let devices = [device(THIS), removed(device(2))];
        let mut replaced = sheet(THIS);
        replaced.proof_public_key = [9; 32];
        assert_eq!(
            fit(&joiner, Some(&replaced), &devices),
            HouseholdFit::Conflict
        );
        assert_eq!(
            fit(&joiner, Some(&sheet(2)), &devices),
            HouseholdFit::Conflict
        );
        assert_eq!(fit(&joiner, None, &devices), HouseholdFit::Conflict);
    }

    #[test]
    fn a_removed_caller_lets_nobody_in() {
        let joiner = Joiner::new();
        let devices = [removed(device(THIS)), device(2)];
        assert_eq!(
            fit(&joiner, Some(&sheet(2)), &devices),
            HouseholdFit::Conflict
        );
        assert_eq!(
            fit(&joiner, Some(&sheet(2)), &[device(2)]),
            HouseholdFit::Conflict
        );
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
        access.valid_sheet = Some(LogSheet {
            sheet_id,
            salt: [0; 32],
            proof_public_key: PROOF,
            sealing_public_key: [0; 32],
        });
        assert_eq!(fit(&access, &PROOF), HouseholdFit::New(sheet_id));
        assert_eq!(fit(&access, &[9; 32]), HouseholdFit::Conflict);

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
