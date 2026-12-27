//! What is left of calendars that nobody subscribes to any more.

use std::collections::BTreeSet;

use mentalibra_core::{
    event_document_mapper::EventDocumentMapper, feed_document_mapper::FeedDocumentMapper,
    job::JobKind, job_document_mapper::JobDocumentMapper, leftover_rules::LeftoverRules,
    visibility::Visibility,
};
use mentalibra_store::keys::KeyedArea;
use tracing::warn;

use crate::area_changes::AreaChanges;

/// Cleans up after a feed was removed on one device while another one was
/// loading or changing it.
#[derive(Debug)]
pub struct DroppedCalendars {
    area_changes: AreaChanges,
}

impl DroppedCalendars {
    pub const fn new(area_changes: AreaChanges) -> Self {
        Self { area_changes }
    }

    /// Mostly there is nothing. If it fails, the next time does it.
    pub fn remove(&self) {
        let saved = self.area_changes.save_and_commit(|open| {
            let KeyedArea { document, key } = open.into_family_area();
            let feeds = FeedDocumentMapper::list(&document).into_iter();
            let feed_ids: BTreeSet<_> = feeds.map(|feed| feed.feed_id).collect();
            let mut events = EventDocumentMapper::list(&document, Visibility::Shared);
            events.retain(|entry| LeftoverRules::is_left_over(&entry.event, &feed_ids));
            let mut jobs = JobDocumentMapper::list(&document);
            jobs.retain(
                |entry| matches!(entry.job.kind, JobKind::Feed(id) if !feed_ids.contains(&id)),
            );
            if events.is_empty() && jobs.is_empty() {
                return None;
            }
            let document = events.into_iter().fold(document, |document, entry| {
                EventDocumentMapper::remove(document, entry.event.event_id)
            });
            let document = jobs.into_iter().fold(document, |document, entry| {
                JobDocumentMapper::remove(document, entry.job.job_id)
            });
            Some(KeyedArea { document, key })
        });
        if let Err(error) = saved {
            warn!("events of a removed calendar are still there: {error}");
        }
    }
}
