//! Syncing with one other device.

use std::sync::Arc;

use mentalibra_core::household_document_mapper::HouseholdDocumentMapper;
use mentalibra_sync::sync_peer_provider::{ExchangedAreas, SyncConnection, SyncPeerProvider};
use tracing::warn;

use crate::{
    area_changes::AreaChanges,
    family_key_rotation::FamilyKeyRotation,
    session::{OpenHousehold, Session},
    sync_notices::{SyncNotice, SyncNotices},
    sync_rules::{SyncPartner, SyncRules},
};

/// Syncs the areas this device shares with another one.
#[derive(Debug)]
pub struct DeviceSync {
    session: Session,
    peers: Arc<SyncPeerProvider>,
    area_changes: AreaChanges,
    rotation: FamilyKeyRotation,
    notices: SyncNotices,
}

impl DeviceSync {
    pub const fn new(
        session: Session,
        peers: Arc<SyncPeerProvider>,
        area_changes: AreaChanges,
        rotation: FamilyKeyRotation,
        notices: SyncNotices,
    ) -> Self {
        Self {
            session,
            peers,
            area_changes,
            rotation,
            notices,
        }
    }

    /// Calls the other device. If it cannot be reached, nothing happens: the
    /// next sync tries again.
    pub fn run(&self, partner: &SyncPartner) {
        let Some(open) = self.read_authorized_household(partner) else {
            return;
        };
        let areas = SyncRules::select_shared_areas(partner, open);
        if let Ok(exchanged) = self.peers.exchange_areas(&partner.endpoint_key, areas) {
            self.save(partner, exchanged);
        }
    }

    /// Answers a device that called.
    pub fn answer(&self, partner: &SyncPartner, connection: SyncConnection) {
        let Some(open) = self.read_authorized_household(partner) else {
            return;
        };
        let areas = SyncRules::select_shared_areas(partner, open);
        if let Ok(exchanged) = self.peers.answer_exchange(connection, areas) {
            self.save(partner, exchanged);
        }
    }

    fn read_authorized_household(&self, partner: &SyncPartner) -> Option<OpenHousehold> {
        let open = self.session.read_syncable_household()?;
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        let own_endpoint = open.keyring.device_secrets.public_keys().endpoint;
        SyncRules::find_sync_partner(&household, &own_endpoint)?;
        let current = SyncRules::find_sync_partner(&household, &partner.endpoint_key)?;
        (current == *partner).then_some(open)
    }

    fn save(&self, partner: &SyncPartner, exchanged: ExchangedAreas) {
        if self.read_authorized_household(partner).is_none() {
            return;
        }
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
