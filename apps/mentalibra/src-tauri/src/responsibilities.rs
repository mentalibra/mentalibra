//! Commands behind the page of the responsibilities. They only call the
//! interactors.

use mentalibra_household::{
    dialog::{
        AgreeOnReliefOutcome, CreateResponsibilityOutcome, HandOverInput, HandOverOutcome,
        OfferAnswerInput, ReliefInput, ResponsibilitiesSummary, ResponsibilityEditInput,
        ResponsibilityFilter, ResponsibilityInput, ResponsibilityOfferKey,
        ShowResponsibilityOutcome,
    },
    household_responsibilities::ChangeResponsibilityOutcome,
};
use tauri::{AppHandle, State};

use crate::interactors::SharedInteractors;

#[tauri::command(async)]
pub fn show_responsibilities(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    filter: ResponsibilityFilter,
) -> ResponsibilitiesSummary {
    interactors.run(&app, |interactors| {
        interactors.responsibilities.show_responsibilities(filter)
    })
}

#[tauri::command(async)]
pub fn show_responsibility(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    responsibility_id: String,
) -> ShowResponsibilityOutcome {
    interactors.run(&app, |interactors| {
        interactors
            .responsibilities
            .show_responsibility(&responsibility_id)
    })
}

#[tauri::command(async)]
pub fn create_responsibility(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    input: ResponsibilityInput,
) -> Result<CreateResponsibilityOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.responsibilities.create_responsibility(input)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn edit_responsibility(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    input: ResponsibilityEditInput,
) -> Result<ChangeResponsibilityOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.responsibilities.edit_responsibility(input)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn delete_responsibility(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    responsibility_id: String,
) -> Result<ChangeResponsibilityOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors
                .responsibilities
                .delete_responsibility(&responsibility_id)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn restore_responsibility(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    responsibility_id: String,
) -> Result<ChangeResponsibilityOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors
                .responsibilities
                .restore_responsibility(&responsibility_id)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn hand_over_responsibility(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    input: HandOverInput,
) -> Result<HandOverOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.responsibilities.hand_over_responsibility(input)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn answer_offer(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    input: OfferAnswerInput,
) -> Result<ChangeResponsibilityOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.responsibilities.answer_offer(input)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn agree_on_relief(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    input: ReliefInput,
) -> Result<AgreeOnReliefOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.responsibilities.agree_on_relief(&input)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn withdraw_offer(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: ResponsibilityOfferKey,
) -> Result<ChangeResponsibilityOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.responsibilities.withdraw_offer(&key)
        })
        .map_err(|error| error.to_string())
}
