//! Commands behind the pairing page. They only call the interactors.

use mentalibra_household::dialog::DeviceSummary;
use tauri::{AppHandle, State};

use crate::interactors::SharedInteractors;

#[tauri::command(async)]
pub fn show_devices(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> Vec<DeviceSummary> {
    interactors.run(&app, |interactors| interactors.pairing.show_devices())
}
