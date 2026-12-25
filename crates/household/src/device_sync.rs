//! Syncing with one other device.

use std::sync::Arc;

use mentalibra_core::{
    device_log::{DeviceLog, SignedEntry},
    device_log_order::DeviceLogOrder,
};
use mentalibra_sync::sync_peer_provider::{ExchangedAreas, SyncConnection, SyncPeerProvider};
use tracing::warn;

use crate::{
    area_changes::AreaChanges,
    device_log_changes::DeviceLogChanges,
    family_key_rotation::FamilyKeyRotation,
    session::Session,
    sync_notices::{SyncNotice, SyncNotices},
    sync_rules::{SyncPartner, SyncRules},
};

/// Syncs the device log and the areas this device shares with another one.
#[derive(Debug)]
pub struct DeviceSync {
    session: Session,
    peers: Arc<SyncPeerProvider>,
    area_changes: AreaChanges,
    device_log_changes: DeviceLogChanges,
    rotation: FamilyKeyRotation,
    notices: SyncNotices,
}

impl DeviceSync {
    pub const fn new(
        session: Session,
        peers: Arc<SyncPeerProvider>,
        area_changes: AreaChanges,
        device_log_changes: DeviceLogChanges,
        rotation: FamilyKeyRotation,
        notices: SyncNotices,
    ) -> Self {
        Self {
            session,
            peers,
            area_changes,
            device_log_changes,
            rotation,
            notices,
        }
    }

    /// Calls the other device. If it cannot be reached, nothing happens: the
    /// next sync tries again.
    pub fn run(&self, partner: &SyncPartner) {
        if let Ok(connection) = self.peers.connect(&partner.endpoint_key) {
            self.answer(connection);
        }
    }

    /// Syncs over this connection. Returns whether the other device belongs to
    /// the household. A stranger gets nothing, not even entries.
    ///
    /// The device logs come first. Areas follow only if everything the other
    /// device knows has arrived and is saved, and if it still may have them.
    pub fn answer(&self, connection: SyncConnection) -> bool {
        let endpoint_key = connection.endpoint_key;
        let known = self.session.read_known_devices();
        let this_device = self.session.read_locked_keyring().device_id;
        if SyncRules::find_sync_partner(&known.access, this_device, &endpoint_key).is_none() {
            return false;
        }
        let received = self
            .peers
            .exchange_entries(&connection, list_entries(&known.log));
        if let Err(error) = self.device_log_changes.receive(received.entries) {
            warn!("the device log was not saved: {error}");
        }
        if received.is_complete {
            self.exchange_areas(connection);
        }
        // The other device may have brought news about who belongs here.
        self.rotation.catch_up();
        true
    }

    fn exchange_areas(&self, connection: SyncConnection) {
        let endpoint_key = connection.endpoint_key;
        let Some(partner) = find_area_partner(&self.session, &endpoint_key) else {
            return;
        };
        let Some(open) = self.session.read_syncable_household() else {
            return;
        };
        let areas = SyncRules::select_shared_areas(&partner, open);
        let session = self.session.clone();
        let may_go_on =
            Arc::new(move || find_area_partner(&session, &endpoint_key) == Some(partner));
        let exchanged = self
            .peers
            .exchange_areas(connection, areas, may_go_on.clone());
        if let Ok(exchanged) = exchanged
            && may_go_on()
        {
            self.save(&partner, exchanged);
        }
    }

    fn save(&self, partner: &SyncPartner, exchanged: ExchangedAreas) {
        let sender = partner.device_id;
        self.notices.forget(|notice| {
            [
                SyncNotice::InvalidChanges(sender),
                SyncNotice::SplitHistory(sender),
            ]
            .contains(notice)
        });
        if !exchanged.split.is_empty() {
            self.notices.add(SyncNotice::SplitHistory(sender));
        }
        for area in exchanged.changed {
            let family = self.session.read_locked_keyring().family_key.area_id;
            if area.document.area_id == family {
                if let Err(error) = self.rotation.receive(area.document, sender) {
                    warn!("received family area was not saved: {error}");
                }
            } else if let Err(error) = self.area_changes.commit_received(area, sender) {
                warn!("received changes were not saved: {error}");
            }
        }
    }
}

fn find_area_partner(session: &Session, endpoint_key: &[u8; 32]) -> Option<SyncPartner> {
    let this_device = session.read_locked_keyring().device_id;
    SyncRules::find_area_partner(&session.read_known_devices(), this_device, endpoint_key)
}

/// Parents first, so that whatever arrives can be used.
pub(crate) fn list_entries(log: &DeviceLog) -> Vec<SignedEntry> {
    let order = DeviceLogOrder::sort(log).into_iter();
    order
        .map(|entry_id| log.entries[&entry_id].signed.clone())
        .collect()
}
