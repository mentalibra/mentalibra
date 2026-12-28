//! The last step of every interaction that changes an area.

use mentalibra_core::{
    area_merge::AreaMerge,
    household::{AreaDocument, AreaId, DeviceId, StoreProblem},
    household_document_mapper::HouseholdDocumentMapper,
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
    sync_queue::SyncQueue,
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
        let area_id = area.document.area_id;
        let saved = self
            .merge_and_save(area)
            .expect("only areas of the open household are changed");
        self.sync_queue.add_change(area_id);
        saved
    }

    /// Takes the change from the current household and publishes it only
    /// after saving. If a failed write still replaced the file, the open area
    /// has the change, too.
    ///
    /// While the app is locked, `change` does not see the private area. Without
    /// a household nothing happens.
    pub fn save_and_commit(
        &self,
        change: impl FnOnce(OpenHousehold) -> Option<KeyedArea>,
    ) -> Result<bool, SaveError> {
        self.save_and_commit_all(|household| change(household).map(|area| vec![area]))
    }

    /// The same for an entry that is not there yet. An error does not always
    /// mean that it was not saved, and trying again would create a second one.
    /// So `is_in` looks for it in what is on the disk.
    pub fn save_new(
        &self,
        change: impl FnOnce(OpenHousehold) -> Option<KeyedArea>,
        is_in: impl FnOnce(&AreaDocument) -> bool,
    ) -> Result<bool, SaveError> {
        self.save_new_all(|household| change(household).map(|area| vec![area]), is_in)
    }

    /// The same for an entry that several areas know of. It counts as saved
    /// once it is in the first one.
    pub fn save_new_all(
        &self,
        change: impl FnOnce(OpenHousehold) -> Option<Vec<KeyedArea>>,
        is_in: impl FnOnce(&AreaDocument) -> bool,
    ) -> Result<bool, SaveError> {
        let mut key = None;
        let saved = self.save_and_commit_all(|household| {
            let areas = change(household)?;
            key = areas.first().map(|area| area.key.clone());
            Some(areas)
        });
        self.finish_saving_new(saved, key.as_ref(), is_in)
    }

    /// A write can fail after the file was replaced.
    fn finish_saving_new(
        &self,
        saved: Result<bool, SaveError>,
        key: Option<&AreaKey>,
        is_in: impl FnOnce(&AreaDocument) -> bool,
    ) -> Result<bool, SaveError> {
        let on_disk = |key| self.load_saved(key).is_ok_and(|area| is_in(&area));
        match saved {
            Err(_) if key.is_some_and(on_disk) => Ok(true),
            saved => saved,
        }
    }

    /// The same for several areas, one after the other. If one cannot be
    /// saved, those after it are not either.
    pub fn save_and_commit_all(
        &self,
        change: impl FnOnce(OpenHousehold) -> Option<Vec<KeyedArea>>,
    ) -> Result<bool, SaveError> {
        self.save_all(change, |area_id| self.sync_queue.add_change(area_id))
    }

    /// The same for what the devices arrange among themselves. Nobody has to
    /// hear of it at once, so it does not ask for a sync.
    pub fn save_quietly(
        &self,
        change: impl FnOnce(OpenHousehold) -> Option<Vec<KeyedArea>>,
    ) -> Result<bool, SaveError> {
        self.save_all(change, |_| {})
    }

    fn save_all(
        &self,
        change: impl FnOnce(OpenHousehold) -> Option<Vec<KeyedArea>>,
        after_each: impl Fn(AreaId),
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
            let area_id = document.area_id;
            self.session.change_open_area(area_id, |_| document);
            after_each(area_id);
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
        self.note_personal_sheet(&merged);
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
        self.note_personal_sheet(&document);
        let mut area = KeyedArea { document, key };
        match self.areas.save_area(&mut area) {
            Ok(()) => Ok(area.document),
            Err(error) => {
                self.reload(&area.key);
                Err(error)
            }
        }
    }

    /// Before writing: from then on, the file may name this sheet, and no
    /// backup of it may be made for the one before. The family area is written by
    /// everybody, so a sheet named there says nothing.
    fn note_personal_sheet(&self, area: &AreaDocument) {
        if HouseholdDocumentMapper::find_private_owner(area).is_some() {
            let sheet = HouseholdDocumentMapper::read_personal_sheet(area);
            self.session.note_personal_sheet(sheet.into());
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use automerge::{ROOT, ReadDoc, transaction::Transactable};
    use mentalibra_store::household_file_provider::HouseholdFileProvider;

    use super::*;
    use crate::sync_queue::SyncTrigger;
    use crate::{setup_interactors::test_data::*, sync_queue::SyncPauses};

    #[test]
    fn what_reached_the_disk_despite_an_error_is_not_created_twice() {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        let areas = AreaStore::new(HouseholdFileProvider::new(device.folder.path()));
        let changes = AreaChanges::new(
            session.clone(),
            areas,
            unheard_queue(),
            SyncNotices::default(),
        );
        let is_in = |area: &AreaDocument| matches!(area.document.get(ROOT, "new"), Ok(Some(_)));
        let key = session.read_open_household().into_family_area().key;
        let fail = || {
            let error = std::io::Error::other("simulated failure after replacement");
            changes.finish_saving_new(Err(error.into()), Some(&key), is_in)
        };
        assert!(fail().is_err());
        let saved = changes.save_new(
            |open| {
                let mut family = open.into_family_area();
                family.document.document.put(ROOT, "new", 1).unwrap();
                Some(family)
            },
            is_in,
        );
        assert!(saved.unwrap());
        assert!(fail().unwrap());
        assert!(!changes.save_new(|_| None, is_in).unwrap());
    }

    #[test]
    fn only_a_quiet_change_does_not_ask_for_a_sync() {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        let areas = AreaStore::new(HouseholdFileProvider::new(device.folder.path()));
        let (queue, requests) = SyncQueue::new(SyncPauses {
            after_change: Duration::ZERO,
            without_trigger: Duration::ZERO,
        });
        let changes = AreaChanges::new(session.clone(), areas, queue, SyncNotices::default());
        let note = |note: &'static str| {
            move |open: OpenHousehold| {
                let mut family = open.into_family_area();
                family.document.document.put(ROOT, note, 1).unwrap();
                Some(vec![family])
            }
        };
        assert!(changes.save_quietly(note("quiet")).unwrap());
        assert_eq!(requests.wait_for_next(), Some(SyncTrigger::Scheduled));
        assert!(changes.save_and_commit_all(note("loud")).unwrap());
        assert_eq!(requests.wait_for_next(), Some(SyncTrigger::Changed));
        let family = session.read_open_household().into_family_area();
        let saved = changes.load_saved(&family.key).unwrap();
        for note in ["quiet", "loud"] {
            assert!(matches!(saved.document.get(ROOT, note), Ok(Some(_))));
        }
    }
}
