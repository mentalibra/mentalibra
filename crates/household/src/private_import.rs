//! What a private calendar brings, on its way to the private area.

use mentalibra_core::{
    feed::{Feed, ImportBatch},
    feed_document_mapper::FeedDocumentMapper,
    inbox::ObjectState,
    inbox_content_factory::InboxContentFactory,
};
use mentalibra_store::{keys::KeyedArea, save_error::SaveError};

use crate::{area_changes::AreaChanges, sealed_inbox::SealedInbox};

/// Puts the events of a private feed into the inbox, whether the private area
/// is open or not. With a second way there would be two places where they
/// could leak.
#[derive(Debug, Clone)]
pub struct PrivateImport {
    area_changes: AreaChanges,
}

impl PrivateImport {
    pub const fn new(area_changes: AreaChanges) -> Self {
        Self { area_changes }
    }

    /// The events and `loaded` with their version, both at once. The events
    /// only if they differ from what was put there last: the inbox keeps its
    /// history.
    ///
    /// Returns whether the feed still was as in `before`. If not, nothing is
    /// saved: a slow device must not replace what a faster one brought.
    pub fn save(
        &self,
        before: &Feed,
        loaded: Feed,
        batch: &ImportBatch,
    ) -> Result<bool, SaveError> {
        let content = InboxContentFactory::create(batch);
        let loaded_version = match &content.state {
            ObjectState::Present(version) => Some(version.clone()),
            ObjectState::Gone => None,
        };
        let loaded = Feed {
            loaded_version,
            ..loaded
        };
        let mut is_same = false;
        self.area_changes.save_quietly(|open| {
            // From the keyring, never from a document.
            let keys = open.keyring.background.clone()?;
            let KeyedArea { document, key } = open.into_background_area()?;
            let stored = FeedDocumentMapper::find(&document, before.feed_id, before.visibility);
            is_same = stored.as_ref() == Some(before);
            if !is_same || *before == loaded {
                return None;
            }
            let is_new = before.loaded_version != loaded.loaded_version;
            let document = FeedDocumentMapper::write(document, &loaded);
            let document = if is_new {
                SealedInbox::write(document, &keys, &[content])
            } else {
                document
            };
            Some(vec![KeyedArea { document, key }])
        })?;
        Ok(is_same)
    }
}
