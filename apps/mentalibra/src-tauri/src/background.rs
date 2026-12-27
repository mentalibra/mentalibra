//! Commands behind the page about the work in the background. They only call
//! the interactors.

use mentalibra_core::{
    household::JobId,
    job::{BackgroundSummary, JobTrigger},
};
use tauri::{AppHandle, State};

use crate::interactors::SharedInteractors;

#[tauri::command(async)]
pub fn show_background_work(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> BackgroundSummary {
    interactors.run(&app, |interactors| interactors.show_background_work())
}

/// Runs it as soon as possible. The page hears of it when it is done.
#[tauri::command(async)]
pub fn request_job(app: AppHandle, interactors: State<'_, SharedInteractors>, job_id: String) {
    if let Some(job_id) = JobId::parse(&job_id) {
        interactors.run(&app, |interactors| {
            interactors.request_job(JobTrigger::Requested(job_id));
        });
    }
}
