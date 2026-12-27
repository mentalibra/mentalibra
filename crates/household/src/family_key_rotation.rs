//! Changes the family encryption key while keeping the on-disk household readable.

use std::path::Path;

use mentalibra_core::{
    area_merge::AreaMerge,
    household::{AreaDocument, DeviceId, VerifiedKeyUpdate},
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
    message_signer::MessageSigner,
    save_error::SaveError,
    secret_provider::SecretProvider,
};

use crate::{
    area_changes::AreaChanges,
    family_key_update_factory::FamilyKeyUpdateFactory,
    family_keys::FamilyKeys,
    household_devices::HouseholdDevices,
    key_rotation_rules::{KeyRecipients, KeyRotationRules, KeyStep},
    session::{KnownDevices, Session},
    sync_notices::{SyncNotice, SyncNotices},
    sync_queue::SyncQueue,
};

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
    known: KnownDevices,
    updates: Vec<VerifiedKeyUpdate>,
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

    /// Gives the household the key it needs after this device changed the
    /// device log. If that fails now, [`FamilyKeyRotation::catch_up`] does it
    /// later.
    pub fn run(&self) {
        let saving = self.session.wait_for_saving();
        self.adopt_key();
        drop(saving);
        self.ask_for_sync(AdoptedKey::Reissued);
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
        let access = self.session.read_known_devices().access;
        if HouseholdDevices::find_active(&access, sender).is_none() {
            return Ok(());
        }
        let checked = AreaMerge::run(own.clone(), received)
            .map_err(|problem| SyncNotice::from((problem, sender)))
            .and_then(|merged| {
                ReceivedAreaRules::check_merged_area(&own, &merged.document)
                    .map_err(|problem| SyncNotice::from((problem, sender)))?;
                Ok(merged)
            });
        match checked {
            Ok(merged) => {
                self.area_changes.save_received(merged.document, keyring)?;
                self.notices.add_repair(merged.is_repaired);
            }
            Err(notice) => {
                self.notices.add(notice);
                return Ok(());
            }
        }
        let step = self.adopt_key();
        drop(saving);
        self.ask_for_sync(step);
        Ok(())
    }

    /// Finishes a change of the key that was interrupted.
    pub fn catch_up(&self) {
        let saving = self.session.wait_for_saving();
        let step = self.adopt_key();
        drop(saving);
        self.ask_for_sync(step);
    }

    /// Only a key of this device is news for the others. Otherwise two devices
    /// would go on calling each other.
    fn ask_for_sync(&self, step: AdoptedKey) {
        if step == AdoptedKey::Reissued {
            let family_key = self.session.read_locked_keyring().family_key;
            self.sync_queue.add_change(family_key.area_id);
        }
    }

    /// Uses the family key that counts, or issues a new one if none fits the
    /// household or can be opened. Whose key cannot be used is noted. The
    /// caller waited for saving.
    fn adopt_key(&self) -> AdoptedKey {
        let Some(state) = self.read_key_state() else {
            return AdoptedKey::Current;
        };
        let KeyState {
            keyring,
            known,
            updates,
            recipients,
            ..
        } = &state;
        let wrapped_keys =
            match KeyRotationRules::decide_key_step(updates, known, recipients, keyring) {
                KeyStep::Keep => return AdoptedKey::Current,
                KeyStep::Reissue => return self.replace_key(state),
                KeyStep::Adopt(wrapped_keys) => wrapped_keys,
            };
        let secret = &keyring.device_secrets.sealing;
        let opened = KeyWrapper::unwrap_first_usable(&wrapped_keys, secret);
        let best_author = wrapped_keys.first().map(|(author, _)| *author);
        let author = opened.as_ref().map(|(_, author)| *author);
        if let Some(best_author) = best_author.filter(|best| Some(*best) != author) {
            self.notices.add(SyncNotice::UnusableKey(best_author));
        }
        match opened {
            Some((key, _)) if KeyRotationRules::is_in_use(&key, keyring) => AdoptedKey::Current,
            Some((key, author)) => {
                self.save_rotation(state.document, state.keyring, key, author);
                AdoptedKey::Current
            }
            None if KeyRotationRules::may_reissue(&known.access) => self.replace_key(state),
            None => AdoptedKey::Current,
        }
    }

    /// Looks at the open family area and notes which device or sheet cannot
    /// get the family key. `None` if it is not open.
    fn read_key_state(&self) -> Option<KeyState> {
        let open = self.session.read_syncable_household()?;
        // The sync snapshot omits device-local vault fields. They must be kept.
        let keyring = self.session.read_locked_keyring();
        let document = open.into_family_area().document;
        let known = self.session.read_known_devices();
        let usable = KeyWrapper::check_public_keys(&known.access);
        let recipients = KeyRotationRules::choose_recipients(&known.access, &usable);
        self.notices
            .forget(|notice| matches!(notice, SyncNotice::UnusableKey(_)));
        for device_id in &recipients.left_out_devices {
            self.notices.add(SyncNotice::UnusableKey(*device_id));
        }
        if KeyRotationRules::is_sheet_unusable(&known.access, &usable) {
            self.notices.add(SyncNotice::UnusableSheet);
        } else {
            self.notices
                .forget(|notice| *notice == SyncNotice::UnusableSheet);
        }
        let updates = Mapper::read_family_key_updates(&document);
        Some(KeyState {
            updates: updates
                .iter()
                .filter_map(|signed| MessageSigner::verify_key_update(signed).ok())
                .collect(),
            document,
            keyring,
            known,
            recipients,
        })
    }

    fn replace_key(&self, state: KeyState) -> AdoptedKey {
        let KeyState {
            document,
            keyring,
            known,
            recipients,
            ..
        } = state;
        let Some(version) = FamilyKeyUpdateFactory::count_version(&known.log) else {
            return AdoptedKey::Current;
        };
        let key = SecretProvider::draw_rotated_key(document.area_id, version);
        let author = keyring.device_id;
        let secrets = &keyring.device_secrets;
        let endpoint_key = secrets.public_keys().endpoint;
        let update = FamilyKeyUpdateFactory::create(&known.log, endpoint_key, &key, &recipients);
        let signed = MessageSigner::sign_key_update(&update, &secrets.endpoint);
        let document = Mapper::write_family_key_update(document, author, &signed);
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
    use mentalibra_core::{
        device_log::{LogChange, Ownership},
        log_identifiers::LogIdentifiers,
    };

    use super::*;
    use crate::{
        recovery_code_factory::RecoveryCodeFactory,
        setup_interactors::{
            StartOutcome, UnlockOutcome,
            test_data::{PIN, TestDevice, draft, unheard_queue},
        },
    };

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
        let other = device.add_device(&session, Ownership::OwnDevice);
        let other = LogIdentifiers::device_id(&other.public_keys().endpoint);
        (device, rotation, other)
    }

    #[test]
    fn a_removal_holds_without_the_new_key_which_follows_later() {
        let (device, rotation, other) = rotation_with_two_devices();
        device.remove_device(&rotation.session, other);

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
        let access = session.read_known_devices().access;
        assert_eq!(HouseholdDevices::find_active(&access, other), None);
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
        assert_eq!(version(), 3);
        assert!(session.read_locked_keyring().pending_family_key.is_none());
        restarted.catch_up();
        assert_eq!(version(), 3, "only once");
    }

    #[test]
    fn an_unusable_recovery_sheet_does_not_stop_a_removal() {
        let (device, rotation, other) = rotation_with_two_devices();
        let digits = SecretProvider::draw_recovery_digits();
        let sheet = KeyWrapper::create_sheet(&RecoveryCodeFactory::create(&digits));
        let mut unusable = sheet;
        unusable.sealing_public_key = [0; 32];
        let replace_sheet = |sheet| {
            let change = LogChange::SheetReplaced(sheet);
            let changes = device.log_changes(&rotation.session);
            changes.write(vec![change]).unwrap();
        };
        let version = || rotation.session.read_locked_keyring().family_key.version;
        assert_eq!(rotation.notices.list(), []);
        replace_sheet(unusable);
        device.remove_device(&rotation.session, other);
        rotation.run();
        assert_eq!(rotation.notices.list(), [SyncNotice::UnusableSheet]);
        assert_eq!(version(), 4);
        rotation.catch_up();
        assert_eq!(version(), 4, "the sheet does not count as missing");
        assert_eq!(rotation.notices.list(), [SyncNotice::UnusableSheet]);

        // Confirming a new sheet ends it.
        replace_sheet(sheet);
        rotation.catch_up();
        assert_eq!(rotation.notices.list(), []);
        assert_eq!(version(), 5, "the new sheet gets a key");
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
