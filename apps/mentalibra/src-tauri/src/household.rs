//! Commands behind the household page. They only call the interactors.

use mentalibra_core::person::CaredForPersonDraft;
use mentalibra_household::{
    dialog::HouseholdMembersSummary,
    household_interactors::{AddPersonOutcome, EditPersonOutcome},
};
use tauri::{AppHandle, State};

use crate::interactors::SharedInteractors;

#[tauri::command(async)]
pub fn show_household(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> HouseholdMembersSummary {
    interactors.run(&app, |interactors| interactors.household.show_household())
}

#[tauri::command(async)]
pub fn add_cared_for_person(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    draft: CaredForPersonDraft,
) -> Result<AddPersonOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.household.add_cared_for_person(&draft)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn edit_cared_for_person(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    person_id: String,
    draft: CaredForPersonDraft,
) -> Result<EditPersonOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors
                .household
                .edit_cared_for_person(&person_id, &draft)
        })
        .map_err(|error| error.to_string())
}
