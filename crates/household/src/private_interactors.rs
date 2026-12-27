//! What the page of the private area can do: open it with the app PIN and
//! lock it again.

use std::path::Path;

use mentalibra_core::household::StoreProblem;
use mentalibra_store::{
    area_store::AreaStore, household_file_provider::HouseholdFileProvider,
    keyring_protector::KeyringProtector, keyring_store::KeyringStore, keys::KeyedArea,
    keystore_provider::KeystoreProvider, save_error::SaveError,
};
use serde::Serialize;

use crate::{
    background_area::BackgroundArea,
    personal_key::{PersonalKey, PinCheck},
    session::Session,
};

/// What became of entering the app PIN on the private page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum OpenPrivateOutcome {
    Opened,
    WrongPin,
    /// Too many failed attempts: try again in this many seconds.
    Wait(u32),
    Unreadable(StoreProblem),
}

/// The interactions of the private page.
#[derive(Debug)]
pub struct PrivateInteractors {
    personal_key: PersonalKey,
    background_area: BackgroundArea,
    areas: AreaStore,
    session: Session,
}

impl PrivateInteractors {
    pub fn new(folder: &Path, keystore: KeystoreProvider, session: Session) -> Self {
        let files = HouseholdFileProvider::new(folder);
        let keyrings = KeyringStore::new(files.clone(), KeyringProtector::new(keystore));
        let areas = AreaStore::new(files);
        Self {
            personal_key: PersonalKey::new(keyrings.clone(), session.clone()),
            background_area: BackgroundArea::new(keyrings, areas.clone(), session.clone()),
            areas,
            session,
        }
    }

    /// Opens the private area again. Slow on purpose.
    ///
    /// # Panics
    /// If the app itself is still locked.
    pub fn open_private_area(&mut self, pin: &str) -> Result<OpenPrivateOutcome, SaveError> {
        let key = match self.personal_key.unlock(pin)? {
            PinCheck::Unlocked(key) => key,
            PinCheck::WrongPin => return Ok(OpenPrivateOutcome::WrongPin),
            PinCheck::Wait(seconds) => return Ok(OpenPrivateOutcome::Wait(seconds)),
        };
        let document = match self.areas.load_area(&key) {
            Ok(document) => document,
            Err(problem) => return Ok(OpenPrivateOutcome::Unreadable(problem)),
        };
        let _saving = self.session.wait_for_saving();
        self.background_area.prepare(&key);
        self.session.open_private_area(KeyedArea { document, key });
        Ok(OpenPrivateOutcome::Opened)
    }

    /// Drops the private area and its key from memory. Every change is saved
    /// already, so nothing is lost. Harmless if it is locked already.
    pub fn lock_private_area(&mut self) {
        self.session.forget_private_area();
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use mentalibra_core::household::AreaId;

    use super::*;
    use crate::{
        pin_attempts::FREE_ATTEMPTS,
        setup_interactors::{UnlockOutcome, test_data::*},
    };

    const WRONG_PIN: &str = "654321";

    /// A founded household, open in `session`.
    fn founded() -> (TestDevice, Session) {
        let device = TestDevice::new();
        let session = Session::default();
        device
            .launch_app(&session)
            .create_household(&draft(), PIN)
            .unwrap();
        (device, session)
    }

    fn open_area_ids(session: &Session) -> Vec<AreaId> {
        let open = session.read_open_household();
        assert_eq!(open.area_keys.len(), open.documents.len());
        let mut ids: Vec<_> = open.documents.iter().map(|area| area.area_id).collect();
        ids.sort();
        ids
    }

    /// The family area and the background area.
    fn kept_area_ids(session: &Session) -> Vec<AreaId> {
        let background = session.read_locked_keyring().background.unwrap();
        let mut ids = vec![family_area_id(session), background.area_key.area_id];
        ids.sort();
        ids
    }

    fn family_area_id(session: &Session) -> AreaId {
        session.read_locked_keyring().family_key.area_id
    }

    #[test]
    fn locking_keeps_what_needs_no_pin() {
        let (device, session) = founded();
        assert_eq!(open_area_ids(&session).len(), 3);

        device.private_interactors(&session).lock_private_area();
        assert_eq!(open_area_ids(&session), kept_area_ids(&session));
        assert!(session.is_open());
        assert!(!session.is_private_area_open());

        // A second lock, for example by the timer, does not harm.
        device.private_interactors(&session).lock_private_area();
        assert_eq!(open_area_ids(&session), kept_area_ids(&session));
    }

    #[test]
    fn right_pin_opens_the_same_private_area_again() {
        let (device, session) = founded();
        let before = open_area_ids(&session);
        let mut private = device.private_interactors(&session);
        private.lock_private_area();

        assert_eq!(
            private.open_private_area(WRONG_PIN).unwrap(),
            OpenPrivateOutcome::WrongPin
        );
        assert!(!session.is_private_area_open());

        assert_eq!(
            private.open_private_area(PIN).unwrap(),
            OpenPrivateOutcome::Opened
        );
        assert_eq!(open_area_ids(&session), before);
        assert!(session.is_private_area_open());
    }

    #[test]
    fn damaged_private_file_is_reported() {
        let (device, session) = founded();
        let mut private = device.private_interactors(&session);
        private.lock_private_area();
        let family = family_area_id(&session);
        for entry in fs::read_dir(device.folder.path().join("areas")).unwrap() {
            let path = entry.unwrap().path();
            if !path.ends_with(format!("{family}.area")) {
                fs::write(path, b"damaged").unwrap();
            }
        }
        assert!(matches!(
            private.open_private_area(PIN).unwrap(),
            OpenPrivateOutcome::Unreadable(_)
        ));
        assert!(!session.is_private_area_open());
    }

    #[test]
    fn too_many_wrong_pins_mean_waiting_also_after_a_restart() {
        let (device, session) = founded();
        let mut private = device.private_interactors(&session);
        private.lock_private_area();
        for _ in 0..=FREE_ATTEMPTS {
            assert_eq!(
                private.open_private_area(WRONG_PIN).unwrap(),
                OpenPrivateOutcome::WrongPin
            );
        }
        // Even the right PIN is not tried while waiting.
        assert!(matches!(
            private.open_private_area(PIN).unwrap(),
            OpenPrivateOutcome::Wait(1..=30)
        ));
        assert!(!session.is_private_area_open());

        let restarted = Session::default();
        let mut app = device.launch_app(&restarted);
        app.start();
        assert!(matches!(
            app.unlock_app(PIN).unwrap(),
            UnlockOutcome::Wait(1..=30)
        ));
        assert!(!restarted.is_open());
    }

    #[test]
    fn right_pin_resets_the_count() {
        let (device, session) = founded();
        let mut private = device.private_interactors(&session);
        private.lock_private_area();
        for _ in 0..FREE_ATTEMPTS {
            private.open_private_area(WRONG_PIN).unwrap();
        }
        assert_eq!(
            private.open_private_area(PIN).unwrap(),
            OpenPrivateOutcome::Opened
        );
        private.lock_private_area();
        for _ in 0..FREE_ATTEMPTS {
            assert_eq!(
                private.open_private_area(WRONG_PIN).unwrap(),
                OpenPrivateOutcome::WrongPin
            );
        }
        assert_eq!(
            session.read_locked_keyring().pin_attempts.failed,
            FREE_ATTEMPTS
        );
    }
}
