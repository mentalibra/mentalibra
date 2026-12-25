//! Commands behind the task page. They only call the interactors.

use mentalibra_household::{
    dialog::{TaskFilter, TaskInput, TasksSummary},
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
