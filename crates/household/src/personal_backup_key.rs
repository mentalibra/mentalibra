//! What this device needs to back up the private area while it is locked.

use mentalibra_core::{device_log::LogSheet, household_document_mapper::HouseholdDocumentMapper};
use mentalibra_store::{
    backup::SealedPersonalKey, backup_settings_store::BackupSettingsStore, key_wrapper::KeyWrapper,
    keys::AreaKey, save_error::SaveError,
};

use crate::session::{OpenHousehold, PersonalSheet, Session};

/// Keeps the personal key of this device ready for the backups, wrapped so that
/// only the personal sheet opens it.
#[derive(Debug, Clone)]
pub struct PersonalBackupKey {
    session: Session,
    settings: BackupSettingsStore,
}

impl PersonalBackupKey {
    pub const fn new(session: Session, settings: BackupSettingsStore) -> Self {
        Self { session, settings }
    }

    /// To call before the sheet is replaced: if the app ended right afterwards,
    /// backups would still be made for the former one. [`Self::refresh`] brings
    /// the key back. The caller waited for saving.
    pub fn forget(&self) -> Result<(), SaveError> {
        if self.settings.load_settings().personal_key.is_some() {
            self.settings
                .change_settings(|settings| settings.personal_key = None)?;
        }
        Ok(())
    }

    /// The key, unless the file of the private area belongs to another sheet by
    /// now. The caller waited for saving, so that the key fits the file read
    /// at the same time.
    pub fn read(&self) -> Option<SealedPersonalKey> {
        let kept = self.settings.load_settings().personal_key?;
        match self.session.read_personal_sheet() {
            PersonalSheet::Unknown => Some(kept),
            current => (current == Some(kept.sheet).into()).then_some(kept),
        }
    }

    /// Wraps the key again if there is another sheet, also one that was
    /// confirmed on another device of this person. Does nothing while the
    /// private area is locked. If it fails, the next time tries again.
    pub fn refresh(&self) {
        let _saving = self.session.wait_for_saving();
        if !self.session.is_private_area_open() {
            return;
        }
        let household = self.session.read_syncable_household();
        let Some(area) = household.and_then(OpenHousehold::into_private_area) else {
            return;
        };
        let sheet = HouseholdDocumentMapper::read_personal_sheet(&area.document);
        self.session.note_personal_sheet(sheet.into());
        let wanted = sheet.map(|sheet| (sheet, area.key.area_id, area.key.version));
        let kept = self.settings.load_settings().personal_key.map(|kept| {
            let key = kept.wrapped_key;
            (kept.sheet, key.area_id, key.version)
        });
        if wanted == kept {
            return;
        }
        let personal_key = sheet.and_then(|sheet| wrap(&area.key, sheet));
        let saved = self
            .settings
            .change_settings(|settings| settings.personal_key = personal_key);
        if let Err(error) = saved {
            tracing::warn!("the private area is not backed up yet: {error}");
        }
    }
}

fn wrap(key: &AreaKey, sheet: LogSheet) -> Option<SealedPersonalKey> {
    KeyWrapper::wrap_for_recovery_sheet(key, &sheet)
        .map(|wrapped_key| SealedPersonalKey { sheet, wrapped_key })
}

#[cfg(test)]
mod tests {
    use automerge::{ROOT, transaction::Transactable};
    use mentalibra_core::area_merge::AreaMerge;
    use mentalibra_store::{
        household_file_provider::HouseholdFileProvider, secret_provider::SecretProvider,
    };

    use super::*;
    use crate::{
        backup_interactors::test_data::BackedUpDevice, recovery_code_factory::RecoveryCodeFactory,
        setup_interactors::test_data::PIN,
    };

    fn settings(app: &BackedUpDevice) -> BackupSettingsStore {
        let files = HouseholdFileProvider::new(app.device.folder.path());
        BackupSettingsStore::new(files, app.device.keystore.clone())
    }

    /// Another device of this person changes the private area.
    fn receive(app: &BackedUpDevice, sheet: &LogSheet) {
        let mut area = app
            .session
            .read_open_household()
            .into_private_area()
            .unwrap();
        area.document = HouseholdDocumentMapper::write_personal_sheet(area.document, sheet);
        app.session.change_open_area(area.key.area_id, |open| {
            AreaMerge::run(open, area.document).unwrap().document
        });
    }

    fn draw_sheet() -> LogSheet {
        let digits = SecretProvider::draw_recovery_digits();
        KeyWrapper::create_sheet(&RecoveryCodeFactory::create(&digits))
    }

    #[test]
    fn a_sheet_from_another_device_counts_once_the_area_is_open() {
        let app = BackedUpDevice::new();
        app.replace_personal_sheet();
        let settings = settings(&app);
        let key = PersonalBackupKey::new(app.session.clone(), settings.clone());
        let kept = || settings.load_settings().personal_key;
        let first = kept();
        assert!(first.is_some());
        key.refresh();
        assert_eq!(kept(), first, "the same sheet");
        key.forget().unwrap();
        assert_eq!(kept(), None);
        key.refresh();
        let first = kept();
        assert!(first.is_some());

        let sheet = draw_sheet();
        receive(&app, &sheet);
        let mut private = app.device.private_interactors(&app.session);
        private.lock_private_area();
        key.refresh();
        assert_eq!(kept(), first, "still locked");
        private.open_private_area(PIN).unwrap();
        receive(&app, &sheet);
        key.refresh();
        assert_eq!(kept().unwrap().sheet, sheet);
    }

    /// The app locks itself right after another sheet was saved.
    #[test]
    fn the_key_for_a_former_sheet_is_not_used() {
        let app = BackedUpDevice::new();
        app.replace_personal_sheet();
        let key = PersonalBackupKey::new(app.session.clone(), settings(&app));
        let with_sheet = |household: OpenHousehold| {
            let mut area = household.into_private_area().unwrap();
            area.document =
                HouseholdDocumentMapper::write_personal_sheet(area.document, &draw_sheet());
            area
        };
        let changes = app.area_changes();
        for commit_first in [false, true] {
            assert!(key.read().is_some());
            if commit_first {
                let area = with_sheet(app.session.read_open_household());
                changes.commit(area).unwrap();
            } else {
                let is_saved = changes.save_and_commit(|household| Some(with_sheet(household)));
                assert!(is_saved.unwrap());
            }
            assert_eq!(key.read(), None);
            let mut private = app.device.private_interactors(&app.session);
            private.lock_private_area();
            key.refresh();
            assert_eq!(key.read(), None, "still for the former sheet");
            private.open_private_area(PIN).unwrap();
            key.refresh();
        }
    }

    /// Another device of this person wrote something else in its place.
    #[test]
    fn without_a_readable_sheet_the_key_is_not_used() {
        let app = BackedUpDevice::new();
        app.replace_personal_sheet();
        let key = PersonalBackupKey::new(app.session.clone(), settings(&app));
        assert!(key.read().is_some());
        let is_saved = app.area_changes().save_and_commit(|household| {
            let mut area = household.into_private_area()?;
            let document = &mut area.document.document;
            document.put(ROOT, "personal_sheet", 1).unwrap();
            Some(area)
        });
        assert!(is_saved.unwrap());
        assert_eq!(key.read(), None);
    }

    /// Every device of the household writes there.
    #[test]
    fn a_sheet_named_in_the_family_area_changes_nothing() {
        let app = BackedUpDevice::new();
        app.replace_personal_sheet();
        let key = PersonalBackupKey::new(app.session.clone(), settings(&app));
        let kept = key.read();
        let is_saved = app.area_changes().save_and_commit(|household| {
            let mut area = household.into_family_area();
            area.document =
                HouseholdDocumentMapper::write_personal_sheet(area.document, &draw_sheet());
            Some(area)
        });
        assert!(is_saved.unwrap());
        assert!(kept.is_some());
        assert_eq!(key.read(), kept);
    }

    #[test]
    fn without_a_usable_sheet_the_key_is_forgotten() {
        let app = BackedUpDevice::new();
        app.replace_personal_sheet();
        let mut sheet = draw_sheet();
        sheet.sealing_public_key = [0; 32];
        receive(&app, &sheet);
        app.page.refresh_personal_key();
        assert_eq!(settings(&app).load_settings().personal_key, None);
    }

    #[test]
    fn nothing_is_kept_before_there_is_a_sheet() {
        let app = BackedUpDevice::new();
        app.page.refresh_personal_key();
        let key = PersonalBackupKey::new(app.session.clone(), settings(&app));
        key.forget().unwrap();
        assert!(!app.device.folder.path().join("backups").exists());
    }
}
