//! Commands behind the setup pages. They only call the interactors.

use std::sync::{Mutex, PoisonError};

use mentalibra_core::household::HouseholdDraft;
use mentalibra_household::setup_interactors::{
    CreateOutcome, SetupInteractors, StartOutcome, UnlockOutcome,
};
use mentalibra_store::keystore_provider::KeystoreProvider;
use tauri::{AppHandle, Manager, State};

/// The setup interactions, created on first use: only then is the app fully
/// initialized on every platform.
#[derive(Debug, Default)]
pub struct Setup(Mutex<Option<SetupInteractors>>);

// `async` moves the commands off the UI thread: deriving the PIN key is slow.

#[tauri::command(async)]
pub fn start_app(app: AppHandle, setup: State<'_, Setup>) -> StartOutcome {
    with_interactors(&app, &setup, SetupInteractors::start)
}

#[tauri::command(async)]
pub fn create_household(
    app: AppHandle,
    setup: State<'_, Setup>,
    draft: HouseholdDraft,
    pin: String,
) -> Result<CreateOutcome, String> {
    with_interactors(&app, &setup, |interactors| {
        interactors
            .create_household(&draft, &pin)
            .map_err(|error| error.to_string())
    })
}

#[tauri::command(async)]
pub fn unlock_app(app: AppHandle, setup: State<'_, Setup>, pin: String) -> UnlockOutcome {
    with_interactors(&app, &setup, |interactors| interactors.unlock_app(&pin))
}

fn with_interactors<T>(
    app: &AppHandle,
    setup: &Setup,
    interaction: impl FnOnce(&mut SetupInteractors) -> T,
) -> T {
    let mut interactors = setup.0.lock().unwrap_or_else(PoisonError::into_inner);
    interaction(interactors.get_or_insert_with(|| {
        let folder = app
            .path()
            .app_local_data_dir()
            .expect("the system names a folder for app data")
            .join("household");
        SetupInteractors::new(
            &folder,
            KeystoreProvider::for_this_system(&app.config().identifier),
        )
    }))
}
