//! The calendars that the household subscribed to.

use mentalibra_core::{
    event::EventSource,
    event_document_mapper::EventDocumentMapper,
    feed::Feed,
    feed_document_mapper::FeedDocumentMapper,
    household::{FeedId, Timestamp},
    job_document_mapper::JobDocumentMapper,
    job_factory::JobFactory,
    visibility::Visibility,
};
use mentalibra_store::{keys::KeyedArea, save_error::SaveError};

use crate::{area_changes::AreaChanges, session::Session};

/// Keeps the feeds together with what belongs to them: the job that loads
/// each one, and its events.
#[derive(Debug, Clone)]
pub struct HouseholdFeeds {
    session: Session,
    area_changes: AreaChanges,
}

impl HouseholdFeeds {
    pub const fn new(session: Session, area_changes: AreaChanges) -> Self {
        Self {
            session,
            area_changes,
        }
    }

    /// Also works while the app is locked. None without a household.
    pub fn list(&self) -> Vec<Feed> {
        let open = self.session.read_syncable_household();
        open.map(|open| FeedDocumentMapper::list(&open.into_family_area().document))
            .unwrap_or_default()
    }

    pub fn find(&self, feed_id: FeedId) -> Option<Feed> {
        let family = self.session.read_syncable_household()?.into_family_area();
        FeedDocumentMapper::find(&family.document, feed_id)
    }

    /// Loads it at once, also after a change: the link or the persons may be
    /// other ones. Returns whether it is there now: somebody may have removed
    /// it in the meantime.
    pub fn save(&self, feed: &Feed, now: Timestamp) -> Result<bool, SaveError> {
        let is_there = |area: &_| FeedDocumentMapper::find(area, feed.feed_id).is_some();
        self.area_changes.save_new(
            |open| {
                let KeyedArea { document, key } = open.into_family_area();
                let document = FeedDocumentMapper::write(document, feed);
                if !is_there(&document) {
                    return None;
                }
                let job = JobFactory::create_for_feed(feed.feed_id, now);
                let document = JobDocumentMapper::write(document, &job);
                Some(KeyedArea { document, key })
            },
            is_there,
        )
    }

    /// Whether the feed had no events at all. The others need not hurry to
    /// hear of it.
    pub fn note_loaded(&self, feed_id: FeedId, was_empty: bool) -> Result<(), SaveError> {
        self.area_changes.save_quietly(|open| {
            let KeyedArea { document, key } = open.into_family_area();
            let stored = FeedDocumentMapper::find(&document, feed_id)?;
            if stored.was_empty == was_empty {
                return None;
            }
            let feed = Feed {
                was_empty,
                ..stored
            };
            let document = FeedDocumentMapper::write(document, &feed);
            Some(vec![KeyedArea { document, key }])
        })?;
        Ok(())
    }

    /// Removes the feed, its job and all of its events. Returns whether it was
    /// there.
    pub fn remove(&self, feed_id: FeedId, now: Timestamp) -> Result<bool, SaveError> {
        self.area_changes.save_and_commit(|open| {
            let KeyedArea { document, key } = open.into_family_area();
            FeedDocumentMapper::find(&document, feed_id)?;
            let events = EventDocumentMapper::list(&document, Visibility::Shared);
            let document = FeedDocumentMapper::mark_removed(document, feed_id, now);
            let job_id = JobFactory::find_feed_job(feed_id);
            let document = JobDocumentMapper::remove(document, job_id);
            let source = EventSource::Feed(feed_id);
            let document = events
                .into_iter()
                .filter(|entry| entry.event.source == source)
                .fold(document, |document, entry| {
                    EventDocumentMapper::remove(document, entry.event.event_id)
                });
            Some(KeyedArea { document, key })
        })
    }
}
