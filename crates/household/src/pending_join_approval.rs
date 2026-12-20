//! The state of a device that wants to join, until it belongs to the
//! household.

use std::sync::{Arc, Mutex, PoisonError};

use mentalibra_store::keys::JoiningDevice;

/// Holds the keys of the joining device, only in memory: if the app ends,
/// joining starts over. Clones share them.
#[derive(Debug, Clone, Default)]
pub struct PendingJoinApproval {
    device: Arc<Mutex<Option<JoiningDevice>>>,
}

impl PendingJoinApproval {
    /// Replaces the keys of an earlier attempt.
    pub fn hold_joining_device(&self, device: JoiningDevice) {
        *self.device.lock().unwrap_or_else(PoisonError::into_inner) = Some(device);
    }

    /// The device as it asked to join.
    pub fn read_joining_device(&self) -> Option<JoiningDevice> {
        self.device
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}
