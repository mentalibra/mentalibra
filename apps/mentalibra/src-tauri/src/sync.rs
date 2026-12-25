//! Runs the sync in the background and tells the open page about it.
//!
//! The app and Android's background job live in the same process and share
//! one household. Two of them would overwrite each other's files.

use std::{
    path::Path,
    sync::{Arc, Mutex, OnceLock, PoisonError},
    thread,
};

use mentalibra_household::{
    dialog::{DeviceSummary, HouseholdSummary, SyncNoticeSummary},
    pending_join_approval::PendingJoinApproval,
    recovery_interactors::RecoveryInteractors,
    session::Session,
    setup_interactors::{SetupInteractors, StartOutcome},
    sync_interactors::SyncInteractors,
    sync_notices::SyncNotices,
    sync_queue::{SyncPauses, SyncQueue, SyncRequests, SyncTrigger},
};
use mentalibra_store::keystore_provider::KeystoreProvider;
use mentalibra_sync::{
    rendezvous_provider::RendezvousProvider, sync_peer_provider::SyncPeerProvider,
};
use tauri::{AppHandle, Emitter, State};

use crate::interactors::SharedInteractors;

static HOUSEHOLD: OnceLock<SyncedHousehold> = OnceLock::new();

/// Missing while only the background job runs.
static PAGES: OnceLock<AppHandle> = OnceLock::new();

/// The household of this process and everything that keeps it in sync.
#[derive(Debug)]
pub struct SyncedHousehold {
    pub session: Session,
    pub sync_queue: SyncQueue,
    pub notices: SyncNotices,
    sync: Arc<SyncInteractors>,
    /// Android's one-time sync lets recovering devices in by itself.
    #[cfg(target_os = "android")]
    recovery: Arc<RecoveryInteractors>,
    /// Loading locks the household, so only one may do it at a time.
    loading: Mutex<()>,
}

impl SyncedHousehold {
    /// The one household of this process, kept in `folder`.
    pub fn shared(folder: &Path, keystore: KeystoreProvider) -> &'static Self {
        HOUSEHOLD.get_or_init(|| Self::new(folder, keystore))
    }

    fn new(folder: &Path, keystore: KeystoreProvider) -> Self {
        let session = Session::default();
        let (sync_queue, requests) = SyncQueue::new(SyncPauses::default());
        let notices = SyncNotices::default();
        let sync = Arc::new(SyncInteractors::new(
            folder,
            keystore.clone(),
            session.clone(),
            SyncPeerProvider::new(),
            sync_queue.clone(),
            notices.clone(),
            Arc::new(|household| announce(&household)),
        ));
        // Lets in devices that hold the recovery sheet, also while locked.
        let recovery = Arc::new(RecoveryInteractors::new(
            folder,
            keystore,
            session.clone(),
            sync_queue.clone(),
            notices.clone(),
            RendezvousProvider::new(),
            PendingJoinApproval::default(),
            Arc::new(|_| {}),
        ));
        sync_in_background(sync.clone(), recovery.clone(), requests);
        Self {
            session,
            sync_queue,
            notices,
            sync,
            #[cfg(target_os = "android")]
            recovery,
            loading: Mutex::default(),
        }
    }

    /// Looks for a household at the start of the app.
    pub fn start(&self, setup: &mut SetupInteractors) -> StartOutcome {
        let _loading = self.loading.lock().unwrap_or_else(PoisonError::into_inner);
        let outcome = setup.start();
        if matches!(outcome, StartOutcome::Locked) {
            self.start_syncing();
        }
        outcome
    }

    /// Once this device has a household: the others reach it from now on.
    pub fn start_syncing(&self) {
        self.sync.start_answering();
        self.sync_queue.add(SyncTrigger::Started);
    }

    /// What keeps the devices from staying in sync right now.
    pub fn list_notices(&self) -> Vec<SyncNoticeSummary> {
        self.sync.list_notices()
    }

    /// Syncs once without any page and waits until it is done. Returns
    /// whether this device has a household.
    #[cfg(target_os = "android")]
    pub fn sync_once(&self, setup: &mut SetupInteractors) -> bool {
        {
            let _loading = self.loading.lock().unwrap_or_else(PoisonError::into_inner);
            // Already loaded if the app ran before. Loading again would lock it.
            if self.session.read_syncable_household().is_none() {
                setup.start();
                self.sync.start_answering();
            }
        }
        self.sync.check_network();
        let synced = self.sync.sync_changes(SyncTrigger::Scheduled).is_some();
        // A device that waits with the recovery sheet also gets in from here.
        if let Some(device) = self.recovery.approve_by_recovery_sheet() {
            announce_recovered(&device);
        }
        synced
    }

    /// Called whenever Android has another network.
    #[cfg(target_os = "android")]
    pub fn check_network() {
        if let Some(household) = HOUSEHOLD.get() {
            household.sync.check_network();
        }
    }
}

#[tauri::command(async)]
pub fn list_sync_notices(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> Vec<SyncNoticeSummary> {
    interactors.run(&app, |interactors| interactors.list_sync_notices())
}

/// Passes what other devices bring on to the pages.
pub fn announce_to_pages(app: &AppHandle) {
    let _ = PAGES.set(app.clone());
}

/// Syncs whenever it is time, for as long as the process runs. Does not block
/// the interactions of the pages.
fn sync_in_background(
    sync: Arc<SyncInteractors>,
    recovery: Arc<RecoveryInteractors>,
    requests: SyncRequests,
) {
    thread::Builder::new()
        .name("sync-queue".into())
        .spawn(move || {
            while let Some(trigger) = requests.wait_for_next() {
                if let Some(household) = sync.sync_changes(trigger) {
                    announce(&household);
                }
                approve_in_background(recovery.clone());
            }
        })
        .expect("the system can start a thread");
}

/// Calls a device that may wait with the recovery sheet, without holding up
/// the next sync. A call that still runs makes this one end at once.
fn approve_in_background(recovery: Arc<RecoveryInteractors>) {
    let started = thread::Builder::new()
        .name("recovery-call".into())
        .spawn(move || {
            if let Some(device) = recovery.approve_by_recovery_sheet() {
                announce_recovered(&device);
            }
        });
    if let Err(error) = started {
        eprintln!("no call for a recovering device: {error}");
    }
}

fn announce_recovered(device: &DeviceSummary) {
    if let Some(app) = PAGES.get() {
        let _ = app.emit("device-recovered", device);
    }
}

fn announce(household: &HouseholdSummary) {
    if let Some(app) = PAGES.get() {
        // Without a page there is nothing to refresh.
        let _ = app.emit("household-synced", household);
    }
}
