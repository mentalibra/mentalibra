//! Commands behind the vault page.

use mentalibra_household::vault_interactors::{OpenVaultOutcome, SetUpVaultOutcome, VaultStatus};
use tauri::{AppHandle, State};

use crate::interactors::SharedInteractors;

#[tauri::command(async)]
pub fn vault_status(app: AppHandle, interactors: State<'_, SharedInteractors>) -> VaultStatus {
    interactors.run(&app, |interactors| interactors.vault.status())
}

#[tauri::command(async)]
pub fn set_up_vault(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    password: String,
    loss_confirmed: bool,
) -> SetUpVaultOutcome {
    interactors.run(&app, |interactors| {
        interactors.vault.set_up_vault(&password, loss_confirmed)
    })
}

#[tauri::command(async)]
pub fn open_vault(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    password: String,
) -> OpenVaultOutcome {
    interactors.run(&app, |interactors| interactors.vault.open_vault(&password))
}

#[tauri::command]
pub fn lock_vault(interactors: State<'_, SharedInteractors>) {
    lock_vault_now(&interactors);
}

pub(crate) fn lock_vault_now(interactors: &SharedInteractors) {
    if let Some(session) = interactors.session() {
        session.forget_vault();
    }
}
