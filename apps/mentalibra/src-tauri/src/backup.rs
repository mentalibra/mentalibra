//! Commands behind the pages that make and restore backups. They only call the
//! interactors.

use std::sync::Arc;

use mentalibra_household::{
    backup_interactors::{BackUpOutcome, BackupInteractors, ChooseFolderOutcome},
    dialog::{BackupStatus, RestoreDraft},
    restore_interactors::{OpenBackupOutcome, RestoreHouseholdOutcome},
};
use mentalibra_store::save_error::SaveError;
use tauri::{AppHandle, State};

use crate::interactors::{Interactors, SharedInteractors};

/// The other pages go on meanwhile.
fn share_backup(app: &AppHandle, interactors: &SharedInteractors) -> Arc<BackupInteractors> {
    interactors.run(app, |interactors: &mut Interactors| {
        interactors.share_backup()
    })
}

#[tauri::command(async)]
pub fn show_backup_status(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> BackupStatus {
    share_backup(&app, &interactors).show_backup_status()
}

#[tauri::command(async)]
pub fn choose_backup_folder(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> Result<ChooseFolderOutcome, String> {
    share_backup(&app, &interactors)
        .choose_backup_folder()
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn back_up_now(app: AppHandle, interactors: State<'_, SharedInteractors>) -> BackUpOutcome {
    share_backup(&app, &interactors).back_up_now()
}

#[tauri::command(async)]
pub fn dismiss_backup_notice(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> Result<(), String> {
    share_backup(&app, &interactors)
        .dismiss_backup_notice()
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn open_backup(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    bytes: Vec<u8>,
    lines: Vec<String>,
) -> OpenBackupOutcome {
    interactors.run(&app, |interactors| {
        interactors.restore.open_backup(&bytes, &lines)
    })
}

#[tauri::command(async)]
pub fn close_backup(app: AppHandle, interactors: State<'_, SharedInteractors>) {
    interactors.run(&app, |interactors| interactors.restore.close_backup());
}

#[tauri::command(async)]
pub fn restore_household(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    draft: RestoreDraft,
    pin: String,
) -> Result<RestoreHouseholdOutcome, String> {
    interactors
        .run(&app, |interactors| {
            let outcome = interactors.restore.restore_household(&draft, &pin)?;
            if matches!(outcome, RestoreHouseholdOutcome::Restored(_)) {
                interactors.start_syncing();
            }
            Ok(outcome)
        })
        .map_err(|error: SaveError| error.to_string())
}
