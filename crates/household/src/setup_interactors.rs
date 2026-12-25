//! What the setup pages can do: start, found a household, unlock.

use std::path::Path;

use mentalibra_core::{
    household::{HouseholdDraft, StoreProblem},
    household_document_mapper::HouseholdDocumentMapper,
    household_factory::HouseholdFactory,
};
use mentalibra_store::{
    area_store::AreaStore,
    household_file_provider::HouseholdFileProvider,
    household_store::HouseholdStore,
    keyring_protector::KeyringProtector,
    keyring_store::{KeyringStore, LoadedKeyring},
    keystore_provider::KeystoreProvider,
    save_error::SaveError,
    secret_provider::SecretProvider,
};
use serde::Serialize;

use crate::{
    clock_provider::ClockProvider,
    dialog::{HouseholdSummary, InputProblem},
    family_keys::FamilyKeys,
    personal_key::{PersonalKey, PinCheck},
    session::{OpenHousehold, Session},
    setup_rules::{SetupRules, SetupState},
};

/// What the app finds when it starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum StartOutcome {
    /// Ask for the app PIN.
    Locked,
    /// Offer to found or join a household.
    NoHousehold,
    Unreadable(StoreProblem),
}

/// What became of founding a household.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum CreateOutcome {
    Created(HouseholdSummary),
    Invalid(Vec<InputProblem>),
}

/// What became of entering the app PIN.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum UnlockOutcome {
    Ready(HouseholdSummary),
    /// Setup is not finished: go on with the recovery sheet.
    SheetMissing(HouseholdSummary),
    WrongPin,
    /// Too many failed attempts: try again in this many seconds.
    Wait(u32),
    Unreadable(StoreProblem),
}

/// The interactions of the setup pages.
#[derive(Debug)]
pub struct SetupInteractors {
    keyrings: KeyringStore,
    personal_key: PersonalKey,
    areas: AreaStore,
    households: HouseholdStore,
    session: Session,
}

impl SetupInteractors {
    /// Works on the household in `folder` and opens it in `session`.
    pub fn new(folder: &Path, keystore: KeystoreProvider, session: Session) -> Self {
        let files = HouseholdFileProvider::new(folder);
        let keyrings = KeyringStore::new(files.clone(), KeyringProtector::new(keystore));
        let areas = AreaStore::new(files);
        Self {
            households: HouseholdStore::new(areas.clone(), keyrings.clone()),
            personal_key: PersonalKey::new(keyrings.clone(), session.clone()),
            keyrings,
            areas,
            session,
        }
    }

    /// Looks for a household. Only the family area is loaded, so that this
    /// device can sync before somebody unlocks it.
    pub fn start(&mut self) -> StartOutcome {
        // A sync must not save between loading and holding.
        let _saving = self.session.wait_for_saving();
        match self.keyrings.load_keyring() {
            LoadedKeyring::Found(mut keyring) => {
                // A restart may land on either side of replacing the family file.
                let mut family_area = self.areas.load_area(&keyring.family_key).ok();
                if let Some((new, _)) = &keyring.pending_family_key {
                    if family_area.is_none() {
                        family_area = self.areas.load_area(new).ok();
                        if family_area.is_some() {
                            keyring = FamilyKeys::only_keep_newest(keyring);
                        }
                    } else {
                        keyring.pending_family_key = None;
                    }
                    if family_area.is_some() {
                        // Both keys on disk also let the next start recover.
                        if let Err(error) = self.keyrings.rewrite_keyring(&keyring) {
                            tracing::warn!("could not clean up family keys: {error}");
                        }
                    }
                }
                self.session.hold_locked_household(keyring, family_area);
                StartOutcome::Locked
            }
            LoadedKeyring::Missing => StartOutcome::NoHousehold,
            LoadedKeyring::Unreadable(problem) => StartOutcome::Unreadable(problem),
        }
    }

    /// Founds a household with its first member and opens it.
    ///
    /// Slow on purpose, like every use of the PIN: run it off the UI thread.
    pub fn create_household(
        &mut self,
        draft: &HouseholdDraft,
        pin: &str,
    ) -> Result<CreateOutcome, SaveError> {
        let draft = match SetupRules::check_input(draft, pin) {
            Ok(draft) => draft,
            Err(problems) => return Ok(CreateOutcome::Invalid(problems)),
        };
        let keys = SecretProvider::draw_new_household_keys();
        let now = ClockProvider::read_clock();
        let household = HouseholdFactory::create(&draft, &keys.ids, now);
        let documents =
            HouseholdDocumentMapper::write_household(keys.ids.family_area_id, &household);
        let keyring =
            self.households
                .persist_household(pin, &keys.device_keys(), documents.clone())?;
        self.session.open_session(OpenHousehold {
            keyring,
            area_keys: vec![keys.family_key, keys.personal_key],
            documents,
        });
        Ok(CreateOutcome::Created(HouseholdSummary::from(&household)))
    }

    /// Opens the household with the app PIN. Slow on purpose.
    ///
    /// # Panics
    /// If [`SetupInteractors::start`] did not find a household before.
    pub fn unlock_app(&mut self, pin: &str) -> Result<UnlockOutcome, SaveError> {
        let personal_key = match self.personal_key.unlock(pin)? {
            PinCheck::Unlocked(key) => key,
            PinCheck::WrongPin => return Ok(UnlockOutcome::WrongPin),
            PinCheck::Wait(seconds) => return Ok(UnlockOutcome::Wait(seconds)),
        };
        // A sync must not save between loading and opening.
        let _saving = self.session.wait_for_saving();
        let keyring = self.session.read_locked_keyring();
        let area_keys = vec![keyring.family_key.clone(), personal_key];
        let documents = match self.areas.load_areas(&area_keys) {
            Ok(documents) => documents,
            Err(problem) => return Ok(UnlockOutcome::Unreadable(problem)),
        };
        let household = HouseholdDocumentMapper::read_household(&documents);
        self.session.open_session(OpenHousehold {
            keyring,
            area_keys,
            documents,
        });
        Ok(match SetupRules::determine_setup_state(&household) {
            SetupState::Ready(summary) => UnlockOutcome::Ready(summary),
            SetupState::SheetMissing(summary) => UnlockOutcome::SheetMissing(summary),
        })
    }
}

/// A device with made-up data, also for the tests of other interactors.
#[cfg(test)]
pub(crate) mod test_data {
    use mentalibra_core::household::AreaDocument;
    use mentalibra_store::{
        keys::{DeviceKeys, Keyring},
        keystore_provider::test_data::memory_keystore,
    };
    use mentalibra_sync::rendezvous_provider::RendezvousProvider;
    use tempfile::{TempDir, tempdir};

    use super::*;
    use crate::{
        pairing_interactors::{PairingInteractors, PairingListeners},
        private_interactors::PrivateInteractors,
        sync_notices::SyncNotices,
        sync_queue::{SyncPauses, SyncQueue},
    };

    pub const PIN: &str = "123456";

    /// A queue that no thread listens to.
    pub fn unheard_queue() -> SyncQueue {
        SyncQueue::new(SyncPauses::default()).0
    }

    pub struct TestDevice {
        pub folder: TempDir,
        pub(crate) keystore: KeystoreProvider,
    }

    impl TestDevice {
        pub fn new() -> Self {
            Self {
                folder: tempdir().unwrap(),
                keystore: memory_keystore(),
            }
        }

        pub fn launch_app(&self, session: &Session) -> SetupInteractors {
            SetupInteractors::new(self.folder.path(), self.keystore.clone(), session.clone())
        }

        pub fn save_household(&self, keys: &DeviceKeys, areas: Vec<AreaDocument>) -> Keyring {
            let files = HouseholdFileProvider::new(self.folder.path());
            let keyring =
                KeyringStore::new(files.clone(), KeyringProtector::new(self.keystore.clone()));
            HouseholdStore::new(AreaStore::new(files), keyring)
                .persist_household(PIN, keys, areas)
                .unwrap()
        }

        pub fn private_interactors(&self, session: &Session) -> PrivateInteractors {
            PrivateInteractors::new(self.folder.path(), self.keystore.clone(), session.clone())
        }

        pub fn pairing_interactors(
            &self,
            session: &Session,
            rendezvous: RendezvousProvider,
            listeners: PairingListeners,
        ) -> PairingInteractors {
            let keystore = self.keystore.clone();
            PairingInteractors::new(
                self.folder.path(),
                keystore,
                session.clone(),
                rendezvous,
                unheard_queue(),
                SyncNotices::default(),
                listeners,
            )
        }
    }

    pub fn draft() -> HouseholdDraft {
        HouseholdDraft {
            household_name: "Sample household".into(),
            member_name: "Alex".into(),
            device_name: "Test phone".into(),
        }
    }

    pub fn summary() -> HouseholdSummary {
        HouseholdSummary {
            household_name: "Sample household".into(),
            member_names: vec!["Alex".into()],
        }
    }
}

/// The interactions on real files, with every object dropped in between.
#[cfg(test)]
mod tests {
    use std::fs;

    use super::{test_data::*, *};

    fn launch(device: &TestDevice) -> SetupInteractors {
        device.launch_app(&Session::default())
    }

    #[test]
    fn new_device_has_no_household() {
        assert_eq!(
            launch(&TestDevice::new()).start(),
            StartOutcome::NoHousehold
        );
    }

    #[test]
    fn household_opens_with_the_pin_after_a_restart() {
        let device = TestDevice::new();
        let created = launch(&device).create_household(&draft(), PIN).unwrap();
        assert_eq!(created, CreateOutcome::Created(summary()));

        let mut app = launch(&device);
        assert_eq!(app.start(), StartOutcome::Locked);
        assert_eq!(
            app.unlock_app(PIN).unwrap(),
            UnlockOutcome::SheetMissing(summary())
        );
        assert_eq!(app.session.read_open_household().documents.len(), 2);
    }

    #[test]
    fn wrong_pin_opens_nothing_and_can_be_corrected() {
        let device = TestDevice::new();
        launch(&device).create_household(&draft(), PIN).unwrap();

        let mut app = launch(&device);
        app.start();
        assert_eq!(app.unlock_app("654321").unwrap(), UnlockOutcome::WrongPin);
        assert!(!app.session.is_open());
        assert_eq!(
            app.unlock_app(PIN).unwrap(),
            UnlockOutcome::SheetMissing(summary())
        );
        assert!(app.session.is_open());
        // A second tap on the button must not harm.
        assert_eq!(
            app.unlock_app(PIN).unwrap(),
            UnlockOutcome::SheetMissing(summary())
        );
    }

    #[test]
    fn fifth_wrong_pin_means_waiting() {
        let device = TestDevice::new();
        launch(&device).create_household(&draft(), PIN).unwrap();

        let mut app = launch(&device);
        app.start();
        for _ in 0..5 {
            assert_eq!(app.unlock_app("654321").unwrap(), UnlockOutcome::WrongPin);
        }
        assert!(matches!(
            app.unlock_app(PIN).unwrap(),
            UnlockOutcome::Wait(1..=30)
        ));
        assert!(!app.session.is_open());
    }

    #[test]
    fn founding_opens_the_household() {
        let device = TestDevice::new();
        let mut app = launch(&device);
        app.create_household(&draft(), PIN).unwrap();
        let open = app.session.read_open_household();
        assert_eq!(open.area_keys.len(), 2);
        assert_eq!(open.documents.len(), 2);
    }

    #[test]
    fn invalid_input_saves_nothing() {
        let device = TestDevice::new();
        let mut app = launch(&device);
        let outcome = app.create_household(&draft(), "12345").unwrap();
        assert_eq!(
            outcome,
            CreateOutcome::Invalid(vec![InputProblem::PinTooShort])
        );
        assert_eq!(fs::read_dir(device.folder.path()).unwrap().count(), 0);
        assert!(!app.session.is_open());
    }

    #[test]
    fn existing_household_is_never_overwritten() {
        let device = TestDevice::new();
        let mut app = launch(&device);
        app.create_household(&draft(), PIN).unwrap();
        let mut second = draft();
        second.household_name = "Other household".into();
        assert!(matches!(
            app.create_household(&second, PIN),
            Err(SaveError::HouseholdExists)
        ));

        let mut app = launch(&device);
        app.start();
        assert_eq!(
            app.unlock_app(PIN).unwrap(),
            UnlockOutcome::SheetMissing(summary())
        );
    }

    #[test]
    fn damaged_files_are_reported() {
        let device = TestDevice::new();
        launch(&device).create_household(&draft(), PIN).unwrap();

        let mut app = launch(&device);
        app.start();
        fs::remove_dir_all(device.folder.path().join("areas")).unwrap();
        assert!(matches!(
            app.unlock_app(PIN).unwrap(),
            UnlockOutcome::Unreadable(StoreProblem::AreaMissing(_))
        ));
        assert!(!app.session.is_open());

        fs::write(device.folder.path().join("keyring"), b"").unwrap();
        assert_eq!(
            launch(&device).start(),
            StartOutcome::Unreadable(StoreProblem::KeyringDamaged)
        );
    }
}
