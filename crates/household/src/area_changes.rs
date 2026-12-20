//! The last step of every interaction that changes an area.

use mentalibra_core::area_merge::AreaMerge;
use mentalibra_store::{area_store::AreaStore, keys::KeyedArea, save_error::SaveError};

use crate::{
    session::Session,
    sync_queue::{SyncQueue, SyncTrigger},
};

/// Brings a change into the open household and saves it.
#[derive(Debug)]
pub struct AreaChanges {
    session: Session,
    areas: AreaStore,
    sync_queue: SyncQueue,
}

impl AreaChanges {
    pub const fn new(session: Session, areas: AreaStore, sync_queue: SyncQueue) -> Self {
        Self {
            session,
            areas,
            sync_queue,
        }
    }

    /// Merges the changed area into the open one, saves the result and asks
    /// for a sync.
    ///
    /// If saving fails, the change stays open in memory and is saved with the
    /// next change.
    ///
    /// # Panics
    /// If the area is not open.
    pub fn commit(&self, area: KeyedArea) -> Result<(), SaveError> {
        let saved = self
            .merge_and_save(area)
            .expect("only areas of the open household are changed");
        self.sync_queue.add(SyncTrigger::Changed);
        saved
    }

    /// The same for an area that another device sent, but without asking for
    /// a sync: two devices would go on calling each other. The area may have
    /// been closed here in the meantime; then nothing happens, and the next
    /// sync brings the changes again.
    pub fn commit_received(&self, area: KeyedArea) -> Result<(), SaveError> {
        self.merge_and_save(area).unwrap_or(Ok(()))
    }

    /// Returns `None` if the area is not open.
    fn merge_and_save(&self, area: KeyedArea) -> Option<Result<(), SaveError>> {
        let KeyedArea { document, key } = area;
        let _saving = self.session.wait_for_saving();
        let merged = self.session.change_open_area(document.area_id, |open| {
            AreaMerge::run(open, document).expect("a copy of the same area always merges")
        })?;
        Some(self.areas.save_area(&mut KeyedArea {
            document: merged,
            key,
        }))
    }
}
