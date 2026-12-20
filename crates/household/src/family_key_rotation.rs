//! Changes the family encryption key while keeping the on-disk household readable.

use std::{fmt, path::Path};

use mentalibra_core::{
    area_merge::AreaMerge,
    household::{AreaDocument, DeviceId, FamilyKeyUpdate, RecoveryCode},
    household_document_mapper::HouseholdDocumentMapper as Mapper,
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
    clock_provider::ClockProvider,
    family_keys::FamilyKeys,
    household_devices::HouseholdDevices,
    key_rotation_rules::KeyRotationRules,
    session::Session,
    sync_queue::{SyncQueue, SyncTrigger},
};

#[derive(Debug)]
pub enum RotationProblem {
    Unavailable,
    RecoveryCodeRequired,
    WrongRecoveryCode,
    InvalidUpdate,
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
            Self::InvalidUpdate => formatter.write_str("the family key update could not be opened"),
            Self::Save(error) => error.fmt(formatter),
        }
    }
}

#[derive(Debug)]
pub struct FamilyKeyRotation {
    session: Session,
    areas: AreaStore,
    keyrings: KeyringStore,
    sync_queue: SyncQueue,
}

impl FamilyKeyRotation {
    pub fn new(
        folder: &Path,
        keystore: KeystoreProvider,
        session: Session,
        sync_queue: SyncQueue,
    ) -> Self {
        let files = HouseholdFileProvider::new(folder);
        Self {
            session,
            areas: AreaStore::new(files.clone()),
            keyrings: KeyringStore::new(files, KeyringProtector::new(keystore)),
            sync_queue,
        }
    }

    /// The revocation and its key update are written into the same document.
    pub fn run(
        &self,
        target: DeviceId,
        code: Option<&RecoveryCode>,
    ) -> Result<(), RotationProblem> {
        let saving = self.session.wait_for_saving();
        let open = self.session.read_open_household();
        let keyring = open.keyring.clone();
        let family = open.into_family_area();
        let household = Mapper::read_household(std::slice::from_ref(&family.document));
        let removed = HouseholdDevices::remove(
            &household,
            keyring.device_id,
            target,
            ClockProvider::read_clock(),
        )
        .ok_or(RotationProblem::Unavailable)?;
        let mut document = family.document;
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
        self.replace_key(document, keyring)?;
        drop(saving);
        self.sync_queue.add(SyncTrigger::Changed);
        Ok(())
    }

    /// Merges the received family document and adopts its winning key.
    pub fn receive(&self, received: AreaDocument, sender: DeviceId) -> Result<(), RotationProblem> {
        let saving = self.session.wait_for_saving();
        let Some(open) = self.session.read_syncable_household() else {
            return Ok(());
        };
        let keyring = open.keyring.clone();
        let family = open.into_family_area();
        let current = Mapper::read_household(std::slice::from_ref(&family.document));
        if !current
            .devices
            .iter()
            .any(|device| device.device_id == sender && device.removal.is_none())
        {
            return Ok(());
        }
        let document = AreaMerge::run(family.document, received)
            .map_err(|_| RotationProblem::InvalidUpdate)?;
        let household = Mapper::read_household(std::slice::from_ref(&document));
        let updates = Mapper::read_family_key_updates(&document);
        let still_active = household
            .devices
            .iter()
            .any(|device| device.device_id == keyring.device_id && device.removal.is_none());
        let winner = KeyRotationRules::select(&updates).filter(|_| still_active);
        if let Some(update) = winner {
            if KeyRotationRules::needs_reissue(update, &household) {
                self.replace_key(document, keyring)?;
                drop(saving);
                self.sync_queue.add(SyncTrigger::Changed);
                return Ok(());
            }
            if KeyRotationRules::is_newer(update, &keyring) {
                let wrapped = update
                    .devices
                    .iter()
                    .find(|(device, _)| *device == keyring.device_id)
                    .map(|(_, key)| key)
                    .ok_or(RotationProblem::InvalidUpdate)?;
                if wrapped.version != update.version || wrapped.area_id != document.area_id {
                    return Err(RotationProblem::InvalidUpdate);
                }
                let key = KeyWrapper::unwrap_with_device(wrapped, &keyring.device_secrets.sealing)
                    .map_err(|_| RotationProblem::InvalidUpdate)?;
                return self.save_rotation(document, keyring, key, update.author);
            }
        }
        let mut area = KeyedArea {
            document,
            key: keyring.family_key.clone(),
        };
        self.areas.save_area(&mut area)?;
        self.session.install_family_area(keyring, area.document);
        Ok(())
    }

    fn replace_key(&self, document: AreaDocument, keyring: Keyring) -> Result<(), RotationProblem> {
        let household = Mapper::read_household(std::slice::from_ref(&document));
        if !household
            .devices
            .iter()
            .any(|device| device.device_id == keyring.device_id && device.removal.is_none())
        {
            return Err(RotationProblem::Unavailable);
        }
        let updates = Mapper::read_family_key_updates(&document);
        let seen = KeyRotationRules::select(&updates).map_or(0, |update| update.version);
        let version = seen
            .max(keyring.family_key.version)
            .checked_add(1)
            .ok_or(RotationProblem::InvalidUpdate)?;
        let key = SecretProvider::draw_rotated_key(document.area_id, version);
        let devices = household
            .devices
            .iter()
            .filter(|device| device.removal.is_none())
            .map(|device| {
                KeyWrapper::wrap_rotated_key(&key, &device.public_keys.sealing)
                    .map(|wrap| (device.device_id, wrap))
            })
            .collect::<Option<_>>()
            .ok_or(RotationProblem::InvalidUpdate)?;
        let recovery = match household.recovery {
            Some(sheet) => Some((
                sheet.sheet_id,
                KeyWrapper::wrap_for_recovery_sheet(&key, &sheet)
                    .ok_or(RotationProblem::RecoveryCodeRequired)?,
            )),
            None => None,
        };
        let author = keyring.device_id;
        let update = FamilyKeyUpdate {
            author,
            version,
            devices,
            recovery,
        };
        let document = Mapper::write_family_key_update(document, &update);
        self.save_rotation(document, keyring, key, author)
    }

    fn save_rotation(
        &self,
        document: AreaDocument,
        keyring: Keyring,
        key: AreaKey,
        author: DeviceId,
    ) -> Result<(), RotationProblem> {
        if keyring.pending_family_key.is_some() {
            // A previous write may have replaced the file before reporting a
            // directory sync error. Restore the published snapshot durably
            // before replacing either of the two staged keys.
            let mut current = self
                .session
                .read_syncable_household()
                .ok_or(RotationProblem::InvalidUpdate)?
                .into_family_area();
            self.areas.save_area(&mut current)?;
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
}
