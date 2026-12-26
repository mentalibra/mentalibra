//! Syncing with every other device.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use crate::{
    device_sync::DeviceSync, session::Session, sync_queue::SyncQueue, sync_rules::SyncRules,
    wake_signals::WakeSignals,
};

/// Syncs with the devices of the household that can be reached.
#[derive(Debug, Clone)]
pub struct PartnerSync {
    session: Session,
    device_sync: Arc<DeviceSync>,
    sync_queue: SyncQueue,
    wake_signals: WakeSignals,
}

impl PartnerSync {
    pub const fn new(
        session: Session,
        device_sync: Arc<DeviceSync>,
        sync_queue: SyncQueue,
        wake_signals: WakeSignals,
    ) -> Self {
        Self {
            session,
            device_sync,
            sync_queue,
            wake_signals,
        }
    }

    /// One device after the other. Does nothing without a household. Notes
    /// who could not be reached with something new.
    pub fn run(&self) {
        self.run_within(Duration::MAX);
    }

    /// The same, but calls nobody any more once this time is over. Whoever is
    /// left out counts as not reached.
    pub fn run_within(&self, limit: Duration) {
        let started_at = Instant::now();
        let Some(open) = self.session.read_syncable_household() else {
            return;
        };
        // Before the areas are read for the first device.
        let changed = self.sync_queue.take_changed_areas();
        let family = open.keyring.family_key.area_id;
        let access = self.session.read_known_devices().access;
        for partner in SyncRules::select_sync_partners(&access, open.keyring.device_id) {
            let is_over = limit.saturating_sub(started_at.elapsed()).is_zero();
            let synced = if is_over {
                Vec::new()
            } else {
                self.device_sync.run(&partner)
            };
            let news = changed
                .iter()
                .filter(|area_id| partner.is_own || **area_id == family);
            self.wake_signals
                .note_sync(partner.device_id, news.copied(), &synced);
        }
    }
}
