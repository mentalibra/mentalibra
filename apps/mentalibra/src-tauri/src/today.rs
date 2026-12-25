//! Command behind the page of today. It only calls the interactor.

use mentalibra_household::dialog::TodaySummary;
use tauri::{AppHandle, State};

use crate::interactors::SharedInteractors;

#[tauri::command(async)]
pub fn show_today(app: AppHandle, interactors: State<'_, SharedInteractors>) -> TodaySummary {
    interactors.run(&app, |interactors| interactors.today.show_today())
}
