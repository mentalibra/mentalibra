//! Commands behind the page about subscribed calendars. They only call the
//! interactors.

use mentalibra_core::feed::FeedDraft;
use mentalibra_household::{
    dialog::FeedsSummary,
    feed_interactors::{PreviewFeedOutcome, RemoveFeedOutcome, SaveFeedOutcome},
};
use tauri::{AppHandle, State};

use crate::interactors::SharedInteractors;

#[tauri::command(async)]
pub fn show_feeds(app: AppHandle, interactors: State<'_, SharedInteractors>) -> FeedsSummary {
    interactors.run(&app, |interactors| interactors.feeds.show_feeds())
}

/// Waits for a server, so nothing else may wait for it.
#[tauri::command(async)]
pub fn preview_feed(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    address: String,
) -> PreviewFeedOutcome {
    let feeds = interactors.run(&app, |interactors| interactors.feeds.clone());
    feeds.preview_feed(&address)
}

#[tauri::command(async)]
pub fn save_feed(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    draft: FeedDraft,
) -> Result<SaveFeedOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.feeds.save_feed(draft))
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn remove_feed(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
    feed_id: String,
) -> Result<RemoveFeedOutcome, String> {
    interactors
        .run(&app, |interactors| interactors.feeds.remove_feed(&feed_id))
        .map_err(|error| error.to_string())
}
