//! Commands behind the recovery sheet page. They only call the interactors.

use mentalibra_core::household::TestLine;
use mentalibra_household::{dialog::RecoverySheet, recovery_interactors::VerifyOutcome};
use tauri::{AppHandle, State};

use crate::interactors::SharedInteractors;

#[tauri::command(async)]
pub fn create_recovery_sheet(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> RecoverySheet {
    interactors.run(&app, |interactors| {
        interactors.recovery.create_recovery_sheet()
    })
}

#[tauri::command(async)]
pub fn verify_test_line(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    line: TestLine,
) -> Result<VerifyOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.recovery.verify_test_line(&line)
        })
        .map_err(|error| error.to_string())
}
