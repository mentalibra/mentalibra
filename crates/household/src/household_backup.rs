//! Backs up the household to the folder chosen on this device.

use std::sync::{Arc, Mutex, PoisonError};

use mentalibra_core::{
    area_fingerprint::AreaFingerprint, backup_status_entries::BackupStatusEntries,
    household::SheetId, local_time::LocalTime,
};
use mentalibra_store::{
    area_store::AreaStore,
    backup::{
        BackupFailure, BackupFolder, BackupProblem, BackupRecord, BackupSettings, WrittenFile,
    },
    backup_codec::BackupCodec,
    backup_envelope::{BackupEnvelope, SealProblem},
    backup_settings_store::BackupSettingsStore,
    secret_provider::SecretProvider,
};

use crate::{
    area_changes::AreaChanges,
    backup_content_factory::BackupContentFactory,
    backup_files::BackupFiles,
    backup_folder_provider::BackupFolderProvider,
    backup_rules::{BackupRules, BackupTrigger},
    household_devices::HouseholdDevices,
    personal_backup_key::PersonalBackupKey,
    session::Session,
};

/// Makes the backups. Works while the app is locked, too.
#[derive(Debug, Clone)]
pub struct HouseholdBackup {
    session: Session,
    settings: BackupSettingsStore,
    personal_key: PersonalBackupKey,
    areas: AreaStore,
    area_changes: AreaChanges,
    folder_provider: Arc<dyn BackupFolderProvider>,
    running: Arc<Mutex<()>>,
}

/// What to remember of a backup.
#[derive(Debug)]
struct SavedBackup {
    record: BackupRecord,
    /// `None` if it has no private part.
    personal_sheet: Option<SheetId>,
    written_files: Vec<WrittenFile>,
}

impl HouseholdBackup {
    pub fn new(
        session: Session,
        settings: BackupSettingsStore,
        areas: AreaStore,
        area_changes: AreaChanges,
        folder_provider: Arc<dyn BackupFolderProvider>,
    ) -> Self {
        Self {
            personal_key: PersonalBackupKey::new(session.clone(), settings.clone()),
            areas,
            session,
            settings,
            area_changes,
            folder_provider,
            running: Arc::default(),
        }
    }

    /// Makes a backup if it is time for one, never two at once. Returns
    /// whether it did. A device that does not belong to the household any more
    /// makes none.
    pub fn run(
        &self,
        trigger: BackupTrigger,
        local_time: &LocalTime,
    ) -> Result<bool, BackupProblem> {
        let _running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        self.personal_key.refresh();
        let settings = self.settings.load_settings();
        let Some(folder) = &settings.folder else {
            return Ok(false);
        };
        // Before anything else: a newer sheet must not wait because of this
        // failure.
        let sheet_id = self.find_sheet_id();
        let saved = self.save(&settings, folder, trigger, local_time);
        match &saved {
            Ok(None) => return Ok(false),
            Ok(Some(saved)) => {
                self.remember(folder, |settings| {
                    settings.former_sheets = BackupRules::find_former_sheets(
                        settings,
                        saved.record.sheet_id,
                        local_time.now,
                    );
                    settings.last_backup = Some(saved.record.clone());
                    settings.last_personal_sheet = saved.personal_sheet;
                    // The new file is the last one in the list.
                    if saved.personal_sheet.is_some() {
                        let newest = saved.written_files.last();
                        settings.last_private_file = newest.map(|file| file.digest);
                    }
                    settings.last_failure = None;
                    settings.written_files.clone_from(&saved.written_files);
                });
                self.tell_the_others(local_time);
            }
            Err(problem) => self.remember(folder, |settings| {
                settings.last_failure = Some(BackupFailure {
                    problem: *problem,
                    failed_at: local_time.now,
                    sheet_id,
                });
            }),
        }
        saved.map(|_| true)
    }

    fn save(
        &self,
        settings: &BackupSettings,
        folder: &BackupFolder,
        trigger: BackupTrigger,
        local_time: &LocalTime,
    ) -> Result<Option<SavedBackup>, BackupProblem> {
        let now = local_time.now;
        // All from the same moment, or an entry on its way from one area to the
        // other could be missing in both. What takes long comes afterwards, so that
        // nobody waits for it.
        let saving = self.session.wait_for_saving();
        let Some(household) = self.session.read_syncable_household() else {
            return Ok(None);
        };
        let known = self.session.read_known_devices();
        let private_id = household.keyring.personal_key_wrapped.area_id;
        let private = self
            .personal_key
            .read()
            .and_then(|key| Some((key, self.areas.load_encrypted(private_id)?)));
        drop(saving);
        let own_id = household.keyring.device_id;
        let Some(own_device) = HouseholdDevices::find_active(&known.access, own_id) else {
            return Ok(None);
        };
        let family_id = household.keyring.family_key.area_id;
        let mut documents = household.documents.iter();
        let Some(family) = documents.find(|area| area.area_id == family_id) else {
            return Ok(None);
        };
        let anchor = known.log.household_anchor;
        let sheet = BackupRules::find_usable_sheet(&known.access, anchor, family)
            .ok_or(BackupProblem::NoSheet)?;
        let private = BackupRules::find_private_part(&household.keyring, private);
        let personal_sheet = private.as_ref().map(|(key, _)| key.sheet.sheet_id);
        let fingerprint = AreaFingerprint::calculate(family);
        let record = BackupRecord {
            saved_at: now,
            fingerprint: private.as_ref().map_or(fingerprint, |(_, file)| {
                AreaFingerprint::include_file(&fingerprint, &file.nonce)
            }),
            sheet_id: sheet.0.sheet_id,
        };
        let is_due = BackupRules::is_due(
            settings,
            &record.fingerprint,
            record.sheet_id,
            personal_sheet,
            trigger,
            now,
        );
        if !is_due {
            return Ok(None);
        }
        let backup_id = SecretProvider::draw_backup_id();
        let content = BackupContentFactory::create(
            household, &known, own_device, sheet, private, backup_id, now,
        );
        let sealed = BackupEnvelope::seal(&content).map_err(|problem| match problem {
            SealProblem::UnusableSheet => BackupProblem::NoSheet,
            SealProblem::WouldNotOpen => BackupProblem::WouldNotOpen,
        })?;
        let bytes = BackupCodec::encode(&sealed).map_err(|_| BackupProblem::TooLarge)?;
        let former_sheets = BackupRules::find_former_sheets(settings, record.sheet_id, now);
        let written_files = BackupFiles::save(
            &*self.folder_provider,
            folder,
            settings,
            record.sheet_id,
            &former_sheets,
            &bytes,
            local_time,
        )?;
        Ok(Some(SavedBackup {
            record,
            personal_sheet,
            written_files,
        }))
    }

    fn find_sheet_id(&self) -> Option<SheetId> {
        let sheet = self.session.read_known_devices().access.valid_sheet;
        sheet.map(|valid| valid.sheet.sheet_id)
    }

    /// Nothing if another folder was chosen meanwhile: it is still empty.
    fn remember(&self, folder: &BackupFolder, change: impl FnOnce(&mut BackupSettings)) {
        let saved = self.settings.change_settings(|settings| {
            if settings.folder.as_ref() == Some(folder) {
                change(settings);
            }
        });
        if let Err(error) = saved {
            tracing::warn!("could not remember the backup: {error}");
        }
    }

    fn tell_the_others(&self, local_time: &LocalTime) {
        let told = self.area_changes.save_and_commit(|household| {
            let device_id = household.keyring.device_id;
            let mut area = household.into_family_area();
            area.document = BackupStatusEntries::note(area.document, device_id, local_time.today);
            Some(area)
        });
        if let Err(error) = told {
            tracing::warn!("could not tell of the backup: {error}");
        }
    }
}
