//! The state of a device that wants to join, until it belongs to the
//! household.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mentalibra_core::{
    device_log::JoinOffer,
    household::{AreaDocument, DeviceId, DevicePublicKeys, MemberId, RecoveryCode},
};
use mentalibra_store::keys::{AreaKey, DeviceSecrets, JoiningDevice};
use mentalibra_sync::rendezvous_provider::{HangUp, JoinCall};

use crate::session::KnownDevices;

/// A device that may join, with everything it was sent.
#[derive(Debug, Clone)]
pub struct ApprovedDevice {
    pub member_id: MemberId,
    pub device_id: DeviceId,
    pub device_secrets: DeviceSecrets,
    pub family_key: AreaKey,
    /// Missing if the member is new and has no private area yet.
    pub personal_key: Option<AreaKey>,
    pub documents: Vec<AreaDocument>,
    pub known_devices: KnownDevices,
}

/// The names a recovering device chose. They leave the device only once it
/// belongs to the household: until then it asks under neutral names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChosenNames {
    pub person_name: String,
    pub device_name: String,
}

/// The approval is gone, or it belongs to an earlier attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Outdated;

#[derive(Debug, Default)]
struct State {
    device: Option<JoiningDevice>,
    /// The inviting device, until somebody agreed to its offer.
    call: Option<JoinCall>,
    /// What this device agreed to.
    offer: Option<JoinOffer>,
    /// The connection the answer comes on. Dropping it hangs up.
    hang_up: Option<HangUp>,
    /// Kept until the approval of a recovering device was checked.
    code: Option<RecoveryCode>,
    /// Kept until the device joined, only when it recovers.
    names: Option<ChosenNames>,
    approval: Option<ApprovedDevice>,
    /// Whether the person agreed to the approval. The recovery code has
    /// proved already whose household it is.
    is_accepted: bool,
}

impl State {
    fn is_current(&self, asked_as: &DevicePublicKeys) -> bool {
        let device = self.device.as_ref();
        device.is_some_and(|device| device.public_keys == *asked_as)
    }

    fn is_named(&self, approval_id: &str) -> bool {
        let device = self.device.as_ref();
        device.is_some_and(|device| {
            PendingJoinApproval::approval_id(&device.public_keys) == approval_id
        })
    }
}

/// Holds the keys of the joining device and its approval, only in memory: if
/// the app ends, joining starts over. Clones share them.
#[derive(Debug, Clone, Default)]
pub struct PendingJoinApproval {
    state: Arc<Mutex<State>>,
}

impl PendingJoinApproval {
    /// Replaces an earlier attempt.
    pub fn hold_joining_device(&self, device: JoiningDevice) {
        *self.state() = State {
            device: Some(device),
            ..State::default()
        };
    }

    /// Replaces an earlier attempt with one that uses the recovery sheet.
    pub fn hold_recovering_device(
        &self,
        device: JoiningDevice,
        code: RecoveryCode,
        names: ChosenNames,
    ) {
        *self.state() = State {
            device: Some(device),
            code: Some(code),
            names: Some(names),
            is_accepted: true,
            ..State::default()
        };
    }

    /// Keeps the inviting device waiting while somebody reads its offer.
    pub fn hold_call(&self, call: JoinCall) {
        let mut state = self.state();
        state.offer = Some(call.offer);
        state.call = Some(call);
    }

    /// The inviting device. An offer is answered once.
    pub fn take_call(&self) -> Option<JoinCall> {
        self.state().call.take()
    }

    #[cfg(test)]
    pub fn hold_offer(&self, offer: JoinOffer) {
        self.state().offer = Some(offer);
    }

    /// What the current attempt agreed to.
    pub fn read_offer(&self) -> Option<JoinOffer> {
        self.state().offer
    }

    /// Keeps the connection open while the attempt that asked with these keys
    /// is the current one, and hangs up otherwise.
    pub fn hold_connection_for(&self, asked_as: &DevicePublicKeys, hang_up: HangUp) {
        let mut state = self.state();
        if state.is_current(asked_as) {
            state.hang_up = Some(hang_up);
        }
    }

    /// The names a recovering device will carry once it joined.
    pub fn read_chosen_names(&self) -> Option<ChosenNames> {
        self.state().names.clone()
    }

    /// The code typed for the current attempt, until its approval is held.
    pub fn read_recovery_code(&self) -> Option<RecoveryCode> {
        self.state().code.clone()
    }

    /// The device as it asked to join.
    pub fn read_joining_device(&self) -> Option<JoiningDevice> {
        self.state().device.clone()
    }

    /// Names an approval by the keys this device drew for its attempt.
    /// Every attempt draws new ones, whatever the other device answers.
    pub fn approval_id(asked_as: &DevicePublicKeys) -> String {
        asked_as
            .endpoint
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// Notes that the person agreed to the approval named `approval_id`.
    pub fn accept(&self, approval_id: &str) -> Result<(), Outdated> {
        let mut state = self.state();
        if state.approval.is_none() || !state.is_named(approval_id) {
            return Err(Outdated);
        }
        state.is_accepted = true;
        Ok(())
    }

    /// The approval held for the attempt named `approval_id`, if it is
    /// still the current one and was accepted. Read under one lock with the
    /// attempt.
    pub fn read_approval_of(&self, approval_id: &str) -> Option<ApprovedDevice> {
        let state = self.state();
        (state.is_accepted && state.is_named(approval_id))
            .then(|| state.approval.clone())
            .flatten()
    }

    /// Keeps the approval until the app PIN is chosen, but only if the
    /// attempt that asked with these keys is still the current one. Checked
    /// under the same lock, so that no new attempt or cancel slips in
    /// between. The code is forgotten then.
    pub fn hold_approval_for(&self, asked_as: &DevicePublicKeys, approval: ApprovedDevice) -> bool {
        let mut state = self.state();
        // Only the first approval of an attempt counts: the page may show it
        // already, and a later caller must not replace it.
        let is_current = state.approval.is_none() && state.is_current(asked_as);
        if is_current {
            state.approval = Some(approval);
            state.code = None;
        }
        is_current
    }

    /// The approval, if there is one.
    pub fn read_approval(&self) -> Option<ApprovedDevice> {
        self.state().approval.clone()
    }

    /// Forgets keys and approval.
    pub fn discard(&self) {
        *self.state() = State::default();
    }

    /// Forgets the attempt that asked with these keys, but nothing newer and
    /// nothing already approved. Whether it was forgotten.
    pub fn discard_for(&self, asked_as: &DevicePublicKeys) -> bool {
        let mut state = self.state();
        let is_current = state.approval.is_none() && state.is_current(asked_as);
        if is_current {
            *state = State::default();
        }
        is_current
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::household::CodeLine;
    use mentalibra_store::secret_provider::SecretProvider;

    use super::*;
    use crate::{
        join_request_factory::JoinRequestFactory, setup_interactors::test_data::known_devices,
    };

    fn device() -> JoiningDevice {
        JoinRequestFactory::create_device(SecretProvider::draw_device_secrets(), "Phone")
    }

    fn approval(device: &JoiningDevice) -> ApprovedDevice {
        let keys = SecretProvider::draw_new_household_keys();
        ApprovedDevice {
            member_id: keys.ids.member_id,
            device_id: keys.ids.device_id,
            device_secrets: device.device_secrets.clone(),
            family_key: keys.family_key,
            personal_key: None,
            documents: Vec::new(),
            known_devices: known_devices(),
        }
    }

    fn names() -> ChosenNames {
        ChosenNames {
            person_name: "Alex".into(),
            device_name: "Tablet".into(),
        }
    }

    fn code() -> RecoveryCode {
        RecoveryCode {
            lines: vec![CodeLine {
                line_number: 1,
                digits: "1234".into(),
            }],
        }
    }

    #[test]
    fn only_the_current_attempt_gets_its_approval() {
        let pending = PendingJoinApproval::default();
        let first = device();
        assert!(!pending.hold_approval_for(&first.public_keys, approval(&first)));
        pending.hold_recovering_device(first.clone(), code(), names());
        let second = device();
        pending.hold_joining_device(second.clone());
        assert!(pending.read_recovery_code().is_none(), "a new attempt");
        assert!(!pending.hold_approval_for(&first.public_keys, approval(&first)));
        assert!(pending.read_approval().is_none());
        assert!(pending.hold_approval_for(&second.public_keys, approval(&second)));
        assert!(pending.read_approval().is_some());
    }

    #[test]
    fn the_code_is_kept_until_the_approval_is_held() {
        let pending = PendingJoinApproval::default();
        let device = device();
        pending.hold_recovering_device(device.clone(), code(), names());
        assert_eq!(pending.read_recovery_code(), Some(code()));
        assert!(pending.hold_approval_for(&device.public_keys, approval(&device)));
        assert!(pending.read_recovery_code().is_none());
        pending.hold_recovering_device(device, code(), names());
        pending.discard();
        assert!(pending.read_recovery_code().is_none());
        assert!(pending.read_joining_device().is_none());
    }

    #[test]
    fn only_the_attempt_that_asked_is_discarded() {
        let pending = PendingJoinApproval::default();
        let first = device();
        let second = device();
        pending.hold_joining_device(second.clone());
        assert!(!pending.discard_for(&first.public_keys));
        assert!(pending.read_joining_device().is_some());
        assert!(pending.discard_for(&second.public_keys));
        assert!(pending.read_joining_device().is_none());
    }

    #[test]
    fn an_approval_is_found_only_by_the_attempt_that_asked() {
        let pending = PendingJoinApproval::default();
        let first = device();
        pending.hold_joining_device(first.clone());
        let first_id = PendingJoinApproval::approval_id(&first.public_keys);
        let second = device();
        pending.hold_joining_device(second.clone());
        assert!(pending.hold_approval_for(&second.public_keys, approval(&second)));
        assert!(pending.read_approval_of(&first_id).is_none());
        let second_id = PendingJoinApproval::approval_id(&second.public_keys);
        assert!(pending.read_approval_of(&second_id).is_none(), "not yet");
        assert_eq!(pending.accept(&first_id), Err(Outdated));
        assert!(pending.read_approval_of(&second_id).is_none(), "not yet");
        assert_eq!(pending.accept(&second_id), Ok(()));
        assert!(pending.read_approval_of(&second_id).is_some());
        assert!(pending.read_approval_of(&first_id).is_none());
    }

    #[test]
    fn nothing_can_be_accepted_before_there_is_an_approval() {
        let pending = PendingJoinApproval::default();
        assert_eq!(pending.accept(""), Err(Outdated));
        let joining = device();
        pending.hold_joining_device(joining.clone());
        let id = PendingJoinApproval::approval_id(&joining.public_keys);
        assert_eq!(pending.accept(&id), Err(Outdated));
        assert!(pending.hold_approval_for(&joining.public_keys, approval(&joining)));
        assert!(pending.read_approval_of(&id).is_none());
    }

    #[test]
    fn a_recovered_device_needs_no_further_yes() {
        let pending = PendingJoinApproval::default();
        let joining = device();
        pending.hold_recovering_device(joining.clone(), code(), names());
        let id = PendingJoinApproval::approval_id(&joining.public_keys);
        assert!(pending.hold_approval_for(&joining.public_keys, approval(&joining)));
        assert!(pending.read_approval_of(&id).is_some());
    }

    #[test]
    fn a_second_approval_of_the_same_attempt_is_refused() {
        let pending = PendingJoinApproval::default();
        let joining = device();
        pending.hold_joining_device(joining.clone());
        let first = approval(&joining);
        let first_device = first.device_id;
        assert!(pending.hold_approval_for(&joining.public_keys, first));
        assert!(!pending.hold_approval_for(&joining.public_keys, approval(&joining)));
        assert_eq!(pending.read_approval().unwrap().device_id, first_device);
    }

    #[test]
    fn an_approved_attempt_is_not_discarded_by_giving_up() {
        let pending = PendingJoinApproval::default();
        let joining = device();
        pending.hold_recovering_device(joining.clone(), code(), names());
        assert!(pending.hold_approval_for(&joining.public_keys, approval(&joining)));
        assert!(!pending.discard_for(&joining.public_keys));
        assert!(pending.read_approval().is_some());
    }
}
