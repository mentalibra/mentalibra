//! Syncing with every other device.

use std::sync::Arc;

use crate::{device_sync::DeviceSync, session::Session, sync_rules::SyncRules};

/// Syncs with the devices of the household that can be reached.
#[derive(Debug, Clone)]
pub struct PartnerSync {
    session: Session,
    device_sync: Arc<DeviceSync>,
}

impl PartnerSync {
    pub const fn new(session: Session, device_sync: Arc<DeviceSync>) -> Self {
        Self {
            session,
            device_sync,
        }
    }

    /// One device after the other. Does nothing without a household.
    pub fn run(&self) {
        let Some(open) = self.session.read_syncable_household() else {
            return;
        };
        let access = self.session.read_known_devices().access;
        for partner in SyncRules::select_sync_partners(&access, open.keyring.device_id) {
            self.device_sync.run(&partner);
        }
    }
}
