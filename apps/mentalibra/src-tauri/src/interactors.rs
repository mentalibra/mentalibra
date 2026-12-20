//! Gives the commands access to the interactors.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mentalibra_household::{
    pairing_interactors::{PairingInteractors, PairingListeners},
    private_interactors::PrivateInteractors,
    recovery_interactors::RecoveryInteractors,
    session::Session,
    setup_interactors::SetupInteractors,
};
use mentalibra_store::keystore_provider::KeystoreProvider;
use mentalibra_sync::rendezvous_provider::RendezvousProvider;
use tauri::{AppHandle, Manager};

/// The interactors of every page, sharing one session.
#[derive(Debug)]
pub struct Interactors {
    pub setup: SetupInteractors,
    pub recovery: RecoveryInteractors,
    pub private: PrivateInteractors,
    pub pairing: PairingInteractors,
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
        Self {
            setup: SetupInteractors::new(&folder, keystore.clone(), session.clone()),
            recovery: RecoveryInteractors::new(&folder, session.clone()),
            private: PrivateInteractors::new(&folder, keystore, session.clone()),
            pairing: PairingInteractors::new(
                &folder,
                session,
                RendezvousProvider::new(),
                pairing_listeners(),
            ),
        }
    }
}

/// The pages neither invite nor join yet, so nothing arrives. They start to
/// listen once a new device can finish joining (#68).
fn pairing_listeners() -> PairingListeners {
    PairingListeners {
        on_join_request: Arc::new(|_| {}),
        on_join_answer: Arc::new(|_| {}),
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
