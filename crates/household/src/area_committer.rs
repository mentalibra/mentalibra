//! The last step of every interaction that changes an area.

use mentalibra_store::{area_store::AreaStore, keys::KeyedArea, save_error::SaveError};

use crate::session::Session;

/// Brings a change into the open household and saves it.
#[derive(Debug)]
pub struct AreaCommitter {
    session: Session,
    areas: AreaStore,
}

impl AreaCommitter {
    pub const fn new(session: Session, areas: AreaStore) -> Self {
        Self { session, areas }
    }

    /// Merges the changed area into the open one and saves the result.
    ///
    /// If saving fails, the change stays open in memory and is saved with the
    /// next change.
    pub fn commit_area(&self, area: KeyedArea) -> Result<(), SaveError> {
        let mut merged = self.session.merge_into_open_area(area);
        self.areas.save_area(&mut merged)
    }
}
