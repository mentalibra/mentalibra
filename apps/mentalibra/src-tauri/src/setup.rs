//! Commands behind the setup pages. They only call the interactors.
//!
//! `async` moves them off the UI thread: deriving the PIN key is slow.

use mentalibra_core::household::HouseholdDraft;
use mentalibra_household::setup_interactors::{CreateOutcome, StartOutcome, UnlockOutcome};
use mentalibra_store::save_error::SaveError;
use tauri::{AppHandle, State};

use crate::interactors::SharedInteractors;

#[tauri::command(async)]
pub fn start_app(app: AppHandle, interactors: State<'_, SharedInteractors>) -> StartOutcome {
    interactors.run(&app, |interactors| {
        let outcome = interactors.setup.start();
        if matches!(outcome, StartOutcome::Locked) {
            interactors.start_syncing();
        }
        outcome
    })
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
            let outcome = interactors.setup.create_household(&draft, &pin)?;
            if matches!(outcome, CreateOutcome::Created(_)) {
                interactors.start_syncing();
            }
            Ok(outcome)
        })
        .map_err(|error: SaveError| error.to_string())
}

#[tauri::command(async)]
pub fn unlock_app(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    pin: String,
) -> Result<UnlockOutcome, String> {
    interactors
        .run(&app, |interactors| {
            let outcome = interactors.setup.unlock_app(&pin)?;
            if matches!(
                outcome,
                UnlockOutcome::Ready(_) | UnlockOutcome::SheetMissing(_)
            ) {
                interactors.sync_after_start();
            }
            Ok(outcome)
        })
        .map_err(|error: SaveError| error.to_string())
}
