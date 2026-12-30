//! Commands behind the pages that make and restore backups. They only call the
//! interactors.

use std::sync::Arc;

use base64::{Engine, engine::general_purpose::STANDARD};
use mentalibra_core::household::TestLine;
use mentalibra_household::{
    backup_interactors::{
        BackUpOutcome, BackupInteractors, ChooseFolderOutcome, CreatePersonalSheetOutcome,
        VerifyPersonalSheetOutcome,
    },
    dialog::{BackupStatus, RestoreDraft},
    restore_interactors::{
        OpenBackupOutcome, OpenPrivatePartOutcome, RecoverEntriesOutcome, RestoreHouseholdOutcome,
    },
};
use mentalibra_store::{
    backup::BackupFileProblem, backup_codec::MAX_FILE_BYTES, save_error::SaveError,
};
use tauri::{AppHandle, State};

use crate::interactors::{Interactors, SharedInteractors};

/// As Base64, the largest backup has this many characters. Anything longer is
/// not even decoded.
const LONGEST_CONTENT: usize = MAX_FILE_BYTES.div_ceil(3) * 4;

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
pub fn create_personal_sheet(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> CreatePersonalSheetOutcome {
    share_backup(&app, &interactors).create_personal_sheet()
}

#[tauri::command(async)]
pub fn verify_personal_sheet(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    line: TestLine,
) -> Result<VerifyPersonalSheetOutcome, String> {
    share_backup(&app, &interactors)
        .verify_personal_sheet(&line)
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn open_backup(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    content: String,
    lines: Vec<String>,
) -> Result<OpenBackupOutcome, String> {
    if content.len() > LONGEST_CONTENT {
        return Ok(OpenBackupOutcome::Unreadable(BackupFileProblem::Damaged));
    }
    let bytes = STANDARD
        .decode(content)
        .map_err(|error| error.to_string())?;
    Ok(interactors.run(&app, |interactors| {
        interactors.restore.open_backup(&bytes, &lines)
    }))
}

#[tauri::command(async)]
pub fn open_private_part(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    former_member_id: String,
    lines: Vec<String>,
) -> OpenPrivatePartOutcome {
    interactors.run(&app, |interactors| {
        interactors
            .restore
            .open_private_part(&former_member_id, &lines)
    })
}

#[tauri::command(async)]
pub fn recover_private_entries(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> Result<RecoverEntriesOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.restore.recover_private_entries()
        })
        .map_err(|error| error.to_string())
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
