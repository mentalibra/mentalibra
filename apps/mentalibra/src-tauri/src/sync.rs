//! Runs the sync in the background and tells the open page about it.

use std::{sync::Arc, thread};

use mentalibra_household::{
    dialog::HouseholdSummary,
    sync_interactors::{SyncInteractors, SyncListener},
    sync_queue::SyncRequests,
};
use tauri::{AppHandle, Emitter};

/// Passes the household on to the page after another device has synced.
pub fn announce_sync(app: &AppHandle) -> SyncListener {
    let app = app.clone();
    Arc::new(move |household| announce(&app, &household))
}

/// Syncs whenever it is time, for as long as the app runs. Does not block the
/// interactions of the pages.
pub fn sync_in_background(app: &AppHandle, sync: Arc<SyncInteractors>, requests: SyncRequests) {
    let app = app.clone();
    thread::Builder::new()
        .name("sync-queue".into())
        .spawn(move || {
            while let Some(trigger) = requests.wait_for_next() {
                if let Some(household) = sync.sync_changes(trigger) {
                    announce(&app, &household);
                }
            }
        })
        .expect("the system can start a thread");
}

fn announce(app: &AppHandle, household: &HouseholdSummary) {
    // Without a page there is nothing to refresh.
    let _ = app.emit("household-synced", household);
}
