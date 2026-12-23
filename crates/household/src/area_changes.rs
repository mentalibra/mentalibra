//! The last step of every interaction that changes an area.

use mentalibra_core::{area_merge::AreaMerge, household::StoreProblem};
use mentalibra_store::{
    area_store::AreaStore,
    keys::{AreaKey, KeyedArea},
    save_error::SaveError,
};

use crate::{
    session::{OpenHousehold, Session},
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

    /// Takes the change from the current household and publishes it only
    /// after saving. A failed write leaves the interaction safe to retry.
    ///
    /// While the app is locked, `change` sees only the family area. Without
    /// a household nothing happens.
    pub fn save_and_commit(
        &self,
        change: impl FnOnce(OpenHousehold) -> Option<KeyedArea>,
    ) -> Result<bool, SaveError> {
        let saving = self.session.wait_for_saving();
        let Some(household) = self.session.read_syncable_household() else {
            return Ok(false);
        };
        let Some(mut changed) = change(household) else {
            return Ok(false);
        };
        self.areas.save_area(&mut changed)?;
        self.session
            .change_open_area(changed.document.area_id, |_| changed.document);
        drop(saving);
        self.sync_queue.add(SyncTrigger::Changed);
        Ok(true)
    }

    /// The same for an area that another device sent, but without asking for
    /// a sync: two devices would go on calling each other. The area may have
    /// been closed here in the meantime; then nothing happens, and the next
    /// sync brings the changes again.
    pub fn commit_received(&self, area: KeyedArea) -> Result<(), SaveError> {
        self.merge_and_save(area).unwrap_or(Ok(()))
    }

    /// Reads the area from disk again and merges it into the open one, for
    /// when it is unclear whether a failed write still replaced the file.
    pub fn reload_area(&self, key: &AreaKey) -> Result<(), StoreProblem> {
        let _saving = self.session.wait_for_saving();
        let stored = self.areas.load_area(key)?;
        self.session.change_open_area(key.area_id, |open| {
            AreaMerge::run(open, stored).expect("a copy of the same area always merges")
        });
        Ok(())
    }

    /// Returns `None` if the area is not open.
    fn merge_and_save(&self, area: KeyedArea) -> Option<Result<(), SaveError>> {
        let KeyedArea { document, key } = area;
        let _saving = self.session.wait_for_saving();
        let active_family_key = self.session.read_locked_keyring().family_key;
        let key = if key.area_id == active_family_key.area_id {
            active_family_key
        } else {
            key
        };
        let merged = self.session.change_open_area(document.area_id, |open| {
            AreaMerge::run(open, document).expect("a copy of the same area always merges")
        })?;
        Some(self.areas.save_area(&mut KeyedArea {
            document: merged,
            key,
        }))
    }
}
