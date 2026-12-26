//! The area of one person that their devices can read without the app PIN.

use mentalibra_core::{
    household::StoreProblem, household_document_mapper::HouseholdDocumentMapper,
};
use mentalibra_store::{
    area_store::AreaStore,
    background_key_deriver::BackgroundKeyDeriver,
    keyring_store::KeyringStore,
    keys::{AreaKey, KeyedArea},
    save_error::SaveError,
};
use tracing::warn;

use crate::{keyring_changes::KeyringChanges, session::Session};

/// Opens the background area, and creates it where it is missing. Nothing
/// here may keep anybody from opening the app: whatever goes wrong is tried
/// again the next time.
#[derive(Debug, Clone)]
pub struct BackgroundArea {
    keyring_changes: KeyringChanges,
    areas: AreaStore,
    session: Session,
}

impl BackgroundArea {
    pub fn new(keyrings: KeyringStore, areas: AreaStore, session: Session) -> Self {
        Self {
            keyring_changes: KeyringChanges::new(keyrings, session.clone()),
            areas,
            session,
        }
    }

    /// Makes sure that this device has the area, now that its personal key is
    /// open. The caller waited for saving.
    pub fn prepare(&self, personal_key: &AreaKey) {
        let keys = BackgroundKeyDeriver::derive(personal_key);
        match self.keyring_changes.add_background_keys(keys) {
            Ok(()) => self.open(),
            Err(error) => warn!("the background keys were not saved: {error}"),
        }
    }

    /// Opens the area with the keys in the keyring, locked or not. Without
    /// them nothing happens, nor if it is open already: what is in memory was
    /// readable, the file may not be any more. The caller waited for saving.
    pub fn open(&self) {
        let Some(keys) = self.session.read_locked_keyring().background else {
            return;
        };
        if self.session.is_area_held(keys.area_key.area_id) {
            return;
        }
        match self.load_or_create(keys.area_key) {
            Ok(area) => self.session.hold_background_area(area),
            Err(error) => warn!("the background area was not opened: {error}"),
        }
    }

    /// Starts again with an empty area if the file is missing or damaged, or
    /// holds another area. The other devices of this person have the content.
    fn load_or_create(&self, key: AreaKey) -> Result<KeyedArea, SaveError> {
        match self.areas.load_area(&key) {
            Ok(document)
                if document.area_id == key.area_id
                    && HouseholdDocumentMapper::is_background_document(&document) =>
            {
                return Ok(KeyedArea { document, key });
            }
            Ok(_) => self.areas.set_aside(key.area_id)?,
            Err(StoreProblem::AreaMissing(_)) => {}
            Err(StoreProblem::AreaDamaged(area_id)) => self.areas.set_aside(area_id)?,
            // A newer app wrote it, or reading it may work the next time.
            Err(_) => return Err(SaveError::Unreadable),
        }
        let document = HouseholdDocumentMapper::write_background_document(key.area_id);
        let mut area = KeyedArea { document, key };
        // Saved at once, so that the next start does not create it again.
        self.areas.save_area(&mut area)?;
        Ok(area)
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use automerge::{ROOT, transaction::Transactable};
    use mentalibra_core::household::AreaId;
    use mentalibra_store::{
        household_file_provider::HouseholdFileProvider, keyring_protector::KeyringProtector,
        keyring_store::LoadedKeyring, keys::Keyring, secret_provider::SecretProvider,
    };

    use super::*;
    use crate::{
        setup_interactors::test_data::{PIN, TestDevice, draft},
        sync_interactors::test_data::contains,
    };

    fn founded() -> (TestDevice, Session) {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        (device, session)
    }

    fn keyrings(device: &TestDevice) -> KeyringStore {
        let files = HouseholdFileProvider::new(device.folder.path());
        KeyringStore::new(files, KeyringProtector::new(device.keystore.clone()))
    }

    fn saved_keyring(device: &TestDevice) -> Keyring {
        let LoadedKeyring::Found(keyring) = keyrings(device).load_keyring() else {
            panic!("there is a keyring");
        };
        keyring
    }

    fn areas(device: &TestDevice) -> AreaStore {
        AreaStore::new(HouseholdFileProvider::new(device.folder.path()))
    }

    fn background_area(device: &TestDevice, session: &Session) -> BackgroundArea {
        BackgroundArea::new(keyrings(device), areas(device), session.clone())
    }

    fn area_id(session: &Session) -> AreaId {
        let keys = session.read_locked_keyring().background.unwrap();
        keys.area_key.area_id
    }

    fn file(device: &TestDevice, session: &Session) -> PathBuf {
        let name = format!("{}.area", area_id(session));
        device.folder.path().join("areas").join(name)
    }

    fn save_note(device: &TestDevice, session: &Session) {
        let open = session.read_syncable_household().unwrap();
        let mut area = open.into_area(area_id(session)).unwrap();
        area.document.document.put(ROOT, "note", true).unwrap();
        areas(device).save_area(&mut area).unwrap();
        session.hold_background_area(area);
    }

    fn is_held(session: &Session, area_id: AreaId) -> bool {
        let open = session.read_syncable_household().unwrap();
        open.into_area(area_id).is_some()
    }

    fn has_note(session: &Session) -> bool {
        contains(
            &session.read_syncable_household().unwrap().documents,
            "note",
        )
    }

    fn start(device: &TestDevice) -> Session {
        let session = Session::default();
        device.launch_app(&session).start();
        session
    }

    #[test]
    fn the_area_is_there_from_the_founding_on_and_before_the_pin() {
        let (device, session) = founded();
        save_note(&device, &session);
        let restarted = start(&device);
        assert!(!restarted.is_open());
        assert!(has_note(&restarted));
        assert!(!restarted.is_private_area_open());
    }

    /// As the versions before this area existed have left it.
    fn forget_background_keys(device: &TestDevice, session: &Session) -> AreaId {
        let area_id = area_id(session);
        fs::remove_file(file(device, session)).unwrap();
        let mut keyring = saved_keyring(device);
        keyring.background = None;
        keyrings(device).rewrite_keyring(&keyring).unwrap();
        area_id
    }

    #[test]
    fn an_existing_household_gets_the_area_when_it_is_unlocked() {
        let (device, session) = founded();
        let area_id = forget_background_keys(&device, &session);
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.start();
        assert!(!is_held(&session, area_id));
        app.unlock_app(PIN).unwrap();
        assert!(is_held(&session, area_id), "the same one again");
        assert!(session.is_private_area_open());
        assert!(is_held(&start(&device), area_id));
    }

    #[test]
    fn what_could_not_be_saved_is_tried_again() {
        let (device, session) = founded();
        let area_id = forget_background_keys(&device, &session);
        // Something in place of the keyring keeps it from being saved.
        let keyring_file = device.folder.path().join("keyring");
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.start();
        let aside = device.folder.path().join("aside");
        fs::rename(&keyring_file, &aside).unwrap();
        fs::create_dir(&keyring_file).unwrap();
        fs::write(keyring_file.join("in the way"), b"").unwrap();
        let personal = SecretProvider::draw_personal_key();
        background_area(&device, &session).prepare(&personal);
        assert!(!is_held(&session, area_id));
        assert!(session.read_locked_keyring().background.is_none());

        fs::remove_dir_all(&keyring_file).unwrap();
        fs::rename(&aside, &keyring_file).unwrap();
        app.unlock_app(PIN).unwrap();
        assert!(is_held(&session, area_id));
    }

    #[test]
    fn keys_that_are_there_are_not_saved_again() {
        let (device, session) = founded();
        let keyring_file = device.folder.path().join("keyring");
        let before = fs::read(&keyring_file).unwrap();
        let changes = KeyringChanges::new(keyrings(&device), session.clone());
        let keys = session.read_locked_keyring().background.unwrap();
        changes.add_background_keys(keys).unwrap();
        assert_eq!(fs::read(&keyring_file).unwrap(), before);
    }

    #[test]
    fn a_missing_file_is_created_and_a_damaged_one_kept_aside() {
        let (device, session) = founded();
        save_note(&device, &session);
        let file = file(&device, &session);
        fs::write(&file, b"damaged").unwrap();
        let restarted = start(&device);
        assert!(is_held(&restarted, area_id(&session)));
        assert!(!has_note(&restarted));
        let aside = file.with_added_extension("damaged");
        assert_eq!(fs::read(aside).unwrap(), b"damaged");
        let created = fs::read(&file).unwrap();

        start(&device);
        assert_eq!(fs::read(&file).unwrap(), created, "created only once");
        fs::remove_file(&file).unwrap();
        assert!(is_held(&start(&device), area_id(&session)));
        assert!(file.exists());
    }

    #[test]
    fn what_a_newer_app_wrote_is_left_alone() {
        let (device, session) = founded();
        let open = session.read_syncable_household().unwrap();
        let mut area = open.into_area(area_id(&session)).unwrap();
        area.document.document.put(ROOT, "schema", 99).unwrap();
        areas(&device).save_area(&mut area).unwrap();
        let file = file(&device, &session);
        let stays_closed = |written: Vec<u8>| {
            fs::write(&file, &written).unwrap();
            assert!(!is_held(&start(&device), area_id(&session)));
            assert_eq!(fs::read(&file).unwrap(), written);
        };
        let mut written = fs::read(&file).unwrap();
        stays_closed(written.clone());
        written[0] += 1;
        stays_closed(written);
    }

    /// Only another device of the same person could write such a file.
    #[test]
    fn another_area_in_its_place_replaces_nothing() {
        let (device, session) = founded();
        let id = area_id(&session);
        let open = session.read_syncable_household().unwrap();
        let key = open.keyring.background.unwrap().area_key;
        let family = open.keyring.family_key.area_id;
        let mut wrong_kind = HouseholdDocumentMapper::write_vault_document(id);
        wrong_kind.document.put(ROOT, "note", true).unwrap();
        let mut wrong_area = HouseholdDocumentMapper::write_background_document(family);
        wrong_area.document.put(ROOT, "note", true).unwrap();
        for document in [wrong_kind, wrong_area] {
            let key = key.clone();
            areas(&device)
                .save_area(&mut KeyedArea { document, key })
                .unwrap();
            let restarted = start(&device);
            assert!(is_held(&restarted, id));
            assert!(!has_note(&restarted));
            restarted
                .read_syncable_household()
                .unwrap()
                .into_family_area();
        }
        let aside = file(&device, &session).with_added_extension("damaged2");
        assert!(aside.exists());
    }

    #[test]
    fn what_was_read_at_the_start_is_still_there_after_unlocking() {
        let (device, session) = founded();
        save_note(&device, &session);
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.start();
        let file = file(&device, &session);
        fs::write(&file, b"damaged").unwrap();
        app.unlock_app(PIN).unwrap();
        assert!(session.is_open() && has_note(&session));
        let open = session.read_open_household();
        let id = area_id(&session);
        let keys = open.area_keys.iter().filter(|key| key.area_id == id);
        assert_eq!(keys.count(), 1);
        assert_eq!(fs::read(&file).unwrap(), b"damaged");
    }
}
