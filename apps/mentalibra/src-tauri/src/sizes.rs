//! Commands behind the page of the sizes. They only call the interactors.

use mentalibra_household::dialog::{RemoveSizeOutcome, SaveSizeOutcome, SizeInput, SizesSummary};
use tauri::{AppHandle, State};

use crate::interactors::SharedInteractors;

#[tauri::command(async)]
pub fn show_sizes(app: AppHandle, interactors: State<'_, SharedInteractors>) -> SizesSummary {
    interactors.run(&app, |interactors| interactors.sizes.show_sizes())
}

#[tauri::command(async)]
pub fn save_size(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    input: SizeInput,
) -> Result<SaveSizeOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.sizes.save_size(input))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn remove_size(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    size_id: String,
) -> Result<RemoveSizeOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.sizes.remove_size(&size_id))
        .map_err(|error| error.to_string())
}
