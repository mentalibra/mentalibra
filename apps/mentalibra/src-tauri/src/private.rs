//! Commands behind the private page. They only call the interactors.

use mentalibra_household::private_interactors::OpenPrivateOutcome;
use tauri::{AppHandle, State};

use crate::{interactors::SharedInteractors, sync::SyncedHousehold};

#[tauri::command(async)]
pub fn open_private_area(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    pin: String,
) -> Result<OpenPrivateOutcome, String> {
    interactors
        .run(&app, |interactors| {
            let outcome = interactors.private.open_private_area(&pin);
            // Does nothing if it is still closed.
            interactors.tidy_up();
            interactors.merge_inbox();
            // Now it is known when private entries are.
            interactors.plan_reminders();
            outcome
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn lock_private_area(app: AppHandle, interactors: State<'_, SharedInteractors>) {
    SyncedHousehold::plan_before_lock();
    if let Some(access) = interactors.area_access() {
        access.lock_private_area();
    }
    interactors.run(&app, |_| {
        if let Some(access) = interactors.area_access() {
            access.finish_private_area_lock();
        }
    });
}
