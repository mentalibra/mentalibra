//! What other calendars bring into the household.

use mentalibra_core::{
    event_document_mapper::EventDocumentMapper, event_import::EventImport, feed::ImportBatch,
    feed_document_mapper::FeedDocumentMapper, household::Timestamp, visibility::Visibility,
};
use mentalibra_store::{keys::KeyedArea, save_error::SaveError};

use crate::area_changes::AreaChanges;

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
    pub fn save(&self, batch: ImportBatch, now: Timestamp) -> Result<bool, SaveError> {
        self.area_changes.save_and_commit(|open| {
            let KeyedArea { document, key } = open.into_family_area();
            FeedDocumentMapper::find(&document, batch.feed_id)?;
            let stored = EventDocumentMapper::list(&document, Visibility::Shared);
            let result = EventImport::run(stored, batch, now);
            if result.changed.is_empty() && result.removed.is_empty() {
                return None;
            }
            let changed = result.changed.iter();
            let document = changed.fold(document, EventDocumentMapper::write);
            let removed = result.removed.into_iter();
            let document = removed.fold(document, EventDocumentMapper::remove);
            Some(KeyedArea { document, key })
        })
    }
}
