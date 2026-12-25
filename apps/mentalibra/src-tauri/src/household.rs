//! Commands behind the household page. They only call the interactors.

use mentalibra_household::dialog::HouseholdMembersSummary;
use tauri::{AppHandle, State};

use crate::interactors::SharedInteractors;

#[tauri::command(async)]
pub fn show_household(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> HouseholdMembersSummary {
    interactors.run(&app, |interactors| interactors.household.show_household())
}
