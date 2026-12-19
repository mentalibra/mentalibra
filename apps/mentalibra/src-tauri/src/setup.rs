//! Commands behind the setup pages. They only call the interactors.
//!
//! `async` moves them off the UI thread: deriving the PIN key is slow.

use mentalibra_core::household::HouseholdDraft;
use mentalibra_household::setup_interactors::{CreateOutcome, StartOutcome, UnlockOutcome};
use tauri::{AppHandle, State};

use crate::interactors::SharedInteractors;

#[tauri::command(async)]
pub fn start_app(app: AppHandle, interactors: State<'_, SharedInteractors>) -> StartOutcome {
    interactors.run(&app, |interactors| interactors.setup.start())
}

#[tauri::command(async)]
pub fn create_household(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    draft: HouseholdDraft,
    pin: String,
) -> Result<CreateOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.setup.create_household(&draft, &pin)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn unlock_app(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    pin: String,
) -> Result<UnlockOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.setup.unlock_app(&pin))
        .map_err(|error| error.to_string())
}
