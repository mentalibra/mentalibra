//! Changes the family encryption key while keeping the on-disk household readable.

use std::{fmt, path::Path};

use mentalibra_core::{
    area_merge::AreaMerge,
    household::{AreaDocument, DeviceId, FamilyKeyUpdate, Household, RecoveryCode},
    household_document_mapper::HouseholdDocumentMapper as Mapper,
    received_area_rules::ReceivedAreaRules,
};
use mentalibra_store::{
    area_store::AreaStore,
    household_file_provider::HouseholdFileProvider,
    key_wrapper::KeyWrapper,
    keyring_protector::KeyringProtector,
    keyring_store::KeyringStore,
    keys::{AreaKey, KeyedArea, Keyring},
    keystore_provider::KeystoreProvider,
    save_error::SaveError,
    secret_provider::SecretProvider,
};

use crate::{
    area_changes::AreaChanges,
    clock_provider::ClockProvider,
    family_key_update_factory::FamilyKeyUpdateFactory,
    family_keys::FamilyKeys,
    household_devices::HouseholdDevices,
    key_rotation_rules::{KeyRecipients, KeyRotationRules, KeyStep},
    session::Session,
    sync_notices::{SyncNotice, SyncNotices},
    sync_queue::{SyncQueue, SyncTrigger},
};

#[derive(Debug)]
pub enum RotationProblem {
    Unavailable,
    RecoveryCodeRequired,
    WrongRecoveryCode,
    Save(SaveError),
}

impl From<SaveError> for RotationProblem {
    fn from(error: SaveError) -> Self {
        Self::Save(error)
    }
}

impl fmt::Display for RotationProblem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable => formatter.write_str("the selected device cannot be removed"),
            Self::RecoveryCodeRequired => {
                formatter.write_str("the current recovery sheet is required")
            }
            Self::WrongRecoveryCode => {
                formatter.write_str("the code does not match the current recovery sheet")
            }
            Self::Save(error) => error.fmt(formatter),
        }
    }
}

/// What became of the family key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AdoptedKey {
    /// This device uses the best key it can.
    Current,
    /// This device issued a new one.
    Reissued,
}

/// Everything that decides about the family key.
struct KeyState {
    document: AreaDocument,
    keyring: Keyring,
    household: Household,
    updates: Vec<FamilyKeyUpdate>,
    recipients: KeyRecipients,
}

#[derive(Debug, Clone)]
pub struct FamilyKeyRotation {
    session: Session,
    areas: AreaStore,
    keyrings: KeyringStore,
    area_changes: AreaChanges,
    sync_queue: SyncQueue,
    notices: SyncNotices,
}

impl FamilyKeyRotation {
    pub fn new(
        folder: &Path,
        keystore: KeystoreProvider,
        session: Session,
        sync_queue: SyncQueue,
        notices: SyncNotices,
    ) -> Self {
        let files = HouseholdFileProvider::new(folder);
        let areas = AreaStore::new(files.clone());
        Self {
            area_changes: AreaChanges::new(
                session.clone(),
                areas.clone(),
                sync_queue.clone(),
                notices.clone(),
            ),
            session,
            areas,
            keyrings: KeyringStore::new(files, KeyringProtector::new(keystore)),
            sync_queue,
            notices,
        }
    }

    /// Removes a device. The removal is saved first and holds even if the key
    /// cannot be changed right now; [`FamilyKeyRotation::catch_up`] does that
    /// later.
    pub fn run(
        &self,
        target: DeviceId,
        code: Option<&RecoveryCode>,
    ) -> Result<(), RotationProblem> {
        let saving = self.session.wait_for_saving();
        self.save_removal(target, code)?;
        // Always a new key, even if the last update left the device out: it may
        // have got the key while joining.
        if let Some(state) = self.read_key_state() {
            self.replace_key(state);
        }
        self.check_sheet();
        drop(saving);
        self.sync_queue.add(SyncTrigger::Changed);
        Ok(())
    }

    /// Takes over a family document that another device sent, unless it breaks
    /// what this device has, and then the key that counts from now on.
    pub fn receive(&self, received: AreaDocument, sender: DeviceId) -> Result<(), SaveError> {
        let saving = self.session.wait_for_saving();
        let Some(open) = self.session.read_syncable_household() else {
            return Ok(());
        };
        // The sync snapshot omits device-local vault fields. They must be kept.
        let keyring = self.session.read_locked_keyring();
        let own = open.into_family_area().document;
        let current = Mapper::read_household(std::slice::from_ref(&own));
        if !HouseholdDevices::is_active(&current, sender) {
            return Ok(());
        }
        let checked = AreaMerge::run(own.clone(), received)
            .map_err(|problem| SyncNotice::from((problem, sender)))
            .and_then(|merged| {
                ReceivedAreaRules::check_merged_area(&own, &merged)
                    .map_err(|problem| SyncNotice::from((problem, sender)))?;
                Ok(merged)
            });
        match checked {
            Ok(document) => self.area_changes.save_received(document, keyring)?,
            Err(notice) => {
                self.notices.add(notice);
                return Ok(());
            }
        }
        let step = self.adopt_key();
        self.check_sheet();
        drop(saving);
        self.ask_for_sync(step);
        Ok(())
    }

    /// Finishes a change of the key that was interrupted.
    pub fn catch_up(&self) {
        let saving = self.session.wait_for_saving();
        let step = self.adopt_key();
        self.check_sheet();
        drop(saving);
        self.ask_for_sync(step);
    }

    /// Only a key of this device is news for the others. Otherwise two devices
    /// would go on calling each other.
    fn ask_for_sync(&self, step: AdoptedKey) {
        if step == AdoptedKey::Reissued {
            self.sync_queue.add(SyncTrigger::Changed);
        }
    }

    /// Saves that the device is removed, still with the key of today. The
    /// caller waited for saving.
    fn save_removal(
        &self,
        target: DeviceId,
        code: Option<&RecoveryCode>,
    ) -> Result<(), RotationProblem> {
        let open = self.session.read_open_household();
        let keyring = open.keyring.clone();
        let mut document = open.into_family_area().document;
        let household = Mapper::read_household(std::slice::from_ref(&document));
        let removed = HouseholdDevices::remove(
            &household,
            keyring.device_id,
            target,
            ClockProvider::read_clock(),
        )
        .ok_or(RotationProblem::Unavailable)?;
        if let Some(sheet) = household
            .recovery
            .filter(|sheet| sheet.sealing_public_key.is_none())
        {
            let code = code.ok_or(RotationProblem::RecoveryCodeRequired)?;
            let prepared = KeyWrapper::prepare_recovery_wrap(code, &sheet)
                .map_err(|_| RotationProblem::WrongRecoveryCode)?;
            document = Mapper::write_recovery_wrap(document, &prepared);
        }
        let document = Mapper::write_device(document, &removed);
        self.area_changes.save_received(document, keyring)?;
        Ok(())
    }

    /// Uses the family key that counts, or issues a new one if that key
    /// reaches the wrong devices. Whatever cannot be used is noted, and this
    /// device goes on with its key. The caller waited for saving.
    fn adopt_key(&self) -> AdoptedKey {
        let Some(state) = self.read_key_state() else {
            return AdoptedKey::Current;
        };
        let KeyState {
            keyring,
            household,
            updates,
            recipients,
            ..
        } = &state;
        match KeyRotationRules::decide_key_step(updates, household, recipients, keyring) {
            KeyStep::Keep => AdoptedKey::Current,
            KeyStep::Reissue => self.replace_key(state),
            KeyStep::Adopt {
                newest_author,
                wrapped_keys,
            } => {
                let secret = &keyring.device_secrets.sealing;
                match KeyWrapper::unwrap_first_usable(&wrapped_keys, secret) {
                    Some((key, author)) => {
                        self.save_rotation(state.document, state.keyring, key, author);
                    }
                    None => self.notices.add(SyncNotice::UnusableKey(newest_author)),
                }
                AdoptedKey::Current
            }
        }
    }

    /// Looks at the open family area and notes whose public keys cannot be
    /// used. `None` if it is not open.
    fn read_key_state(&self) -> Option<KeyState> {
        let open = self.session.read_syncable_household()?;
        // The sync snapshot omits device-local vault fields. They must be kept.
        let keyring = self.session.read_locked_keyring();
        let document = open.into_family_area().document;
        let household = Mapper::read_household(std::slice::from_ref(&document));
        let usable = KeyWrapper::check_public_keys(&household);
        let recipients = KeyRotationRules::choose_recipients(&household, &usable);
        self.notices
            .forget(|notice| matches!(notice, SyncNotice::UnusableKey(_)));
        for device_id in &recipients.left_out_devices {
            self.notices.add(SyncNotice::UnusableKey(*device_id));
        }
        Some(KeyState {
            updates: Mapper::read_family_key_updates(&document),
            document,
            keyring,
            household,
            recipients,
        })
    }

    /// Notes whether the recovery sheet still opens the key in use.
    fn check_sheet(&self) {
        let Some(open) = self.session.read_syncable_household() else {
            return;
        };
        let household = Mapper::read_household(&open.documents);
        let usable = KeyWrapper::check_public_keys(&household);
        if KeyRotationRules::is_sheet_outdated(&household, &usable, &open.keyring) {
            self.notices.add(SyncNotice::UnusableSheet);
        } else {
            self.notices
                .forget(|notice| *notice == SyncNotice::UnusableSheet);
        }
    }

    fn replace_key(&self, state: KeyState) -> AdoptedKey {
        let KeyState {
            document,
            keyring,
            household,
            updates,
            recipients,
        } = state;
        let author = keyring.device_id;
        let newest = KeyRotationRules::select(&updates, &household, keyring.family_key.version);
        let Some(version) = KeyRotationRules::choose_next_version(newest, &keyring) else {
            let last_author = newest.map_or(author, |update| update.author);
            self.notices.add(SyncNotice::UnusableKey(last_author));
            return AdoptedKey::Current;
        };
        let key = SecretProvider::draw_rotated_key(document.area_id, version);
        let update = FamilyKeyUpdateFactory::create(author, &key, &recipients);
        let document = Mapper::write_family_key_update(document, &update);
        if self.save_rotation(document, keyring, key, author) {
            AdoptedKey::Reissued
        } else {
            AdoptedKey::Current
        }
    }

    /// Returns whether the key is in use. If not, the old one still is, and
    /// the next [`FamilyKeyRotation::catch_up`] tries again.
    fn save_rotation(
        &self,
        document: AreaDocument,
        keyring: Keyring,
        key: AreaKey,
        author: DeviceId,
    ) -> bool {
        self.write_rotation(document, keyring, key, author)
            .inspect_err(|error| tracing::warn!("the family key was not changed: {error}"))
            .is_ok()
    }

    fn write_rotation(
        &self,
        document: AreaDocument,
        keyring: Keyring,
        key: AreaKey,
        author: DeviceId,
    ) -> Result<(), SaveError> {
        if keyring.pending_family_key.is_some() {
            // A previous write may have replaced the file before reporting a
            // directory sync error. Restore the published snapshot durably
            // before replacing either of the two staged keys.
            if let Some(open) = self.session.read_syncable_household() {
                self.areas.save_area(&mut open.into_family_area())?;
            }
        }
        let staged = FamilyKeys::add(keyring, key.clone(), author);
        self.keyrings.rewrite_keyring(&staged)?;
        // A PIN write after an interrupted rotation must preserve both keys.
        self.session.replace_keyring(staged.clone());
        let mut area = KeyedArea { document, key };
        self.areas.save_area(&mut area)?;
        let active = FamilyKeys::only_keep_newest(staged);
        self.session
            .install_family_area(active.clone(), area.document);
        if let Err(error) = self.keyrings.rewrite_keyring(&active) {
            // The staged ring still opens the new file. Startup retries cleanup.
            tracing::warn!("could not clean up family keys: {error}");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup_interactors::{
        StartOutcome, UnlockOutcome,
        test_data::{PIN, TestDevice, draft, unheard_queue},
    };

    #[test]
    fn every_problem_says_what_went_wrong() {
        let messages: Vec<String> = [
            RotationProblem::Unavailable,
            RotationProblem::RecoveryCodeRequired,
            RotationProblem::WrongRecoveryCode,
        ]
        .iter()
        .map(ToString::to_string)
        .collect();
        assert!(messages.iter().all(|message| !message.is_empty()));
        assert!(messages[0].contains("cannot be removed"), "{messages:?}");
        assert!(messages[2].contains("does not match"), "{messages:?}");
    }

    #[test]
    fn restart_can_read_the_family_file_before_and_after_replacing_it() {
        let device = TestDevice::new();
        let original = Session::default();
        device
            .launch_app(&original)
            .create_household(&draft(), PIN)
            .unwrap();
        let rotation = FamilyKeyRotation::new(
            device.folder.path(),
            device.keystore.clone(),
            original.clone(),
            unheard_queue(),
            SyncNotices::default(),
        );
        let old = original.read_locked_keyring();
        let new =
            SecretProvider::draw_rotated_key(old.family_key.area_id, old.family_key.version + 1);
        let staged = FamilyKeys::add(old.clone(), new.clone(), old.device_id);
        let start = |expected: &AreaKey| {
            let session = Session::default();
            let mut app = device.launch_app(&session);
            assert_eq!(app.start(), StartOutcome::Locked);
            assert!(matches!(
                app.unlock_app(PIN).unwrap(),
                UnlockOutcome::SheetMissing(_)
            ));
            let active = session.read_locked_keyring();
            assert_eq!(active.family_key.secret.expose(), expected.secret.expose());
            assert!(active.pending_family_key.is_none());
        };

        // Crash before replacing the family file.
        rotation.keyrings.rewrite_keyring(&staged).unwrap();
        start(&old.family_key);

        // Crash after replacing the family file, before dropping its old key.
        rotation.keyrings.rewrite_keyring(&staged).unwrap();
        let mut area = original.read_open_household().into_family_area();
        area.key = new.clone();
        rotation.areas.save_area(&mut area).unwrap();
        start(&new);

        // Cleanup is itself durable.
        start(&new);
    }
    /// A founded household with another device that is still active.
    fn rotation_with_two_devices() -> (TestDevice, FamilyKeyRotation, DeviceId) {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        let rotation = FamilyKeyRotation::new(
            device.folder.path(),
            device.keystore.clone(),
            session.clone(),
            unheard_queue(),
            SyncNotices::default(),
        );
        let mut area = session.read_open_household().into_family_area();
        let household = Mapper::read_household(std::slice::from_ref(&area.document));
        let mut other = household.devices[0].clone();
        other.device_id = DeviceId::from_bytes([1; 16]);
        area.document = Mapper::write_device(area.document, &other);
        rotation.area_changes.commit(area).unwrap();
        (device, rotation, other.device_id)
    }

    fn household_of(rotation: &FamilyKeyRotation) -> Household {
        Mapper::read_household(&rotation.session.read_open_household().documents)
    }

    #[test]
    fn a_removal_holds_without_the_new_key_which_follows_later() {
        let (device, rotation, other) = rotation_with_two_devices();
        rotation.save_removal(other, None).unwrap();

        // The app ended before the key was changed.
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.start();
        app.unlock_app(PIN).unwrap();
        let restarted = FamilyKeyRotation::new(
            device.folder.path(),
            device.keystore.clone(),
            session.clone(),
            unheard_queue(),
            SyncNotices::default(),
        );
        assert!(!HouseholdDevices::is_active(
            &household_of(&restarted),
            other
        ));
        let version = || session.read_locked_keyring().family_key.version;
        assert_eq!(version(), 1);

        // Both keys are kept if the family file cannot be written.
        let areas = device.folder.path().join("areas");
        let backup = device.folder.path().join("saved-areas");
        std::fs::rename(&areas, &backup).unwrap();
        std::fs::write(&areas, b"in the way").unwrap();
        restarted.catch_up();
        assert_eq!(version(), 1);
        assert!(session.read_locked_keyring().pending_family_key.is_some());
        std::fs::remove_file(&areas).unwrap();
        std::fs::rename(&backup, &areas).unwrap();

        restarted.catch_up();
        assert_eq!(version(), 2);
        assert!(session.read_locked_keyring().pending_family_key.is_none());
        restarted.catch_up();
        assert_eq!(version(), 2, "only once");
    }

    #[test]
    fn an_unusable_recovery_sheet_does_not_stop_a_removal() {
        let (_device, rotation, other) = rotation_with_two_devices();
        let mut area = rotation.session.read_open_household().into_family_area();
        let code = crate::recovery_code_factory::RecoveryCodeFactory::create(
            &SecretProvider::draw_recovery_digits(),
        );
        let mut sheet =
            KeyWrapper::wrap_with_recovery_code(&code, &area.key, ClockProvider::read_clock());
        sheet.sealing_public_key = Some([0; 32]);
        area.document = Mapper::write_recovery_wrap(area.document, &sheet);
        rotation.area_changes.commit(area).unwrap();
        rotation.catch_up();
        assert_eq!(rotation.notices.list(), [], "it still opens this key");
        rotation.run(other, None).unwrap();
        assert_eq!(rotation.notices.list(), [SyncNotice::UnusableSheet]);
        assert!(!HouseholdDevices::is_active(
            &household_of(&rotation),
            other
        ));
        let version = || rotation.session.read_locked_keyring().family_key.version;
        assert_eq!(version(), 2);
        rotation.catch_up();
        assert_eq!(version(), 2, "the sheet does not count as missing");
        assert_eq!(rotation.notices.list(), [SyncNotice::UnusableSheet]);

        // Confirming a new sheet ends it.
        let mut area = rotation.session.read_open_household().into_family_area();
        let sheet =
            KeyWrapper::wrap_with_recovery_code(&code, &area.key, ClockProvider::read_clock());
        area.document = Mapper::write_recovery_wrap(area.document, &sheet);
        rotation.area_changes.commit(area).unwrap();
        rotation.catch_up();
        assert_eq!(rotation.notices.list(), []);
        assert_eq!(version(), 3, "the new sheet gets a key");
    }

    #[test]
    fn a_locked_app_without_a_readable_household_has_nothing_to_catch_up() {
        let device = TestDevice::new();
        let rotation = FamilyKeyRotation::new(
            device.folder.path(),
            device.keystore.clone(),
            Session::default(),
            unheard_queue(),
            SyncNotices::default(),
        );
        rotation.catch_up();
    }
}
