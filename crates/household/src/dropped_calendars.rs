//! What is left of calendars that nobody subscribes to any more.

use std::collections::BTreeSet;

use mentalibra_core::{
    event::EventSource,
    event_document_mapper::EventDocumentMapper,
    feed_document_mapper::FeedDocumentMapper,
    household::{AreaDocument, FeedId, InboxEntryId, JobId},
    inbox_document_mapper::InboxDocumentMapper,
    job::JobKind,
    job_document_mapper::JobDocumentMapper,
    leftover_rules::LeftoverRules,
    visibility::Visibility,
};
use mentalibra_store::keys::KeyedArea;
use tracing::warn;

use crate::{area_changes::AreaChanges, session::OpenHousehold};

/// Cleans up after a feed was removed on one device while another one was
/// loading or changing it, and removes the events of private feeds.
#[derive(Debug, Clone)]
pub struct DroppedCalendars {
    area_changes: AreaChanges,
}

impl DroppedCalendars {
    pub const fn new(area_changes: AreaChanges) -> Self {
        Self { area_changes }
    }

    /// Mostly there is nothing. If it fails, the next time does it. Private
    /// events have to wait until their area is open.
    pub fn remove(&self) {
        for remove in [remove_shared, remove_waiting, remove_private] {
            if let Err(error) = self.area_changes.save_and_commit(remove) {
                warn!("events of a removed calendar are still there: {error}");
            }
        }
    }
}

fn remove_shared(open: OpenHousehold) -> Option<KeyedArea> {
    let KeyedArea { document, key } = open.into_family_area();
    let feed_ids = list_feed_ids(&document, Visibility::Shared);
    let mut events = EventDocumentMapper::list(&document, Visibility::Shared);
    events.retain(|entry| LeftoverRules::is_left_over(&entry.event, &feed_ids));
    let jobs = list_jobs(&document, &feed_ids);
    if events.is_empty() && jobs.is_empty() {
        return None;
    }
    let document = events.into_iter().fold(document, |document, entry| {
        EventDocumentMapper::remove(document, entry.event.event_id)
    });
    let document = jobs.into_iter().fold(document, JobDocumentMapper::remove);
    Some(KeyedArea { document, key })
}

/// What was fetched for a private feed and never taken over.
fn remove_waiting(open: OpenHousehold) -> Option<KeyedArea> {
    let KeyedArea { document, key } = open.into_background_area()?;
    let feed_ids = list_feed_ids(&document, Visibility::Private);
    let jobs = list_jobs(&document, &feed_ids);
    let entries = InboxDocumentMapper::list(&document).into_iter();
    let entries = entries.filter_map(|entry| entry.sealed);
    let waiting: BTreeSet<InboxEntryId> = entries
        .filter(|entry| matches!(entry.source, EventSource::Feed(id) if !feed_ids.contains(&id)))
        .map(|entry| entry.entry_id)
        .collect();
    if waiting.is_empty() && jobs.is_empty() {
        return None;
    }
    let document = InboxDocumentMapper::remove(document, waiting);
    let document = jobs.into_iter().fold(document, JobDocumentMapper::remove);
    Some(KeyedArea { document, key })
}

/// The events of private feeds that were removed.
fn remove_private(open: OpenHousehold) -> Option<KeyedArea> {
    let background_id = open.keyring.background.as_ref()?.area_key.area_id;
    let mut documents = open.documents.iter();
    let background = documents.find(|area| area.area_id == background_id)?;
    let removed_ids = FeedDocumentMapper::list_removed(background);
    let KeyedArea { document, key } = open.into_private_area()?;
    let mut applied = FeedDocumentMapper::list_applied(&document);
    applied.retain(|feed_id| removed_ids.contains(feed_id));
    let mut events = EventDocumentMapper::list(&document, Visibility::Private);
    events.retain(|entry| LeftoverRules::is_of_removed_feed(&entry.event, &removed_ids));
    if events.is_empty() && applied.is_empty() {
        return None;
    }
    let document = events.into_iter().fold(document, |document, entry| {
        EventDocumentMapper::remove(document, entry.event.event_id)
    });
    let applied = applied.into_iter();
    let document = applied.fold(document, FeedDocumentMapper::remove_applied_version);
    Some(KeyedArea { document, key })
}

fn list_feed_ids(area: &AreaDocument, visibility: Visibility) -> BTreeSet<FeedId> {
    let feeds = FeedDocumentMapper::list(area, visibility).into_iter();
    feeds.map(|feed| feed.feed_id).collect()
}

/// The jobs of feeds that are not there.
fn list_jobs(area: &AreaDocument, feed_ids: &BTreeSet<FeedId>) -> Vec<JobId> {
    let jobs = JobDocumentMapper::list(area).into_iter();
    jobs.filter(|entry| matches!(entry.job.kind, JobKind::Feed(id) if !feed_ids.contains(&id)))
        .map(|entry| entry.job.job_id)
        .collect()
}
