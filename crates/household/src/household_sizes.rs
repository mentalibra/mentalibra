//! The sizes of everybody the household is about.

use mentalibra_core::{
    household::SizeId, size::SizeEntry, size_document_mapper::SizeDocumentMapper,
    size_entries::SizeEntries, task_document_mapper::TaskDocumentMapper, visibility::Visibility,
};
use mentalibra_store::save_error::SaveError;

use crate::{area_changes::AreaChanges, session::Session};

/// Keeps sizes in the family area: whoever is in the shop needs them.
#[derive(Debug, Clone)]
pub struct HouseholdSizes {
    session: Session,
    area_changes: AreaChanges,
}

impl HouseholdSizes {
    pub const fn new(session: Session, area_changes: AreaChanges) -> Self {
        Self {
            session,
            area_changes,
        }
    }

    /// Those somebody typed and those from answers.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn list(&self) -> Vec<SizeEntry> {
        let family = self.session.read_open_household().into_family_area();
        let tasks = TaskDocumentMapper::list(&family.document, Visibility::Shared);
        SizeEntries::merge(SizeDocumentMapper::list(&family.document), &tasks)
    }

    /// Saves a new size.
    pub fn save(&self, size: &SizeEntry) -> Result<(), SaveError> {
        self.area_changes.save_new(
            |open| {
                let mut family = open.into_family_area();
                family.document = SizeDocumentMapper::write(family.document, size);
                Some(family)
            },
            |saved| SizeDocumentMapper::list(saved).contains(size),
        )?;
        Ok(())
    }

    /// Returns whether it was there.
    pub fn remove(&self, size_id: SizeId) -> Result<bool, SaveError> {
        self.area_changes.save_and_commit(|open| {
            let mut family = open.into_family_area();
            family.document = SizeDocumentMapper::remove(family.document, size_id)?;
            Some(family)
        })
    }
}
