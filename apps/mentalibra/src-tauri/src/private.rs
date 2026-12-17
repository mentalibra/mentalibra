//! Commands behind the private page. They only call the interactors.

use mentalibra_household::private_interactors::OpenPrivateOutcome;
use tauri::{AppHandle, State};

use crate::interactors::SharedInteractors;

#[tauri::command(async)]
pub fn open_private_area(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    pin: String,
) -> Result<OpenPrivateOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.private.open_private_area(&pin)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn lock_private_area(app: AppHandle, interactors: State<'_, SharedInteractors>) {
    interactors.run(&app, |interactors| interactors.private.lock_private_area());
}
