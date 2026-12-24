//! What the person should know about syncing.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mentalibra_core::household::DeviceId;

/// Something that keeps devices from staying in sync.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncNotice {
    /// Another device writes in a newer layout.
    AppUpdateNeeded,
    /// Changes of this device were not taken over.
    InvalidChanges(DeviceId),
    /// This device and that one can never be merged again.
    SplitHistory(DeviceId),
    /// A family key of this device, or for it, cannot be used.
    UnusableKey(DeviceId),
    /// This device wrote something about access that this app does not know.
    /// Until an update no area is shared.
    NewerEntries(DeviceId),
    /// This device fills the device log without end.
    ManyEntries(DeviceId),
    /// The household goes on without this device.
    ThisDeviceRemoved,
    /// The recovery sheet cannot open the family key any more.
    UnusableSheet,
}

/// Holds the notices while the app runs. Each sync finds them again as long as
/// their cause remains. Clones share the same notices.
#[derive(Debug, Clone, Default)]
pub struct SyncNotices {
    notices: Arc<Mutex<Vec<SyncNotice>>>,
}

impl SyncNotices {
    /// Adds a notice unless it is there already.
    pub fn add(&self, notice: SyncNotice) {
        let mut notices = self.notices();
        if !notices.contains(&notice) {
            notices.push(notice);
        }
    }

    /// Every notice, the oldest first.
    pub fn list(&self) -> Vec<SyncNotice> {
        self.notices().clone()
    }

    /// Drops the notices that are about to be looked for again.
    pub fn forget(&self, is_outdated: impl Fn(&SyncNotice) -> bool) {
        self.notices().retain(|notice| !is_outdated(notice));
    }

    fn notices(&self) -> MutexGuard<'_, Vec<SyncNotice>> {
        self.notices.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_are_kept_once_until_they_are_forgotten() {
        let notices = SyncNotices::default();
        let device = DeviceId::from_bytes([1; 16]);
        let split = SyncNotice::SplitHistory(device);
        notices.add(split);
        notices.clone().add(SyncNotice::AppUpdateNeeded);
        notices.add(split);
        assert_eq!(notices.list(), [split, SyncNotice::AppUpdateNeeded]);
        notices.forget(|notice| *notice == split);
        assert_eq!(notices.list(), [SyncNotice::AppUpdateNeeded]);
    }
}
