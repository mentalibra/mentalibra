//! Commands behind the page with the plan of a week. They only call the
//! interactors and the print dialog.

use mentalibra_household::dialog::{
    ChooseSymbolOutcome, SymbolChoice, WeekPlanChoice, WeekPlanSummary,
};
use tauri::{AppHandle, State, WebviewWindow};

use crate::{
    interactors::SharedInteractors,
    print_dialog::{PrintDialog, PrintOutcome},
};

#[tauri::command(async)]
pub fn show_week_plan(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    choice: WeekPlanChoice,
) -> WeekPlanSummary {
    interactors.run(&app, |interactors| {
        interactors.week_plan.show_week_plan(choice)
    })
}

#[tauri::command(async)]
pub fn choose_symbol(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    choice: SymbolChoice,
) -> Result<ChooseSymbolOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.week_plan.choose_symbol(choice)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn print_week_plan(window: WebviewWindow, title: String) -> PrintOutcome {
    PrintDialog::open(&window, title)
}
