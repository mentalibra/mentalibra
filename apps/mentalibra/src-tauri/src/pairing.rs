//! Commands behind the pairing pages. They only call the interactors.
//!
//! What the network brings reaches the pages as events.

use std::sync::Arc;

use mentalibra_household::{
    dialog::{
        DeviceSummary, DisputedRemovalSummary, RemovalDecision, ShareableHouseholdInvitation,
    },
    pairing_interactors::{
        AcceptOutcome, AgreeOutcome, ConfirmOutcome, FinishOutcome, InviteFormerOutcome,
        JoinOutcome, PairingListeners, RemoveOutcome,
    },
};
use mentalibra_store::save_error::SaveError;
use tauri::{AppHandle, Emitter, State};

use crate::interactors::SharedInteractors;

/// Passes requests and answers on to the pages.
pub fn pairing_listeners(app: &AppHandle) -> PairingListeners {
    let on_request = app.clone();
    let on_answer = app.clone();
    PairingListeners {
        on_join_request: Arc::new(move |request| {
            // Without a page nobody can decide, so there is nothing to do.
            let _ = on_request.emit("join-request", request);
        }),
        on_join_answer: Arc::new(move |answer| {
            let _ = on_answer.emit("join-answer", answer);
        }),
    }
}

#[tauri::command(async)]
pub fn show_devices(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> Vec<DeviceSummary> {
    interactors.run(&app, |interactors| interactors.pairing.show_devices())
}

#[tauri::command(async)]
pub fn remove_devices(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    device_ids: Vec<String>,
) -> Result<RemoveOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.pairing.remove_devices(&device_ids)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn show_disputed_removals(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> Vec<DisputedRemovalSummary> {
    interactors.run(&app, |interactors| {
        interactors.pairing.show_disputed_removals()
    })
}

#[tauri::command(async)]
pub fn decide_removals(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    decisions: Vec<RemovalDecision>,
) -> Result<Vec<DisputedRemovalSummary>, String> {
    interactors
        .run(&app, |interactors| {
            interactors.pairing.decide_removals(&decisions)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn invite_own_device(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> ShareableHouseholdInvitation {
    interactors.run(&app, |interactors| interactors.pairing.invite_own_device())
}

#[tauri::command(async)]
pub fn invite_person(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    name: String,
) -> ShareableHouseholdInvitation {
    interactors.run(&app, |interactors| interactors.pairing.invite_person(&name))
}

#[tauri::command(async)]
pub fn invite_former_member(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    member_id: String,
) -> InviteFormerOutcome {
    interactors.run(&app, |interactors| {
        interactors.pairing.invite_former_member(&member_id)
    })
}

#[tauri::command(async)]
pub fn join_with_code(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    invitation_code: String,
    device_name: String,
) -> JoinOutcome {
    interactors.run(&app, |interactors| {
        interactors
            .pairing
            .join_with_code(&invitation_code, &device_name)
    })
}

#[tauri::command(async)]
pub fn agree_to_offer(app: AppHandle, interactors: State<'_, SharedInteractors>) -> AgreeOutcome {
    interactors.run(&app, |interactors| interactors.pairing.agree_to_offer())
}

#[tauri::command(async)]
pub fn confirm_join(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    request_id: u32,
    typed_number: String,
) -> Result<ConfirmOutcome, String> {
    interactors
        .run(&app, |interactors| {
            interactors.pairing.confirm_join(request_id, &typed_number)
        })
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn reject_join(app: AppHandle, interactors: State<'_, SharedInteractors>, request_id: u32) {
    interactors.run(&app, |interactors| {
        interactors.pairing.reject_join(request_id);
    });
}

#[tauri::command(async)]
pub fn cancel_joining(app: AppHandle, interactors: State<'_, SharedInteractors>) {
    interactors.run(&app, |interactors| interactors.pairing.cancel_joining());
}

#[tauri::command(async)]
pub fn accept_join_approval(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    approval_id: String,
) -> AcceptOutcome {
    interactors.run(&app, |interactors| {
        interactors.pairing.accept_join_approval(&approval_id)
    })
}

#[tauri::command(async)]
pub fn finish_joining(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    pin: String,
    approval_id: String,
) -> Result<FinishOutcome, String> {
    interactors
        .run(&app, |interactors| {
            let outcome = interactors.pairing.finish_joining(&pin, &approval_id)?;
            if matches!(outcome, FinishOutcome::Finished(_)) {
                interactors.start_syncing();
            }
            Ok(outcome)
        })
        .map_err(|error: SaveError| error.to_string())
}
