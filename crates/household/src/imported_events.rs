//! What other calendars bring into the household.

use mentalibra_core::{
    event_document_mapper::EventDocumentMapper,
    event_import::{EventImport, ImportResult},
    feed::{Feed, ImportBatch},
    feed_document_mapper::FeedDocumentMapper,
    household::{AreaDocument, Timestamp},
    visibility::Visibility,
};
use mentalibra_store::{keys::KeyedArea, save_error::SaveError};

use crate::{area_changes::AreaChanges, household_feeds::HouseholdFeeds};

/// Keeps the events of a feed as the feed has them.
#[derive(Debug, Clone)]
pub struct ImportedEvents {
    area_changes: AreaChanges,
}

impl ImportedEvents {
    pub const fn new(area_changes: AreaChanges) -> Self {
        Self { area_changes }
    }

    /// Writes what is different, all of it at once. Nothing if the feed was
    /// removed in the meantime. Returns whether anything changed.
    ///
    /// For a shared feed only: everybody sees its events.
    pub fn save(&self, batch: ImportBatch, now: Timestamp) -> Result<bool, SaveError> {
        self.area_changes.save_and_commit(|open| {
            let KeyedArea { document, key } = open.into_family_area();
            FeedDocumentMapper::find(&document, batch.feed_id, Visibility::Shared)?;
            let stored = EventDocumentMapper::list(&document, Visibility::Shared);
            let result = EventImport::run(stored, batch, Visibility::Shared, now);
            if result == ImportResult::default() {
                return None;
            }
            let document = write_result(document, result);
            Some(KeyedArea { document, key })
        })
    }

    /// The same for what the private `feed` brought in this version. Returns
    /// whether the private area has all of it now. Nothing happens if it was
    /// closed since the content was read, or if the feed is a different one by
    /// now: a newer version may be there already.
    pub fn save_private(
        &self,
        feed: &Feed,
        batch: ImportBatch,
        version: &str,
        now: Timestamp,
    ) -> Result<bool, SaveError> {
        let mut is_there = false;
        self.area_changes.save_and_commit(|open| {
            let feeds = HouseholdFeeds::list_private(&open)?;
            let mut feeds = feeds.into_iter();
            let applied = feeds.find(|private| private.feed == *feed)?;
            let KeyedArea { document, key } = open.into_private_area()?;
            is_there = true;
            let stored = EventDocumentMapper::list(&document, Visibility::Private);
            let result = EventImport::run(stored, batch, Visibility::Private, now);
            let is_noted = applied.applied_versions == [version.to_owned()].into();
            if is_noted && result == ImportResult::default() {
                return None;
            }
            let document = write_result(document, result);
            let document =
                FeedDocumentMapper::write_applied_version(document, feed.feed_id, version);
            Some(KeyedArea { document, key })
        })?;
        Ok(is_there)
    }
}

fn write_result(document: AreaDocument, result: ImportResult) -> AreaDocument {
    let changed = result.changed.iter();
    let document = changed.fold(document, EventDocumentMapper::write);
    let removed = result.removed.into_iter();
    removed.fold(document, EventDocumentMapper::remove)
}
