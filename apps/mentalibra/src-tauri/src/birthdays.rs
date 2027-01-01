//! Commands behind the page of the birthdays. They only call the interactors.

use mentalibra_household::dialog::{AddBirthdaysOutcome, BirthdayInput, BirthdayRow};
use tauri::{AppHandle, State};

use crate::interactors::SharedInteractors;

#[tauri::command(async)]
pub fn show_birthday_candidates(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> Vec<BirthdayRow> {
    interactors.run(&app, |interactors| interactors.birthdays.show_candidates())
}

#[tauri::command(async)]
pub fn add_birthdays(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    inputs: Vec<BirthdayInput>,
) -> Result<AddBirthdaysOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.birthdays.add_birthdays(inputs)
        })
        .map_err(|error| error.to_string())
}
