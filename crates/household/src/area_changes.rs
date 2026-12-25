//! The last step of every interaction that changes an area.

use mentalibra_core::{
    area_merge::AreaMerge,
    household::{AreaDocument, DeviceId, StoreProblem},
    received_area_rules::ReceivedAreaRules,
};
use mentalibra_store::{
    area_store::AreaStore,
    keys::{AreaKey, KeyedArea, Keyring},
    save_error::SaveError,
};

use crate::{
    session::{OpenHousehold, Session},
    sync_notices::{SyncNotice, SyncNotices},
    sync_queue::{SyncQueue, SyncTrigger},
};

/// Brings a change into the open household and saves it.
#[derive(Debug, Clone)]
pub struct AreaChanges {
    session: Session,
    areas: AreaStore,
    sync_queue: SyncQueue,
    notices: SyncNotices,
}

impl AreaChanges {
    pub const fn new(
        session: Session,
        areas: AreaStore,
        sync_queue: SyncQueue,
        notices: SyncNotices,
    ) -> Self {
        Self {
            session,
            areas,
            sync_queue,
            notices,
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
    /// after saving. If a failed write still replaced the file, the open area
    /// has the change, too.
    ///
    /// While the app is locked, `change` sees only the family area. Without
    /// a household nothing happens.
    pub fn save_and_commit(
        &self,
        change: impl FnOnce(OpenHousehold) -> Option<KeyedArea>,
    ) -> Result<bool, SaveError> {
        self.save_and_commit_all(|household| change(household).map(|area| vec![area]))
    }

    /// The same for several areas, one after the other. If one cannot be
    /// saved, those after it are not either.
    pub fn save_and_commit_all(
        &self,
        change: impl FnOnce(OpenHousehold) -> Option<Vec<KeyedArea>>,
    ) -> Result<bool, SaveError> {
        let saving = self.session.wait_for_saving();
        let Some(household) = self.session.read_syncable_household() else {
            return Ok(false);
        };
        let Some(areas) = change(household) else {
            return Ok(false);
        };
        for KeyedArea { document, key } in areas {
            let document = self.save(document, key)?;
            self.session
                .change_open_area(document.area_id, |_| document);
            self.sync_queue.add(SyncTrigger::Changed);
        }
        drop(saving);
        Ok(true)
    }

    /// Takes over an area that another device sent, unless it breaks what
    /// this device has. Does not ask for a sync: two devices would go on
    /// calling each other. The area may have been closed here in the meantime;
    /// then nothing happens, and the next sync brings the changes again.
    pub fn commit_received(&self, area: KeyedArea, sender: DeviceId) -> Result<(), SaveError> {
        let _saving = self.session.wait_for_saving();
        let Some(own) = self.read_open_area(&area) else {
            return Ok(());
        };
        let checked = AreaMerge::run(own.clone(), area.document)
            .map_err(|problem| SyncNotice::from((problem, sender)))
            .and_then(|merged| {
                ReceivedAreaRules::check_merged_area(&own, &merged.document)
                    .map_err(|problem| SyncNotice::from((problem, sender)))?;
                Ok(merged)
            });
        let merged = match checked {
            Ok(merged) => merged,
            Err(notice) => {
                self.notices.add(notice);
                return Ok(());
            }
        };
        let key = self.choose_active_key(area.key);
        let document = self.save(merged.document, key)?;
        self.session
            .change_open_area(document.area_id, |_| document);
        self.notices.add_repair(merged.is_repaired);
        Ok(())
    }

    /// Saves a family area that was merged and checked, and opens it here.
    /// The caller waited for saving.
    pub fn save_received(&self, document: AreaDocument, keyring: Keyring) -> Result<(), SaveError> {
        let document = self.save(document, keyring.family_key.clone())?;
        self.session.install_family_area(keyring, document);
        Ok(())
    }

    /// Reads what is on the disk, also if the area was closed meanwhile.
    pub fn load_saved(&self, key: &AreaKey) -> Result<AreaDocument, StoreProblem> {
        self.areas.load_area(key)
    }

    /// Reads the area from disk again and merges it into the open one, for
    /// when it is unclear whether a failed write still replaced the file.
    pub fn reload_area(&self, key: &AreaKey) -> Result<(), StoreProblem> {
        let _saving = self.session.wait_for_saving();
        let stored = self.areas.load_area(key)?;
        self.session.change_open_area(key.area_id, |open| {
            AreaMerge::run(open, stored)
                .expect("a copy of the same area always merges")
                .document
        });
        Ok(())
    }

    /// Returns `None` if the area is not open.
    fn merge_and_save(&self, area: KeyedArea) -> Option<Result<(), SaveError>> {
        let KeyedArea { document, key } = area;
        let _saving = self.session.wait_for_saving();
        let key = self.choose_active_key(key);
        let merged = self.session.change_open_area(document.area_id, |open| {
            AreaMerge::run(open, document)
                .expect("a copy of the same area always merges")
                .document
        })?;
        Some(self.areas.save_area(&mut KeyedArea {
            document: merged,
            key,
        }))
    }

    fn read_open_area(&self, area: &KeyedArea) -> Option<AreaDocument> {
        let open = self.session.read_syncable_household()?;
        let mut documents = open.documents.into_iter();
        documents.find(|own| own.area_id == area.document.area_id)
    }

    /// The family key may have changed since the area was read.
    fn choose_active_key(&self, key: AreaKey) -> AreaKey {
        let family_key = self.session.read_locked_keyring().family_key;
        if key.area_id == family_key.area_id {
            family_key
        } else {
            key
        }
    }

    /// A write can fail after the file was replaced. Then the open area gets
    /// what is saved, so that both do not drift apart.
    fn save(&self, document: AreaDocument, key: AreaKey) -> Result<AreaDocument, SaveError> {
        let mut area = KeyedArea { document, key };
        match self.areas.save_area(&mut area) {
            Ok(()) => Ok(area.document),
            Err(error) => {
                self.reload(&area.key);
                Err(error)
            }
        }
    }

    /// Brings what is saved into the open area. Changes that only the open
    /// one has are kept.
    fn reload(&self, key: &AreaKey) {
        if let Ok(saved) = self.areas.load_area(key) {
            self.session.change_open_area(key.area_id, |open| {
                AreaMerge::run(open.clone(), saved).map_or(open, |merged| merged.document)
            });
        }
    }
}
