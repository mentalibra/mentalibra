//! What the backup page can do.

use std::{
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use mentalibra_core::{
    backup_status_entries::BackupStatusEntries, household::TestLine,
    household_document_mapper::HouseholdDocumentMapper, local_time::LocalTime,
};
use mentalibra_store::{
    area_store::AreaStore, backup::BackupProblem, backup_settings_store::BackupSettingsStore,
    household_file_provider::HouseholdFileProvider, key_wrapper::KeyWrapper,
    keystore_provider::KeystoreProvider, save_error::SaveError, secret_provider::SecretProvider,
};
use serde::Serialize;

use crate::{
    area_changes::AreaChanges,
    backup_folder_provider::{BackupFolderProvider, FolderPicker},
    backup_rules::{BackupRules, BackupTrigger},
    clock_provider::ClockProvider,
    dialog::{BackupStatus, RecoverySheet},
    household_backup::HouseholdBackup,
    household_devices::HouseholdDevices,
    pending_sheet::{Mismatch, PendingSheet},
    personal_backup_key::PersonalBackupKey,
    recovery_code_factory::RecoveryCodeFactory,
    recovery_code_rules::{RecoveryCodeRules, Typo},
    session::{OpenHousehold, Session},
    sheet_layout::SheetLayout,
    sync_notices::SyncNotices,
    sync_queue::SyncQueue,
};

/// What became of choosing a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum ChooseFolderOutcome {
    Chosen(BackupStatus),
    Cancelled,
    /// The folder counts, but the first backup failed.
    Failed(BackupProblem),
}

/// What became of asking for a backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum BackUpOutcome {
    Saved(BackupStatus),
    Failed(BackupProblem),
}

/// What became of drawing a personal sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum CreatePersonalSheetOutcome {
    Drawn(RecoverySheet),
    PrivateAreaLocked,
}

/// What became of confirming a personal sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum VerifyPersonalSheetOutcome {
    Verified(BackupStatus),
    /// This line was not copied correctly.
    Typo(u8),
    /// The line belongs to another sheet.
    Mismatch,
    /// The sheet can still be confirmed once the area is open again.
    PrivateAreaLocked,
}

/// The interactions of the backup page, and the backups in the background.
#[derive(Debug)]
pub struct BackupInteractors {
    session: Session,
    settings: BackupSettingsStore,
    folder_picker: Arc<dyn FolderPicker>,
    household_backup: HouseholdBackup,
    area_changes: AreaChanges,
    personal_key: PersonalBackupKey,
    pending_personal_sheet: Mutex<PendingSheet>,
}

impl BackupInteractors {
    /// Works on the household in `folder` that `session` holds.
    pub fn new(
        folder: &Path,
        keystore: KeystoreProvider,
        session: Session,
        sync_queue: SyncQueue,
        notices: SyncNotices,
        folder_picker: Arc<dyn FolderPicker>,
        folder_provider: Arc<dyn BackupFolderProvider>,
    ) -> Self {
        let files = HouseholdFileProvider::new(folder);
        let settings = BackupSettingsStore::new(files.clone(), keystore);
        let areas = AreaStore::new(files);
        let area_changes = AreaChanges::new(session.clone(), areas.clone(), sync_queue, notices);
        Self {
            household_backup: HouseholdBackup::new(
                session.clone(),
                settings.clone(),
                areas,
                area_changes.clone(),
                folder_provider,
            ),
            area_changes,
            personal_key: PersonalBackupKey::new(session.clone(), settings.clone()),
            pending_personal_sheet: Mutex::default(),
            session,
            settings,
            folder_picker,
        }
    }

    /// # Panics
    /// If the household is locked.
    pub fn show_backup_status(&self) -> BackupStatus {
        self.find_status(&ClockProvider::read_local_time())
    }

    /// Waits until the dialog of the system is closed, and makes the first
    /// backup right away.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn choose_backup_folder(&self) -> Result<ChooseFolderOutcome, SaveError> {
        let Some(folder) = self.folder_picker.pick_folder() else {
            return Ok(ChooseFolderOutcome::Cancelled);
        };
        self.settings.change_settings(|settings| {
            if settings.folder.as_ref() != Some(&folder) {
                settings.last_backup = None;
            }
            settings.last_failure = None;
            settings.folder = Some(folder);
        })?;
        Ok(match self.back_up_now() {
            BackUpOutcome::Saved(status) => ChooseFolderOutcome::Chosen(status),
            BackUpOutcome::Failed(problem) => ChooseFolderOutcome::Failed(problem),
        })
    }

    /// # Panics
    /// If the household is locked.
    pub fn back_up_now(&self) -> BackUpOutcome {
        let local_time = ClockProvider::read_local_time();
        match self
            .household_backup
            .run(BackupTrigger::Requested, &local_time)
        {
            Ok(true) => BackUpOutcome::Saved(self.find_status(&local_time)),
            // No folder was chosen yet.
            Ok(false) => BackUpOutcome::Failed(BackupProblem::FolderGone),
            Err(problem) => BackUpOutcome::Failed(problem),
        }
    }

    /// After every sync and every hour, also while the app is locked.
    pub fn back_up_if_due(&self) {
        let local_time = ClockProvider::read_local_time();
        let trigger = BackupTrigger::Scheduled;
        if let Err(problem) = self.household_backup.run(trigger, &local_time) {
            tracing::warn!("no backup: {problem:?}");
        }
    }

    /// "Today" says nothing about backups for a week.
    pub fn dismiss_backup_notice(&self) -> Result<(), SaveError> {
        let now = ClockProvider::read_clock();
        self.settings
            .change_settings(|settings| settings.notice_dismissed_at = Some(now))?;
        Ok(())
    }

    /// Draws a sheet that opens only the private area of this person. Saves
    /// nothing: the sheet counts once a line of it was typed.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn create_personal_sheet(&self) -> CreatePersonalSheetOutcome {
        if !self.session.is_private_area_open() {
            return CreatePersonalSheetOutcome::PrivateAreaLocked;
        }
        let code = RecoveryCodeFactory::create(&SecretProvider::draw_recovery_digits());
        let sheet = KeyWrapper::create_sheet(&code);
        self.pending_personal_sheet()
            .hold_pending_sheet(code.clone(), sheet);
        let open = self.session.read_open_household();
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        let access = self.session.read_known_devices().access;
        let own = HouseholdDevices::find_active(&access, open.keyring.device_id);
        let mut members = household.members.iter();
        let person =
            members.find(|member| own.is_some_and(|own| own.member_id == member.member_id));
        let person_name = person.map_or("", |member| &member.name);
        let now = ClockProvider::read_clock();
        let sheet = SheetLayout::compose_personal(&household, person_name, &code, &sheet, now);
        CreatePersonalSheetOutcome::Drawn(sheet)
    }

    /// The private area is backed up from now on if the line was copied from
    /// the new sheet. The other devices of this person follow as soon as it is
    /// open there.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn verify_personal_sheet(
        &self,
        line: &TestLine,
    ) -> Result<VerifyPersonalSheetOutcome, SaveError> {
        let line = match RecoveryCodeRules::check_line(line) {
            Ok(line) => line,
            Err(Typo { line_number }) => return Ok(VerifyPersonalSheetOutcome::Typo(line_number)),
        };
        let mut pending = self.pending_personal_sheet();
        let sheet = match pending.compare_with_pending_sheet(&line) {
            Ok(sheet) => sheet,
            Err(Mismatch) => return Ok(VerifyPersonalSheetOutcome::Mismatch),
        };
        let mut kept_key = Ok(());
        // Nothing can wrap the key for the former sheet in between, as that
        // waits for saving, too.
        let write = |household: OpenHousehold| {
            let mut area = household.into_private_area()?;
            kept_key = self.personal_key.forget();
            kept_key.as_ref().ok()?;
            area.document = HouseholdDocumentMapper::write_personal_sheet(area.document, &sheet);
            Some(area)
        };
        // Whoever hears that it failed throws the sheet away.
        let saved = self.area_changes.save_new(write, |area| {
            HouseholdDocumentMapper::has_personal_sheet(area, &sheet)
        });
        self.personal_key.refresh();
        kept_key?;
        if !saved? {
            return Ok(VerifyPersonalSheetOutcome::PrivateAreaLocked);
        }
        pending.discard_pending_sheet();
        Ok(VerifyPersonalSheetOutcome::Verified(
            self.show_backup_status(),
        ))
    }

    /// Whenever the private area was opened: another device of this person may
    /// have replaced the personal sheet. Does nothing if it is still locked.
    pub fn refresh_personal_key(&self) {
        self.personal_key.refresh();
    }

    fn pending_personal_sheet(&self) -> MutexGuard<'_, PendingSheet> {
        let pending = self.pending_personal_sheet.lock();
        pending.unwrap_or_else(PoisonError::into_inner)
    }

    fn find_status(&self, local_time: &LocalTime) -> BackupStatus {
        let known = self.session.read_known_devices();
        let open = self.session.read_open_household();
        let own_id = open.keyring.device_id;
        let family = open.into_family_area().document;
        let anchor = known.log.household_anchor;
        let sheet = BackupRules::find_usable_sheet(&known.access, anchor, &family);
        BackupRules::find_status(
            &self.settings.load_settings(),
            &known.access,
            own_id,
            sheet.is_some(),
            &BackupStatusEntries::list(&family),
            local_time,
        )
    }
}

#[cfg(test)]
pub(crate) mod test_data {
    use std::{fs, path::PathBuf, sync::Mutex};

    use mentalibra_core::household::{CodeLine, TestLine};
    use mentalibra_store::backup::BackupFolder;
    use mentalibra_sync::rendezvous_provider::RendezvousProvider;
    use tempfile::{TempDir, tempdir};

    use super::*;
    use crate::{
        backup_folder_provider::{DiskFolderProvider, test_data::backup_folder},
        pending_join_approval::PendingJoinApproval,
        recovery_interactors::{RecoveryInteractors, VerifyOutcome},
        setup_interactors::test_data::{PIN, TestDevice, draft, unheard_queue},
    };

    /// Whoever sits in front of the device chooses this next.
    #[derive(Debug, Default)]
    pub struct TestPicker(Mutex<Option<BackupFolder>>);

    impl FolderPicker for TestPicker {
        fn pick_folder(&self) -> Option<BackupFolder> {
            self.0.lock().unwrap().take()
        }
    }

    /// A device with a household and a folder for its backups.
    pub struct BackedUpDevice {
        pub device: TestDevice,
        pub session: Session,
        pub place: TempDir,
        pub picker: Arc<TestPicker>,
        pub page: BackupInteractors,
    }

    impl BackedUpDevice {
        /// Without a sheet and without a chosen folder.
        pub fn new() -> Self {
            let device = TestDevice::new();
            let session = Session::default();
            let mut app = device.launch_app(&session);
            app.create_household(&draft(), PIN).unwrap();
            let picker = Arc::new(TestPicker::default());
            Self {
                page: backup_interactors(&device, &session, picker.clone()),
                place: tempdir().unwrap(),
                device,
                session,
                picker,
            }
        }

        /// Closes the app and starts it again without the PIN.
        pub fn restart(&mut self) {
            self.session = Session::default();
            self.device.launch_app(&self.session).start();
            self.page = backup_interactors(&self.device, &self.session, self.picker.clone());
        }

        pub fn choose_folder(&self) -> ChooseFolderOutcome {
            self.choose(self.place.path())
        }

        pub fn choose(&self, path: &Path) -> ChooseFolderOutcome {
            *self.picker.0.lock().unwrap() = Some(backup_folder(path));
            self.page.choose_backup_folder().unwrap()
        }

        /// The lines of a new sheet that counts from now on.
        pub fn replace_sheet(&self) -> Vec<String> {
            let mut recovery = RecoveryInteractors::new(
                self.device.folder.path(),
                self.device.keystore.clone(),
                self.session.clone(),
                unheard_queue(),
                SyncNotices::default(),
                RendezvousProvider::new(),
                PendingJoinApproval::default(),
                Arc::new(|_| {}),
            );
            let sheet = recovery.create_recovery_sheet();
            let CodeLine {
                line_number,
                digits,
            } = sheet.lines[0].clone();
            let line = TestLine {
                line_number,
                digits,
            };
            let outcome = recovery.verify_test_line(&line).unwrap();
            assert_eq!(outcome, VerifyOutcome::Verified);
            sheet.lines.into_iter().map(|line| line.digits).collect()
        }

        /// The lines of a new personal sheet that counts from now on.
        pub fn replace_personal_sheet(&self) -> Vec<String> {
            let drawn = self.page.create_personal_sheet();
            let CreatePersonalSheetOutcome::Drawn(sheet) = drawn else {
                panic!("{drawn:?}");
            };
            let line = &sheet.lines[3];
            let line = TestLine {
                line_number: line.line_number,
                digits: line.digits.clone(),
            };
            let outcome = self.page.verify_personal_sheet(&line).unwrap();
            assert!(matches!(outcome, VerifyPersonalSheetOutcome::Verified(_)));
            sheet.lines.into_iter().map(|line| line.digits).collect()
        }

        pub fn area_changes(&self) -> AreaChanges {
            AreaChanges::new(
                self.session.clone(),
                AreaStore::new(HouseholdFileProvider::new(self.device.folder.path())),
                unheard_queue(),
                SyncNotices::default(),
            )
        }

        /// Two backups of the same second would have the same name.
        pub fn make_files_older(&self) {
            for (number, file) in self.files().iter().enumerate() {
                let name = file.file_name().unwrap().to_str().unwrap();
                let name = format!("{}-2020-01-01-00000{number}.mentalibra", &name[..19]);
                fs::rename(file, self.place.path().join(name)).unwrap();
            }
        }

        /// The next backup is due at once.
        pub fn forget_last_backup(&self) {
            self.page
                .settings
                .change_settings(|settings| settings.last_backup = None)
                .unwrap();
        }

        /// The files in the folder, oldest first.
        pub fn files(&self) -> Vec<PathBuf> {
            let entries = fs::read_dir(self.place.path()).unwrap();
            let mut files: Vec<_> = entries.map(|entry| entry.unwrap().path()).collect();
            files.sort();
            files
        }

        /// The newest backup.
        pub fn read_backup(&self) -> Vec<u8> {
            fs::read(self.files().pop().unwrap()).unwrap()
        }
    }

    fn backup_interactors(
        device: &TestDevice,
        session: &Session,
        picker: Arc<TestPicker>,
    ) -> BackupInteractors {
        BackupInteractors::new(
            device.folder.path(),
            device.keystore.clone(),
            session.clone(),
            unheard_queue(),
            SyncNotices::default(),
            picker,
            Arc::new(DiskFolderProvider),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, fs};

    use mentalibra_core::{
        device_log::{LogSheet, Ownership},
        household::Member,
        household_document_mapper::HouseholdDocumentMapper,
        log_identifiers::LogIdentifiers,
    };

    use mentalibra_store::backup_codec::BackupCodec;
    use sha2::{Digest, Sha256};

    use super::{test_data::*, *};
    use crate::{
        backup_folder_provider::{DiskFolderProvider, test_data::backup_folder},
        setup_interactors::test_data::PIN,
    };

    /// Changes the household and makes the last backup look a day old.
    fn after_a_day(app: &BackedUpDevice, name: &str) {
        app.make_files_older();
        let mut area = app.session.read_open_household().into_family_area();
        let household =
            HouseholdDocumentMapper::read_household(std::slice::from_ref(&area.document));
        let member = Member {
            name: name.into(),
            ..household.members[0].clone()
        };
        area.document = HouseholdDocumentMapper::write_member(area.document, &member);
        app.area_changes().commit(area).unwrap();
        app.page
            .settings
            .change_settings(|settings| {
                if let Some(last) = &mut settings.last_backup {
                    last.saved_at.unix_millis -= 24 * 60 * 60 * 1000;
                }
            })
            .unwrap();
    }

    #[test]
    fn the_first_backup_follows_the_choice_of_the_folder() {
        let app = BackedUpDevice::new();
        app.replace_sheet();
        let before = app.page.show_backup_status();
        assert_eq!((before.folder_name, before.last_saved_at), (None, None));
        assert!(before.has_usable_sheet);
        assert_eq!(
            app.page.choose_backup_folder().unwrap(),
            ChooseFolderOutcome::Cancelled
        );
        assert_eq!(
            app.page.back_up_now(),
            BackUpOutcome::Failed(BackupProblem::FolderGone)
        );
        let ChooseFolderOutcome::Chosen(status) = app.choose_folder() else {
            panic!("no backup");
        };
        assert_eq!(status.folder_name.as_deref(), Some("Backups"));
        assert!(status.last_saved_at.is_some());
        assert_eq!(status.problem, None);
        assert_eq!(app.files().len(), 1);
        let family = app.session.read_open_household().into_family_area();
        let entries = BackupStatusEntries::list(&family.document);
        assert_eq!(entries.len(), 1, "the others hear of it");
    }

    #[test]
    fn without_a_sheet_there_is_no_backup() {
        let app = BackedUpDevice::new();
        let problem = BackupProblem::NoSheet;
        assert_eq!(app.choose_folder(), ChooseFolderOutcome::Failed(problem));
        assert!(app.files().is_empty());
        let status = app.page.show_backup_status();
        assert_eq!(status.problem, Some(problem));
        assert_eq!(status.folder_name.as_deref(), Some("Backups"));
        assert!(!status.has_usable_sheet);

        app.replace_sheet();
        let BackUpOutcome::Saved(status) = app.page.back_up_now() else {
            panic!("no backup");
        };
        assert_eq!(status.problem, None);
    }

    #[test]
    fn changes_are_backed_up_while_the_app_is_locked() {
        let mut app = BackedUpDevice::new();
        app.replace_sheet();
        app.page.back_up_if_due();
        assert!(app.files().is_empty(), "no folder yet");
        app.choose_folder();
        app.page.back_up_if_due();
        assert_eq!(app.files().len(), 1, "nothing new");
        after_a_day(&app, "Kim");
        app.restart();
        app.page.back_up_if_due();
        assert_eq!(app.files().len(), 2);
        app.page.back_up_if_due();
        assert_eq!(app.files().len(), 2);
    }

    #[test]
    fn a_new_sheet_is_a_reason_for_a_backup() {
        let app = BackedUpDevice::new();
        app.replace_sheet();
        app.choose_folder();
        app.make_files_older();
        app.replace_sheet();
        app.page.back_up_if_due();
        assert_eq!(app.files().len(), 2);

        let folder = backup_folder(app.place.path());
        let written = app.page.settings.load_settings().written_files;
        let files = DiskFolderProvider
            .list_files(&folder, "", &written)
            .unwrap();
        let sheets: BTreeSet<_> = files
            .iter()
            .map(|file| file.written.unwrap().sheet_id)
            .collect();
        assert_eq!(sheets.len(), 2, "every file tells its sheet");
    }

    /// One byte differs, the length is the same.
    #[test]
    fn a_damaged_file_takes_no_place_and_is_left_alone() {
        let app = BackedUpDevice::new();
        app.replace_sheet();
        app.choose_folder();
        app.make_files_older();
        let damaged = app.files().pop().unwrap();
        let mut bytes = fs::read(&damaged).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        fs::write(&damaged, &bytes).unwrap();
        for _ in 0..5 {
            assert!(matches!(app.page.back_up_now(), BackUpOutcome::Saved(_)));
            app.make_files_older();
        }
        let files = app.files();
        assert_eq!(files.len(), 4, "the last three and the damaged one");
        assert_eq!(fs::read(&files[0]).unwrap(), bytes);
        let written = app.page.settings.load_settings().written_files;
        assert_eq!(written.len(), 4, "without the deleted ones");
    }

    #[test]
    fn a_missing_folder_is_shown_and_keeps_the_last_backup_in_mind() {
        let app = BackedUpDevice::new();
        app.replace_sheet();
        app.choose_folder();
        let saved_at = app.page.show_backup_status().last_saved_at;
        let elsewhere = app.place.path().with_added_extension("elsewhere");
        after_a_day(&app, "Kim");
        fs::rename(app.place.path(), &elsewhere).unwrap();
        app.page.back_up_if_due();
        let status = app.page.show_backup_status();
        assert_eq!(status.problem, Some(BackupProblem::FolderGone));
        assert!(status.last_saved_at < saved_at);
        assert!(status.last_saved_at.is_some());
        fs::rename(&elsewhere, app.place.path()).unwrap();
        app.page.back_up_if_due();
        assert_eq!(app.files().len(), 1, "it waits after a failure");
        app.replace_sheet();
        app.page.back_up_if_due();
        assert_eq!(app.files().len(), 2, "but not with a new sheet");
    }

    #[test]
    fn another_folder_has_no_backup_yet() {
        let app = BackedUpDevice::new();
        app.replace_sheet();
        app.choose_folder();
        let failed = ChooseFolderOutcome::Failed(BackupProblem::FolderGone);
        let elsewhere = app.place.path().with_added_extension("elsewhere");
        fs::rename(app.place.path(), &elsewhere).unwrap();
        assert_eq!(app.choose_folder(), failed);
        let status = app.page.show_backup_status();
        assert!(status.last_saved_at.is_some(), "the same folder as before");
        fs::rename(&elsewhere, app.place.path()).unwrap();

        assert_eq!(app.choose(&elsewhere), failed);
        assert_eq!(app.page.show_backup_status().last_saved_at, None);
    }

    #[test]
    fn a_removed_device_makes_no_backups() {
        let app = BackedUpDevice::new();
        app.replace_sheet();
        app.choose_folder();
        let tablet = app.device.add_device(&app.session, Ownership::NewPerson);
        let own_id = app.session.read_locked_keyring().device_id;
        // The tablet removes this device.
        let log = app.session.read_known_devices().log;
        let log = crate::setup_interactors::test_data::remove_from_log(&log, &tablet, &[own_id]);
        let entries = log.entries.into_values().map(|entry| entry.signed);
        app.device
            .log_changes(&app.session)
            .receive(entries.collect())
            .unwrap();
        after_a_day(&app, "Kim");
        app.page.back_up_if_due();
        assert_eq!(app.files().len(), 1);
        assert_ne!(
            own_id,
            LogIdentifiers::device_id(&tablet.public_keys().endpoint)
        );
    }

    #[test]
    fn a_dismissed_notice_stays_away() {
        let app = BackedUpDevice::new();
        let now = ClockProvider::read_clock();
        app.page.dismiss_backup_notice().unwrap();
        let settings = app.page.settings.load_settings();
        assert!(settings.notice_dismissed_at >= Some(now));
    }

    fn draw(app: &BackedUpDevice) -> RecoverySheet {
        match app.page.create_personal_sheet() {
            CreatePersonalSheetOutcome::Drawn(sheet) => sheet,
            locked => panic!("{locked:?}"),
        }
    }

    fn line(sheet: &RecoverySheet) -> TestLine {
        let line = sheet.lines[1].clone();
        TestLine {
            line_number: line.line_number,
            digits: line.digits,
        }
    }

    /// Whether the newest file has a private part.
    fn has_private_part(app: &BackedUpDevice) -> bool {
        let backup = BackupCodec::decode(&app.read_backup()).unwrap();
        backup.private.is_some()
    }

    #[test]
    fn a_personal_sheet_counts_once_a_line_was_typed() {
        let app = BackedUpDevice::new();
        app.replace_sheet();
        app.choose_folder();
        app.make_files_older();
        let earlier = draw(&app);
        let sheet = draw(&app);
        assert_eq!(sheet.person_name.as_deref(), Some("Alex"));
        assert_eq!(sheet.household_name, "Sample household");
        assert_ne!(sheet.lines, earlier.lines);
        let verify = |line| app.page.verify_personal_sheet(&line).unwrap();
        assert_eq!(verify(line(&earlier)), VerifyPersonalSheetOutcome::Mismatch);
        let mut typo = line(&sheet);
        typo.digits.pop();
        assert_eq!(verify(typo), VerifyPersonalSheetOutcome::Typo(2));
        assert_eq!(app.page.show_backup_status().personal_sheet_id, None);
        app.page.back_up_if_due();
        assert_eq!(app.files().len(), 1);

        let VerifyPersonalSheetOutcome::Verified(status) = verify(line(&sheet)) else {
            panic!("not verified");
        };
        assert_eq!(status.personal_sheet_id.as_ref(), Some(&sheet.sheet_id));
        assert!(!status.includes_private_area);
        assert_eq!(
            verify(line(&sheet)),
            VerifyPersonalSheetOutcome::Mismatch,
            "the code is forgotten"
        );
        app.page.back_up_if_due();
        assert!(has_private_part(&app));
        assert!(app.page.show_backup_status().includes_private_area);
        // The recovery sheet of the household stays the same.
        assert!(app.page.show_backup_status().has_usable_sheet);
    }

    #[test]
    fn the_last_file_with_a_private_part_is_remembered() {
        let app = BackedUpDevice::new();
        app.replace_sheet();
        app.replace_personal_sheet();
        app.choose_folder();
        let remembered = || app.page.settings.load_settings().last_private_file;
        let digest: [u8; 32] = Sha256::digest(app.read_backup()).into();
        assert_eq!(remembered(), Some(digest));
        app.page
            .settings
            .change_settings(|settings| settings.personal_key = None)
            .unwrap();
        app.device
            .private_interactors(&app.session)
            .lock_private_area();
        app.make_files_older();
        assert!(matches!(app.page.back_up_now(), BackUpOutcome::Saved(_)));
        assert!(!has_private_part(&app));
        assert_eq!(remembered(), Some(digest));
    }

    #[test]
    fn a_personal_sheet_needs_the_open_private_area() {
        let app = BackedUpDevice::new();
        let sheet = draw(&app);
        let mut private = app.device.private_interactors(&app.session);
        private.lock_private_area();
        let drawn = app.page.create_personal_sheet();
        assert_eq!(drawn, CreatePersonalSheetOutcome::PrivateAreaLocked);
        let verify = || app.page.verify_personal_sheet(&line(&sheet)).unwrap();
        assert_eq!(verify(), VerifyPersonalSheetOutcome::PrivateAreaLocked);
        private.open_private_area(PIN).unwrap();
        assert!(matches!(verify(), VerifyPersonalSheetOutcome::Verified(_)));
    }

    #[test]
    fn private_changes_are_backed_up_while_the_app_is_locked() {
        let mut app = BackedUpDevice::new();
        app.replace_sheet();
        app.replace_personal_sheet();
        app.choose_folder();
        assert!(has_private_part(&app));
        app.page.back_up_if_due();
        assert_eq!(app.files().len(), 1, "nothing new");
        after_a_day_in_private(&app);
        app.restart();
        app.page.back_up_if_due();
        assert_eq!(app.files().len(), 2);
        assert!(has_private_part(&app));
        app.page.back_up_if_due();
        assert_eq!(app.files().len(), 2);
    }

    /// Changes only the private area.
    fn after_a_day_in_private(app: &BackedUpDevice) {
        app.make_files_older();
        let is_saved = app.area_changes().save_and_commit(|household| {
            let sheet = LogSheet {
                salt: [1; 32],
                ..HouseholdDocumentMapper::read_personal_sheet(
                    &app.session
                        .read_open_household()
                        .into_private_area()?
                        .document,
                )?
            };
            let mut area = household.into_private_area()?;
            area.document = HouseholdDocumentMapper::write_personal_sheet(area.document, &sheet);
            Some(area)
        });
        assert!(is_saved.unwrap());
        app.page
            .settings
            .change_settings(|settings| {
                let last = settings.last_backup.as_mut().unwrap();
                last.saved_at.unix_millis -= 24 * 60 * 60 * 1000;
            })
            .unwrap();
    }

    /// A key that would not open the file is worse than none.
    #[test]
    fn a_key_that_does_not_fit_leaves_only_the_family_part() {
        let mut app = BackedUpDevice::new();
        app.replace_sheet();
        app.replace_personal_sheet();
        app.choose_folder();
        app.make_files_older();
        app.page
            .settings
            .change_settings(|settings| {
                let key = settings.personal_key.as_mut().unwrap();
                key.wrapped_key.version += 1;
            })
            .unwrap();
        app.restart();
        app.device.launch_app(&app.session).unlock_app(PIN).unwrap();
        app.device
            .private_interactors(&app.session)
            .lock_private_area();
        assert!(matches!(app.page.back_up_now(), BackUpOutcome::Saved(_)));
        assert!(!has_private_part(&app));
        assert!(!app.page.show_backup_status().includes_private_area);
        app.make_files_older();
        app.device
            .private_interactors(&app.session)
            .open_private_area(PIN)
            .unwrap();
        app.page.refresh_personal_key();
        app.page.back_up_if_due();
        assert!(has_private_part(&app), "once the area was open");
    }

    #[test]
    fn a_failed_backup_keeps_what_the_last_one_had() {
        let app = BackedUpDevice::new();
        app.replace_sheet();
        app.replace_personal_sheet();
        app.choose_folder();
        let elsewhere = app.place.path().with_added_extension("elsewhere");
        fs::rename(app.place.path(), &elsewhere).unwrap();
        app.page.back_up_now();
        assert!(app.page.show_backup_status().includes_private_area);
        fs::rename(&elsewhere, app.place.path()).unwrap();
    }
}
