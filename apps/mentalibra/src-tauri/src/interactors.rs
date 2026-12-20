//! Gives the commands access to the interactors.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mentalibra_household::{
    pairing_interactors::PairingInteractors,
    private_interactors::PrivateInteractors,
    recovery_interactors::RecoveryInteractors,
    session::Session,
    setup_interactors::SetupInteractors,
    sync_interactors::SyncInteractors,
    sync_queue::{SyncPauses, SyncQueue, SyncTrigger},
};
use mentalibra_store::keystore_provider::KeystoreProvider;
use mentalibra_sync::{
    rendezvous_provider::RendezvousProvider, sync_peer_provider::SyncPeerProvider,
};
use tauri::{AppHandle, Manager};

use crate::{
    pairing::pairing_listeners,
    sync::{announce_sync, sync_in_background},
};

/// The interactors of every page, sharing one session.
#[derive(Debug)]
pub struct Interactors {
    pub setup: SetupInteractors,
    pub recovery: RecoveryInteractors,
    pub private: PrivateInteractors,
    pub pairing: PairingInteractors,
    sync: Arc<SyncInteractors>,
    sync_queue: SyncQueue,
}

impl Interactors {
    fn new(app: &AppHandle) -> Self {
        let folder = app
            .path()
            .app_local_data_dir()
            .expect("the system names a folder for app data")
            .join("household");
        let keystore = KeystoreProvider::for_this_system(&app.config().identifier);
        let session = Session::default();
        let (sync_queue, requests) = SyncQueue::new(SyncPauses::default());
        let sync = Arc::new(SyncInteractors::new(
            &folder,
            session.clone(),
            SyncPeerProvider::new(),
            sync_queue.clone(),
            announce_sync(app),
        ));
        sync_in_background(app, sync.clone(), requests);
        Self {
            setup: SetupInteractors::new(&folder, keystore.clone(), session.clone()),
            recovery: RecoveryInteractors::new(&folder, session.clone(), sync_queue.clone()),
            private: PrivateInteractors::new(&folder, keystore.clone(), session.clone()),
            pairing: PairingInteractors::new(
                &folder,
                keystore,
                session,
                RendezvousProvider::new(),
                sync_queue.clone(),
                pairing_listeners(app),
            ),
            sync,
            sync_queue,
        }
    }

    /// Once this device has a household: the others reach it from now on.
    pub fn start_syncing(&self) {
        self.sync.start_answering();
        self.sync_after_start();
    }

    /// After unlocking there is more to sync than before.
    pub fn sync_after_start(&self) {
        self.sync_queue.add(SyncTrigger::Started);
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
