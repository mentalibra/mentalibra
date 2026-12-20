//! Syncing with one other device.

use std::sync::Arc;

use mentalibra_store::keys::KeyedArea;
use mentalibra_sync::sync_peer_provider::{SyncConnection, SyncPeerProvider};
use tracing::warn;

use crate::{
    area_changes::AreaChanges,
    session::Session,
    sync_rules::{SyncPartner, SyncRules},
};

/// Syncs the areas this device shares with another one.
#[derive(Debug)]
pub struct DeviceSync {
    session: Session,
    peers: Arc<SyncPeerProvider>,
    area_changes: AreaChanges,
}

impl DeviceSync {
    pub const fn new(
        session: Session,
        peers: Arc<SyncPeerProvider>,
        area_changes: AreaChanges,
    ) -> Self {
        Self {
            session,
            peers,
            area_changes,
        }
    }

    /// Calls the other device. If it cannot be reached, nothing happens: the
    /// next sync tries again.
    ///
    /// # Panics
    /// If the household is not open.
    pub fn run(&self, partner: &SyncPartner) {
        let open = self.session.read_open_household();
        let areas = SyncRules::select_shared_areas(partner, open);
        if let Ok(changed) = self.peers.exchange_areas(&partner.endpoint_key, areas) {
            self.save(changed);
        }
    }

    /// Answers a device that called.
    ///
    /// # Panics
    /// If the household is not open.
    pub fn answer(&self, partner: &SyncPartner, connection: SyncConnection) {
        let open = self.session.read_open_household();
        let areas = SyncRules::select_shared_areas(partner, open);
        self.save(self.peers.answer_exchange(connection, areas));
    }

    fn save(&self, changed: Vec<KeyedArea>) {
        for area in changed {
            if let Err(error) = self.area_changes.commit_received(area) {
                // Still open in memory, and saved with the next change.
                warn!("received changes were not saved: {error}");
            }
        }
    }
}
