//! Commands behind the page of the routines. They only call the interactors.

use mentalibra_household::{
    dialog::{
        CreateRoutineOutcome, PreviewRoutineOutcome, RoutineEditInput, RoutineFilter, RoutineInput,
        RoutinesSummary,
    },
    household_routines::ChangeRoutineOutcome,
    routine_interactors::RoutineInteractors,
};
use tauri::{AppHandle, State};

use crate::interactors::SharedInteractors;

#[tauri::command(async)]
pub fn show_routines(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    filter: RoutineFilter,
) -> RoutinesSummary {
    interactors.run(&app, |interactors| {
        interactors.routines.show_routines(filter)
    })
}

#[tauri::command(async)]
pub fn preview_routine(input: RoutineInput) -> PreviewRoutineOutcome {
    RoutineInteractors::preview_routine(input)
}

#[tauri::command(async)]
pub fn create_routine(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    input: RoutineInput,
) -> Result<CreateRoutineOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.routines.create_routine(input)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn edit_routine(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    input: RoutineEditInput,
) -> Result<ChangeRoutineOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.routines.edit_routine(input))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn delete_routine(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    routine_id: String,
) -> Result<ChangeRoutineOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.routines.delete_routine(&routine_id)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn restore_routine(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    routine_id: String,
) -> Result<ChangeRoutineOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.routines.restore_routine(&routine_id)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn decline_suggestion(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    routine_id: String,
) -> Result<ChangeRoutineOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.routines.decline_suggestion(&routine_id)
        })
        .map_err(|error| error.to_string())
}
