//! The state of a device that wants to join, until it belongs to the
//! household.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mentalibra_core::household::{AreaDocument, DeviceId, MemberId};
use mentalibra_store::keys::{AreaKey, DeviceSecrets, JoiningDevice};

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
}

#[derive(Debug, Default)]
struct State {
    device: Option<JoiningDevice>,
    approval: Option<ApprovedDevice>,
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
            approval: None,
        };
    }

    /// The device as it asked to join.
    pub fn read_joining_device(&self) -> Option<JoiningDevice> {
        self.state().device.clone()
    }

    /// Keeps the approval until the app PIN is chosen.
    pub fn hold_approval(&self, approval: ApprovedDevice) {
        self.state().approval = Some(approval);
    }

    /// The approval, if there is one.
    pub fn read_approval(&self) -> Option<ApprovedDevice> {
        self.state().approval.clone()
    }

    /// Forgets keys and approval.
    pub fn discard(&self) {
        *self.state() = State::default();
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
