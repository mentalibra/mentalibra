//! Commands behind the recovery sheet page. They only call the interactors.

use mentalibra_core::household::TestLine;
use mentalibra_household::{
    dialog::{RecoveryNotices, RecoverySheet},
    recovery_interactors::{RestoreOutcome, VerifyOutcome},
};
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
pub fn advise_new_sheet(app: AppHandle, interactors: State<'_, SharedInteractors>) -> bool {
    interactors.run(&app, |interactors| interactors.recovery.advise_new_sheet())
}

#[tauri::command(async)]
pub fn show_recovery_notices(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> Result<RecoveryNotices, String> {
    interactors
        .run(&app, |interactors| {
            interactors.recovery_notices.show_recovery_notices()
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn dismiss_recovery_notices(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    sheet_joins: Vec<String>,
    dropped_devices: Vec<String>,
    sheet_id: Option<String>,
) -> Result<(), String> {
    interactors
        .run(&app, |interactors| {
            interactors.recovery_notices.dismiss_recovery_notices(
                &sheet_joins,
                &dropped_devices,
                sheet_id.as_deref(),
            )
        })
        .map_err(|error| error.to_string())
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

/// On a new device: waits for a device of the household. The answer comes as
/// a `join-answer` event, as after an invitation.
#[tauri::command(async)]
pub fn restore_family_area(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    lines: Vec<String>,
    person_name: String,
    device_name: String,
) -> RestoreOutcome {
    interactors.run(&app, |interactors| {
        interactors
            .recovery
            .restore_family_area(&lines, &person_name, &device_name)
    })
}

#[tauri::command(async)]
pub fn cancel_restoring(app: AppHandle, interactors: State<'_, SharedInteractors>) {
    interactors.run(&app, |interactors| interactors.recovery.cancel_restoring());
}
