//! Syncing with one other device.

use std::sync::Arc;

use mentalibra_core::{
    device_log::{DeviceLog, SignedEntry},
    device_log_order::DeviceLogOrder,
    household::AreaId,
};
use mentalibra_sync::sync_peer_provider::{ExchangedAreas, SyncConnection, SyncPeerProvider};
use tracing::warn;

use crate::{
    area_changes::AreaChanges,
    device_log_changes::DeviceLogChanges,
    family_key_rotation::FamilyKeyRotation,
    member_handover::MemberHandover,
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
    /// next sync tries again. Returns the areas that it has now, too.
    pub fn run(&self, partner: &SyncPartner) -> Vec<AreaId> {
        let connection = self.peers.connect(&partner.endpoint_key).ok();
        let synced = connection.and_then(|connection| self.answer(connection));
        synced.unwrap_or_default()
    }

    /// Syncs over this connection. Returns the areas that the other device
    /// has now, too. A stranger gets nothing, not even entries: `None`.
    ///
    /// The device logs come first. Areas follow only if everything the other
    /// device knows has arrived and is saved, and if it still may have them.
    pub fn answer(&self, connection: SyncConnection) -> Option<Vec<AreaId>> {
        let endpoint_key = connection.endpoint_key;
        let known = self.session.read_known_devices();
        let this_device = self.session.read_locked_keyring().device_id;
        SyncRules::find_sync_partner(&known.access, this_device, &endpoint_key)?;
        let received = self
            .peers
            .exchange_entries(&connection, list_entries(&known.log));
        if let Err(error) = self.device_log_changes.receive(received.entries) {
            warn!("the device log was not saved: {error}");
        }
        let synced = if received.is_complete {
            self.exchange_areas(connection)
        } else {
            None
        };
        // The other device may have brought news about who belongs here.
        self.rotation.catch_up();
        self.hand_over_members();
        Some(synced.unwrap_or_default())
    }

    /// Gives members who came back what still names them as they were before.
    pub fn hand_over_members(&self) {
        let access = self.session.read_known_devices().access;
        let saved = self
            .area_changes
            .save_quietly(|open| MemberHandover::run(open, &access));
        if let Err(error) = saved {
            warn!("a former person is still named: {error}");
        }
    }

    fn exchange_areas(&self, connection: SyncConnection) -> Option<Vec<AreaId>> {
        let endpoint_key = connection.endpoint_key;
        let partner = find_area_partner(&self.session, &endpoint_key)?;
        let open = self.session.read_syncable_household()?;
        let areas = SyncRules::select_shared_areas(&partner, open);
        let session = self.session.clone();
        let may_go_on =
            Arc::new(move || find_area_partner(&session, &endpoint_key) == Some(partner));
        let exchanged = self
            .peers
            .exchange_areas(connection, areas, may_go_on.clone());
        let mut exchanged = exchanged.ok().filter(|_| may_go_on())?;
        let synced = std::mem::take(&mut exchanged.synced);
        self.save(&partner, exchanged);
        Some(synced)
    }

    fn save(&self, partner: &SyncPartner, exchanged: ExchangedAreas) {
        let sender = partner.device_id;
        let outdated = SyncNotice::InvalidChanges(sender);
        self.notices.forget(|notice| *notice == outdated);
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
