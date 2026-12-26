//! Commands behind everything that shows updates. They only call the
//! interactors, and none of them needs a household.

use mentalibra_update::update::{InstallOutcome, UpdatePreferences, UpdateStatus};
use tauri::AppHandle;

use crate::update_system::shared_updates;

#[tauri::command(async)]
pub fn show_update_status(app: AppHandle) -> UpdateStatus {
    shared_updates(&app).show_update_status()
}

#[tauri::command(async)]
pub fn save_update_preferences(
    app: AppHandle,
    preferences: UpdatePreferences,
) -> Result<(), String> {
    let is_saved = shared_updates(&app).save_update_preferences(preferences);
    is_saved
        .then_some(())
        .ok_or_else(|| "the update settings could not be kept".into())
}

#[tauri::command(async)]
pub fn check_for_updates(app: AppHandle) -> UpdateStatus {
    shared_updates(&app).check_for_updates()
}

/// Waits until the system has taken over. Usually it ends this app.
#[tauri::command(async)]
pub fn install_update(app: AppHandle) -> InstallOutcome {
    shared_updates(&app).install_update()
}
