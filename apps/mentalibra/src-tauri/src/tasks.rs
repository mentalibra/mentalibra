//! Commands behind the task page. They only call the interactors.

use mentalibra_household::{
    dialog::{AssignmentInput, OccurrenceKey, TaskEditInput, TaskFilter, TaskInput, TasksSummary},
    household_tasks::{ChangeTaskOutcome, EditTaskOutcome},
    task_interactors::CreateTaskOutcome,
};
use tauri::{AppHandle, State};

use crate::interactors::SharedInteractors;

#[tauri::command(async)]
pub fn show_tasks(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    filter: TaskFilter,
) -> TasksSummary {
    interactors.run(&app, |interactors| interactors.tasks.show_tasks(filter))
}

#[tauri::command(async)]
pub fn create_task(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    input: TaskInput,
) -> Result<CreateTaskOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.tasks.create_task(input))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn delete_task(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: OccurrenceKey,
) -> Result<ChangeTaskOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.tasks.delete_task(&key))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn restore_task(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: OccurrenceKey,
) -> Result<ChangeTaskOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.tasks.restore_task(&key))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn complete_task(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: OccurrenceKey,
) -> Result<ChangeTaskOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.tasks.complete_task(&key))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn reopen_task(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: OccurrenceKey,
) -> Result<ChangeTaskOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.tasks.reopen_task(&key))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn assign_task(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    input: AssignmentInput,
) -> Result<ChangeTaskOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.tasks.assign_task(&input))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn edit_task(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    input: TaskEditInput,
) -> Result<EditTaskOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.tasks.edit_task(input))
        .map_err(|error| error.to_string())
}
