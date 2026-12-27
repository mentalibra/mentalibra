//! Commands behind the page about waking this phone. They only call the
//! interactors.

use mentalibra_household::dialog::{WakeMethod, WakeMethodOutcome, WakeSettings};
use tauri::{AppHandle, State};

use crate::{interactors::SharedInteractors, wake_system::WakeSystem};

/// `None` on a computer.
#[tauri::command(async)]
pub fn show_wake_settings(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> Option<WakeSettings> {
    interactors.run(&app, |interactors| interactors.wake.show_wake_settings())
}

#[tauri::command(async)]
pub fn choose_wake_method(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    method: WakeMethod,
) -> Result<WakeMethodOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.wake.choose_wake_method(&method)
        })
        .map_err(|error| error.to_string())
}

/// Shows ntfy in a store, outside of the app.
#[tauri::command(async)]
pub fn open_wake_app_store(is_google_play: bool) {
    WakeSystem::open_store(is_google_play);
}
