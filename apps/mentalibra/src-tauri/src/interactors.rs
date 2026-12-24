//! Gives the commands access to the interactors.

use std::sync::{Mutex, MutexGuard, PoisonError};

use mentalibra_household::{
    pairing_interactors::PairingInteractors,
    private_interactors::PrivateInteractors,
    recovery_interactors::RecoveryInteractors,
    recovery_notice_interactors::RecoveryNoticeInteractors,
    setup_interactors::{SetupInteractors, StartOutcome},
    sync_queue::SyncTrigger,
};
use mentalibra_store::keystore_provider::KeystoreProvider;
use mentalibra_sync::rendezvous_provider::RendezvousProvider;
use tauri::{AppHandle, Manager};

use crate::{
    pairing::pairing_listeners,
    sync::{SyncedHousehold, announce_to_pages},
};

/// The interactors of every page, sharing one session.
#[derive(Debug)]
pub struct Interactors {
    pub setup: SetupInteractors,
    pub recovery: RecoveryInteractors,
    pub recovery_notices: RecoveryNoticeInteractors,
    pub private: PrivateInteractors,
    pub pairing: PairingInteractors,
    household: &'static SyncedHousehold,
}

impl Interactors {
    fn new(app: &AppHandle) -> Self {
        let folder = app
            .path()
            .app_local_data_dir()
            .expect("the system names a folder for app data")
            .join("household");
        let keystore = KeystoreProvider::for_this_system(&app.config().identifier);
        announce_to_pages(app);
        let household = SyncedHousehold::shared(&folder, keystore.clone());
        let session = household.session.clone();
        let listeners = pairing_listeners(app);
        let on_join_answer = listeners.on_join_answer.clone();
        let pairing = PairingInteractors::new(
            &folder,
            keystore.clone(),
            session.clone(),
            RendezvousProvider::new(),
            household.sync_queue.clone(),
            listeners,
        );
        Self {
            setup: SetupInteractors::new(&folder, keystore.clone(), session.clone()),
            recovery: RecoveryInteractors::new(
                &folder,
                session.clone(),
                household.sync_queue.clone(),
                RendezvousProvider::new(),
                pairing.pending_join_approval(),
                on_join_answer,
            ),
            recovery_notices: RecoveryNoticeInteractors::new(
                &folder,
                keystore.clone(),
                session.clone(),
            ),
            private: PrivateInteractors::new(&folder, keystore, session),
            pairing,
            household,
        }
    }

    /// Looks for a household at the start of the app.
    pub fn start(&mut self) -> StartOutcome {
        self.household.start(&mut self.setup)
    }

    /// Once this device has a household: the others reach it from now on.
    pub fn start_syncing(&self) {
        self.household.start_syncing();
    }

    /// After unlocking there is more to sync than before.
    pub fn sync_after_unlocking(&self) {
        self.household.sync_queue.add(SyncTrigger::Started);
    }
}

/// Creates the interactors on first use: only then is the app fully
/// initialized on every platform. Runs one interaction at a time.
#[derive(Debug, Default)]
pub struct SharedInteractors(Mutex<Option<Interactors>>);

impl SharedInteractors {
    pub fn run<T>(&self, app: &AppHandle, interaction: impl FnOnce(&mut Interactors) -> T) -> T {
        let mut interactors: MutexGuard<'_, _> =
            self.0.lock().unwrap_or_else(PoisonError::into_inner);
        interaction(interactors.get_or_insert_with(|| Interactors::new(app)))
    }
}
