//! Commands behind the settings page. They only call the interactors.

use mentalibra_core::reminder::NotificationAccess;
use mentalibra_household::dialog::{
    BackgroundSettings, ReminderSettings, ReminderSettingsEdit, SaveAutostartOutcome,
    SaveSettingsOutcome, TestReminderOutcome,
};
use mentalibra_store::save_error::SaveError;
use tauri::{AppHandle, State};

use crate::interactors::SharedInteractors;

#[tauri::command(async)]
pub fn show_reminder_settings(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> Result<ReminderSettings, String> {
    interactors
        .run(&app, |interactors| {
            // Somebody may come back from allowing it in the settings of the phone.
            interactors.plan_reminders();
            interactors.settings.show_reminder_settings()
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn save_reminder_settings(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    edit: ReminderSettingsEdit,
) -> Result<SaveSettingsOutcome, String> {
    interactors
        .run(&app, |interactors| {
            let outcome = interactors.settings.save_reminder_settings(&edit);
            // The switch of this device alone brings no change to sync.
            interactors.plan_reminders();
            outcome
        })
        .map_err(|error: SaveError| error.to_string())
}

#[tauri::command(async)]
pub fn show_background_settings(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> BackgroundSettings {
    interactors.run(&app, |interactors| {
        interactors.settings.show_background_settings()
    })
}

#[tauri::command(async)]
pub fn save_autostart(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    is_on: bool,
) -> SaveAutostartOutcome {
    interactors.run(&app, |interactors| {
        interactors.settings.save_autostart(is_on)
    })
}

/// Waits for whoever uses the device, so nothing else may wait for it.
#[tauri::command(async)]
pub fn allow_notifications(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> NotificationAccess {
    let settings = interactors.run(&app, |interactors| interactors.settings.clone());
    let access = settings.allow_notifications();
    // What could not be shown before comes now.
    interactors.run(&app, |interactors| interactors.plan_reminders());
    access
}

#[tauri::command(async)]
pub fn schedule_test_reminder(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> TestReminderOutcome {
    interactors.run(&app, |interactors| {
        interactors.settings.schedule_test_reminder()
    })
}
