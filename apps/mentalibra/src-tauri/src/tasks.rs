//! Commands behind the task page. They only call the interactors.

use jiff::civil::Date;
use mentalibra_core::season::SeasonChoice;
use mentalibra_household::{
    dialog::{
        AnswerChoiceInput, AnswerInput, AnswerTaskOutcome, AssignTaskOutcome, AssignmentInput,
        OccurrenceKey, PostponeTaskOutcome, TaskEditInput, TaskFilter, TaskInput,
        TaskOfferAnswerInput, TaskOfferKey, TasksSummary,
    },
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
pub fn answer_task(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    input: AnswerInput,
) -> Result<AnswerTaskOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.tasks.answer_task(input))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn choose_answer(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    input: AnswerChoiceInput,
) -> Result<AnswerTaskOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.tasks.choose_answer(&input))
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
) -> Result<AssignTaskOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.tasks.assign_task(input))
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

#[tauri::command(async)]
pub fn answer_task_offer(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    input: TaskOfferAnswerInput,
) -> Result<ChangeTaskOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.tasks.answer_task_offer(&input)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn suggest_season_date(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    choice: SeasonChoice,
) -> Date {
    interactors.run(&app, |interactors| {
        interactors.tasks.suggest_season_date(choice)
    })
}

#[tauri::command(async)]
pub fn postpone_task(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: OccurrenceKey,
) -> Result<PostponeTaskOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.tasks.postpone_task(&key))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn withdraw_task_offer(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: TaskOfferKey,
) -> Result<ChangeTaskOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.tasks.withdraw_task_offer(&key)
        })
        .map_err(|error| error.to_string())
}
