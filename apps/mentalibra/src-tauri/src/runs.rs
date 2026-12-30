//! Commands behind the page of a run. They only call the interactors.

use mentalibra_household::{
    dialog::{RunKey, RunSummary},
    household_runs::ChangeRunOutcome,
};
use tauri::{AppHandle, State};

use crate::interactors::SharedInteractors;

#[tauri::command(async)]
pub fn show_run(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: RunKey,
) -> Option<RunSummary> {
    interactors.run(&app, |interactors| interactors.runs.show_run(&key))
}

#[tauri::command(async)]
pub fn start_step(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: RunKey,
    step_id: String,
) -> Result<ChangeRunOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.runs.start_step(&key, &step_id)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn undo_step(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: RunKey,
    step_id: String,
) -> Result<ChangeRunOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.runs.undo_step(&key, &step_id)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn extend_step(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: RunKey,
    step_id: String,
    minutes: u16,
) -> Result<ChangeRunOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.runs.extend_step(&key, &step_id, minutes)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn finish_run(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: RunKey,
) -> Result<ChangeRunOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.runs.finish_run(&key))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn skip_run(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: RunKey,
) -> Result<ChangeRunOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.runs.skip_run(&key))
        .map_err(|error| error.to_string())
}
