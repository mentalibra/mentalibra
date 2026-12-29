//! Commands behind the pages of the lists. They only call the interactors.

use mentalibra_household::{
    dialog::{
        CopyListOutcome, CreateListOutcome, ItemEditInput, ItemInput, ItemKey, ListFilter,
        ListInput, ListKey, ListReset, ListSummary, ListsSummary, ResetListOutcome, ShoppingFilter,
        ShoppingSummary, TaskInput,
    },
    household_lists::{ChangeListOutcome, TurnIntoTaskOutcome},
};
use tauri::{AppHandle, State};

use crate::interactors::SharedInteractors;

#[tauri::command(async)]
pub fn show_lists(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    filter: ListFilter,
) -> ListsSummary {
    interactors.run(&app, |interactors| interactors.lists.show_lists(filter))
}

#[tauri::command(async)]
pub fn show_list(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: ListKey,
) -> Option<ListSummary> {
    interactors.run(&app, |interactors| interactors.lists.show_list(&key))
}

#[tauri::command(async)]
pub fn show_shopping(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    filter: ShoppingFilter,
) -> ShoppingSummary {
    interactors.run(&app, |interactors| interactors.lists.show_shopping(&filter))
}

#[tauri::command(async)]
pub fn create_list(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    input: ListInput,
) -> Result<CreateListOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.lists.create_list(input))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn rename_list(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: ListKey,
    name: String,
) -> Result<ChangeListOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.lists.rename_list(&key, &name)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn delete_list(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: ListKey,
) -> Result<ChangeListOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.lists.delete_list(&key))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn restore_list(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: ListKey,
) -> Result<ChangeListOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.lists.restore_list(&key))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn add_list_item(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: ListKey,
    input: ItemInput,
) -> Result<ChangeListOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.lists.add_list_item(&key, input)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn edit_list_item(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    input: ItemEditInput,
) -> Result<ChangeListOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.lists.edit_list_item(input))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn check_off_list_item(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: ItemKey,
) -> Result<ChangeListOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.lists.check_off_list_item(&key)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn uncheck_list_item(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: ItemKey,
) -> Result<ChangeListOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.lists.uncheck_list_item(&key)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn remove_list_item(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: ItemKey,
) -> Result<ChangeListOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.lists.remove_list_item(&key))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn turn_item_into_task(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: ItemKey,
    input: TaskInput,
) -> Result<TurnIntoTaskOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.lists.turn_item_into_task(&key, input)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn reset_list(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: ListKey,
) -> Result<ResetListOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.lists.reset_list(&key))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn undo_list_reset(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: ListKey,
    reset: ListReset,
) -> Result<ChangeListOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.lists.undo_list_reset(&key, reset)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn copy_list(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: ListKey,
    name: String,
) -> Result<CopyListOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.lists.copy_list(&key, &name))
        .map_err(|error| error.to_string())
}
