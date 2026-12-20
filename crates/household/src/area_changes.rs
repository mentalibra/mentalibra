//! The last step of every interaction that changes an area.

use mentalibra_core::area_merge::AreaMerge;
use mentalibra_store::{area_store::AreaStore, keys::KeyedArea, save_error::SaveError};

use crate::session::Session;

/// Brings a change into the open household and saves it.
#[derive(Debug)]
pub struct AreaChanges {
    session: Session,
    areas: AreaStore,
}

impl AreaChanges {
    pub const fn new(session: Session, areas: AreaStore) -> Self {
        Self { session, areas }
    }

    /// Merges the changed area into the open one and saves the result.
    ///
    /// If saving fails, the change stays open in memory and is saved with the
    /// next change.
    ///
    /// # Panics
    /// If the area is not open.
    pub fn commit(&self, area: KeyedArea) -> Result<(), SaveError> {
        self.merge_and_save(area)
            .expect("only areas of the open household are changed")
    }

    /// The same for an area that another device sent. It may have been closed
    /// here in the meantime; then nothing happens, and the next sync brings
    /// the changes again.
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
