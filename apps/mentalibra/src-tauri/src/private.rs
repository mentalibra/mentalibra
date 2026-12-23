//! Commands behind the private page. They only call the interactors.

use mentalibra_household::private_interactors::OpenPrivateOutcome;
use tauri::{AppHandle, State};

use crate::interactors::SharedInteractors;

#[tauri::command(async)]
pub fn open_private_area(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    pin: String,
) -> Result<OpenPrivateOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.private.open_private_area(&pin)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn lock_private_area(app: AppHandle, interactors: State<'_, SharedInteractors>) {
    lock_private_area_now(&interactors);
    interactors.run(&app, |_| {
        // An earlier private-area opening could finish while we were waiting.
        if let Some(session) = interactors
            .session()
            .filter(|session| session.is_private_area_open())
        {
            session.forget_private_area();
        }
    });
}

pub(crate) fn lock_private_area_now(interactors: &SharedInteractors) {
    if let Some(session) = interactors.session() {
        session.forget_private_area();
    }
}
