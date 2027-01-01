//! Commands behind the calendar page. They only call the interactors.

use mentalibra_household::{
    calendar_interactors::{CreateEventOutcome, DeleteRestOutcome},
    dialog::{
        CalendarPeriod, CalendarSummary, EventDayEditInput, EventDayKey, EventEditInput,
        EventInput, EventKey, EventSummary, SeriesRemoval,
    },
    household_events::{ChangeEventOutcome, EditEventOutcome},
};
use tauri::{AppHandle, State};

use crate::interactors::SharedInteractors;

#[tauri::command(async)]
pub fn show_calendar(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    period: CalendarPeriod,
) -> CalendarSummary {
    interactors.run(&app, |interactors| {
        interactors.calendar.show_calendar(period)
    })
}

#[tauri::command(async)]
pub fn show_deleted_events(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> Vec<EventSummary> {
    interactors.run(&app, |interactors| {
        interactors.calendar.show_deleted_events()
    })
}

#[tauri::command(async)]
pub fn create_event(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    input: EventInput,
) -> Result<CreateEventOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.calendar.create_event(input))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn edit_event(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    input: EventEditInput,
) -> Result<EditEventOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.calendar.edit_event(input))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn delete_event(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: EventKey,
) -> Result<ChangeEventOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.calendar.delete_event(&key))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn restore_event(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: EventKey,
) -> Result<ChangeEventOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.calendar.restore_event(&key))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn edit_event_day(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    input: EventDayEditInput,
) -> Result<EditEventOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.calendar.edit_event_day(input)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn delete_event_day(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: EventDayKey,
) -> Result<EditEventOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.calendar.delete_event_day(&key)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn restore_event_day(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: EventDayKey,
) -> Result<EditEventOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.calendar.restore_event_day(&key)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn edit_event_rest(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    input: EventDayEditInput,
) -> Result<EditEventOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.calendar.edit_event_rest(input)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn delete_event_rest(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    key: EventDayKey,
) -> Result<DeleteRestOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.calendar.delete_event_rest(key)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn restore_event_rest(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    removal: SeriesRemoval,
) -> Result<EditEventOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.calendar.restore_event_rest(&removal)
        })
        .map_err(|error| error.to_string())
}
