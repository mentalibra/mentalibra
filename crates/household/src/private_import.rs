//! What a private calendar brings, on its way to the private area.

use mentalibra_core::{
    feed::{Feed, ImportBatch},
    inbox::ObjectState,
    inbox_content_factory::InboxContentFactory,
};
use mentalibra_store::save_error::SaveError;

use crate::sealed_inbox::SealedInbox;

/// Puts the events of a private feed into the inbox, whether the private area
/// is open or not. With a second way there would be two places where they
/// could leak.
#[derive(Debug, Clone)]
pub struct PrivateImport {
    inbox: SealedInbox,
}

impl PrivateImport {
    pub const fn new(inbox: SealedInbox) -> Self {
        Self { inbox }
    }

    /// Only if it differs from what was put there last: the inbox keeps its
    /// history. Returns the version that is there now.
    ///
    /// Whoever calls it notes the version afterwards. If that fails, the feed
    /// is fetched again.
    pub fn save(&self, feed: &Feed, batch: &ImportBatch) -> Result<Option<String>, SaveError> {
        let content = InboxContentFactory::create(batch);
        let ObjectState::Present(version) = content.state.clone() else {
            return Ok(None);
        };
        if feed.loaded_version.as_ref() == Some(&version) {
            return Ok(Some(version));
        }
        let is_kept = self.inbox.add(&[content])?;
        Ok(is_kept.then_some(version))
    }
}
