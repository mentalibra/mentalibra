//! Commands behind the vault page. They only call the interactors.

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
    let Some(access) = interactors.area_access() else {
        return SetUpVaultOutcome::Locked;
    };
    let generation = access.lock_generation();
    interactors.run(&app, |interactors| {
        interactors
            .vault
            .set_up_vault(&password, loss_confirmed, generation)
    })
}

#[tauri::command(async)]
pub fn open_vault(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    password: String,
) -> OpenVaultOutcome {
    let Some(access) = interactors.area_access() else {
        return OpenVaultOutcome::Locked;
    };
    let generation = access.lock_generation();
    interactors.run(&app, |interactors| {
        interactors.vault.open_vault(&password, generation)
    })
}

#[tauri::command]
pub fn lock_vault(interactors: State<'_, SharedInteractors>) {
    if let Some(access) = interactors.area_access() {
        access.lock_vault();
    }
}
