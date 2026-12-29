//! What the page can do that restores a household from a backup.

use std::path::Path;

use mentalibra_core::{household::MemberId, household_document_mapper::HouseholdDocumentMapper};
use mentalibra_store::{
    area_store::AreaStore,
    backup::{BackupFileProblem, OpenProblem},
    backup_codec::BackupCodec,
    backup_envelope::BackupEnvelope,
    device_log_store::DeviceLogStore,
    household_file_provider::HouseholdFileProvider,
    household_store::HouseholdStore,
    keyring_protector::KeyringProtector,
    keyring_store::KeyringStore,
    keystore_provider::KeystoreProvider,
    save_error::SaveError,
    secret_provider::SecretProvider,
};
use serde::Serialize;

use crate::{
    area_changes::AreaChanges,
    background_area::BackgroundArea,
    clock_provider::ClockProvider,
    dialog::{BackupPreview, HouseholdSummary, InputProblem, RestoreDraft},
    pending_backup::PendingBackup,
    private_recovery::PrivateRecovery,
    recovery_code_rules::RecoveryCodeRules,
    restored_household::RestoredHousehold,
    session::{OpenHousehold, Session},
    setup_rules::SetupRules,
    sync_notices::SyncNotices,
    sync_queue::SyncQueue,
};

/// What became of opening a backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum OpenBackupOutcome {
    Opened(BackupPreview),
    /// These lines were not copied correctly.
    Typos(Vec<u8>),
    /// The code is from another recovery sheet.
    OtherSheet,
    Unreadable(BackupFileProblem),
}

/// What became of opening the private part of a backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum OpenPrivatePartOutcome {
    Opened,
    /// These lines were not copied correctly.
    Typos(Vec<u8>),
    /// The code is from another sheet, for example the recovery sheet.
    OtherSheet,
    /// The private area in this backup belongs to somebody else.
    OtherPerson,
    Damaged,
    /// The app was closed meanwhile, or the backup has no private part.
    Outdated,
}

/// What became of restoring the household.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum RestoreHouseholdOutcome {
    Restored(HouseholdSummary),
    Invalid(Vec<InputProblem>),
    /// The app was closed meanwhile, or there is a household here already.
    Outdated,
}

/// What became of fetching the entries of the opened private part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum RecoverEntriesOutcome {
    /// So many were missing. None if they were all there already.
    Recovered(usize),
    /// The private area was closed meanwhile.
    Locked,
    /// Whoever saved the backup is somebody else today, or nobody told the
    /// household yet who they are.
    OtherPerson,
    /// The app was closed meanwhile, or no private part is open.
    Outdated,
}

/// Opens backups and restores the household from one, or only what somebody
/// lost.
#[derive(Debug)]
pub struct RestoreInteractors {
    households: HouseholdStore,
    background_area: BackgroundArea,
    session: Session,
    area_changes: AreaChanges,
    pending: PendingBackup,
}

impl RestoreInteractors {
    /// Restores to `folder` and opens the household in `session`.
    pub fn new(
        folder: &Path,
        keystore: KeystoreProvider,
        session: Session,
        sync_queue: SyncQueue,
        notices: SyncNotices,
    ) -> Self {
        let files = HouseholdFileProvider::new(folder);
        let protector = KeyringProtector::new(keystore);
        let areas = AreaStore::new(files.clone());
        let device_log = DeviceLogStore::new(files.clone(), protector.clone());
        let keyrings = KeyringStore::new(files, protector);
        Self {
            area_changes: AreaChanges::new(session.clone(), areas.clone(), sync_queue, notices),
            background_area: BackgroundArea::new(keyrings.clone(), areas.clone(), session.clone()),
            households: HouseholdStore::new(areas, device_log, keyrings),
            session,
            pending: PendingBackup::default(),
        }
    }

    /// Shows what is in the backup. Saves nothing, so it also serves to check
    /// a backup while all is well.
    pub fn open_backup(&mut self, bytes: &[u8], lines: &[String]) -> OpenBackupOutcome {
        self.pending.discard();
        let code = match RecoveryCodeRules::check_lines(lines) {
            Ok(code) => code,
            Err(typos) => return OpenBackupOutcome::Typos(typos),
        };
        let backup = match BackupCodec::decode(bytes) {
            Ok(backup) => backup,
            Err(problem) => return OpenBackupOutcome::Unreadable(problem),
        };
        match BackupEnvelope::open(&backup.family, &code) {
            Ok(family) => {
                let preview = BackupPreview::from((&family, backup.private.as_ref()));
                self.pending.hold_family_part(family, backup.private);
                OpenBackupOutcome::Opened(preview)
            }
            Err(OpenProblem::OtherSheet) => OpenBackupOutcome::OtherSheet,
            Err(OpenProblem::Damaged) => OpenBackupOutcome::Unreadable(BackupFileProblem::Damaged),
        }
    }

    /// Opens the private part of the opened backup with the personal sheet of
    /// the person who goes on. Without it, their private area starts empty.
    pub fn open_private_part(
        &mut self,
        former_member_id: &str,
        lines: &[String],
    ) -> OpenPrivatePartOutcome {
        let code = match RecoveryCodeRules::check_lines(lines) {
            Ok(code) => code,
            Err(typos) => return OpenPrivatePartOutcome::Typos(typos),
        };
        let family = self.pending.read();
        let Some((family, part)) = family.zip(self.pending.read_sealed_private_part()) else {
            return OpenPrivatePartOutcome::Outdated;
        };
        let private = match BackupEnvelope::open_private(part, &code, family) {
            Ok(private) => private,
            Err(OpenProblem::OtherSheet) => return OpenPrivatePartOutcome::OtherSheet,
            Err(OpenProblem::Damaged) => return OpenPrivatePartOutcome::Damaged,
        };
        // Everybody else would find a stranger's entries.
        if MemberId::parse(former_member_id) != Some(private.member_id) {
            return OpenPrivatePartOutcome::OtherPerson;
        }
        self.pending.hold_private_part(private);
        OpenPrivatePartOutcome::Opened
    }

    /// Forgets the opened backup, for whoever only checked it.
    pub fn close_backup(&mut self) {
        self.pending.discard();
    }

    /// Brings what is missing from the opened private part into the private area
    /// of whoever uses this device, if both are the same person.
    pub fn recover_private_entries(&mut self) -> Result<RecoverEntriesOutcome, SaveError> {
        let Some(part) = self.pending.read_private_part() else {
            return Ok(RecoverEntriesOutcome::Outdated);
        };
        let access = self.session.read_known_devices().access;
        let mut outcome = RecoverEntriesOutcome::Locked;
        self.area_changes.save_and_commit(|open| {
            let (recovered, private) = PrivateRecovery::run(open, &access, part);
            outcome = recovered;
            private
        })?;
        // Whoever only has to open the private area or to merge the persons
        // need not type both sheets again.
        if matches!(outcome, RecoverEntriesOutcome::Recovered(_)) {
            self.pending.discard();
        }
        Ok(outcome)
    }

    /// Founds a new household with the content of the opened backup and opens
    /// it. Slow on purpose, like every use of the PIN.
    pub fn restore_household(
        &mut self,
        draft: &RestoreDraft,
        pin: &str,
    ) -> Result<RestoreHouseholdOutcome, SaveError> {
        let device_name = draft.device_name.trim();
        let problems = SetupRules::check_restore_input(device_name, pin);
        if !problems.is_empty() {
            return Ok(RestoreHouseholdOutcome::Invalid(problems));
        }
        let founded = MemberId::parse(&draft.former_member_id)
            .zip(self.pending.read())
            .and_then(|(former, family)| {
                let keys = SecretProvider::draw_new_household_keys();
                let now = ClockProvider::read_clock();
                // Somebody else may go on after all.
                let private = self.pending.read_private_part();
                let private = private.filter(|private| private.member_id == former);
                RestoredHousehold::found(
                    &family.document,
                    private.map(|private| &private.document),
                    former,
                    device_name,
                    keys,
                    now,
                )
            });
        let Some(founded) = founded else {
            return Ok(RestoreHouseholdOutcome::Outdated);
        };
        let saved = self.households.persist_household(
            pin,
            &founded.keys,
            founded.documents.clone(),
            &founded.known_devices.log,
            &founded.known_devices.decisions,
        );
        let keyring = match saved {
            Ok(keyring) => keyring,
            Err(SaveError::HouseholdExists) => return Ok(RestoreHouseholdOutcome::Outdated),
            Err(error) => return Err(error),
        };
        self.pending.discard();
        let household = HouseholdDocumentMapper::read_household(&founded.documents);
        self.session.install_known_devices(founded.known_devices);
        let _saving = self.session.wait_for_saving();
        self.session.open_session(OpenHousehold {
            keyring,
            area_keys: vec![founded.keys.family_key, founded.keys.personal_key.clone()],
            documents: founded.documents,
        });
        self.background_area.prepare(&founded.keys.personal_key);
        Ok(RestoreHouseholdOutcome::Restored(HouseholdSummary::from(
            &household,
        )))
    }
}

/// The emergency: every device is gone, only the file and the sheet are left.
#[cfg(test)]
mod tests {
    use std::thread;

    use jiff::civil::date;
    use mentalibra_core::{
        device_log::Ownership,
        event::{BusyReason, EventTime},
        event_draft::EventVisibility,
        household::{Area, Member, MemberId},
        log_identifiers::LogIdentifiers,
        visibility::Visibility,
    };
    use mentalibra_sync::sync_peer_provider::test_data::loopback_peers;

    use super::*;
    use crate::{
        backup_interactors::test_data::BackedUpDevice,
        calendar_interactors::CalendarInteractors,
        dialog::{
            CalendarPeriod, CalendarRowSubject, CalendarView, EventInput, OccurrenceKey,
            TaskEditInput, TaskFilter, TaskInput,
        },
        household_interactors::{HouseholdInteractors, MergeMembersOutcome},
        household_invitation_rules::HouseholdInvitationPurpose,
        household_tasks::{EditTaskOutcome, HouseholdTasks},
        setup_interactors::{
            StartOutcome, UnlockOutcome,
            test_data::{PIN, TestDevice, unheard_queue},
        },
        sync_interactors::test_data::TestHome,
        task_interactors::TaskInteractors,
    };

    fn tasks(device: &TestDevice, session: &Session) -> TaskInteractors {
        let (queue, notices) = (unheard_queue(), SyncNotices::default());
        TaskInteractors::new(device.folder.path(), session.clone(), queue, notices)
    }

    fn calendar(device: &TestDevice, session: &Session) -> CalendarInteractors {
        let (queue, notices) = (unheard_queue(), SyncNotices::default());
        CalendarInteractors::new(device.folder.path(), session.clone(), queue, notices)
    }

    fn restore(device: &TestDevice, session: &Session) -> RestoreInteractors {
        RestoreInteractors::new(
            device.folder.path(),
            device.keystore.clone(),
            session.clone(),
            unheard_queue(),
            SyncNotices::default(),
        )
    }

    fn create_task(
        app: &BackedUpDevice,
        title: &str,
        assignee: Option<&str>,
        visibility: Visibility,
    ) {
        let task = TaskInput {
            question: None,
            next_steps: Vec::new(),
            notes: String::new(),
            title: title.into(),
            visibility,
            assignee: assignee.map(ToOwned::to_owned),
            responsibility_id: None,
            person_ids: Vec::new(),
            due: None,
        };
        tasks(&app.device, &app.session).create_task(task).unwrap();
    }

    /// Alex and Robin with something of each, backed up by the locked app of
    /// Alex. Returns the file, the lines of the recovery sheet and those of the
    /// personal sheet of Alex.
    fn lose_everything() -> (Vec<u8>, Vec<String>, Vec<String>) {
        let mut app = BackedUpDevice::new();
        let robin = app.device.add_device(&app.session, Ownership::NewPerson);
        let robin = Member {
            member_id: LogIdentifiers::member_id(&robin.public_keys().endpoint),
            name: "Robin".into(),
        };
        let mut area = app.session.read_open_household().into_family_area();
        area.document = HouseholdDocumentMapper::write_member(area.document, &robin);
        app.area_changes().commit(area).unwrap();
        let alex = app.session.read_known_devices().access.devices;
        let own_id = app.session.read_locked_keyring().device_id;
        let alex = alex.iter().find(|device| device.device_id == own_id);
        let alex = alex.unwrap().member_id.to_string();
        let robin = robin.member_id.to_string();
        let shared = Visibility::Shared;
        create_task(&app, "Water the plants", Some(&alex), shared);
        create_task(&app, "Fix the bicycle", None, shared);
        // Robin said yes.
        let saved = HouseholdTasks::new(app.session.clone(), app.area_changes());
        let mut entries = saved.list().into_iter();
        let mut entry = entries.find(|entry| entry.task.assignee.is_none()).unwrap();
        entry.task.assignee = MemberId::parse(&robin);
        saved.save(&entry).unwrap();
        let present = TaskInput {
            title: "Buy a present".into(),
            visibility: Visibility::Private,
            responsibility_id: None,
            assignee: None,
            notes: String::new(),
            person_ids: vec![robin.clone()],
            due: None,
            question: None,
            next_steps: Vec::new(),
        };
        tasks(&app.device, &app.session)
            .create_task(present)
            .unwrap();
        let event = EventInput {
            title: "Swimming".into(),
            place: None,
            time: EventTime::AllDay {
                first_day: date(2027, 3, 10),
                last_day: date(2027, 3, 10),
            },
            rhythm: None,
            person_ids: vec![alex, robin],
            visibility: EventVisibility::Shared,
            busy_reason: BusyReason::BusyOnly,
        };
        calendar(&app.device, &app.session)
            .create_event(event)
            .unwrap();
        // The family key changes with it.
        let lines = app.replace_sheet();
        let personal_lines = app.replace_personal_sheet();
        app.choose_folder();
        // A second one, made by the locked app.
        let file = app.files().pop().unwrap();
        std::fs::remove_file(file).unwrap();
        app.forget_last_backup();
        app.restart();
        app.page.back_up_if_due();
        (app.read_backup(), lines, personal_lines)
    }

    fn member_id(preview: &BackupPreview, name: &str) -> String {
        let mut members = preview.members.iter();
        let member = members.find(|member| member.name == name);
        member.unwrap().member_id.clone()
    }

    fn open(page: &mut RestoreInteractors, file: &[u8], lines: &[String]) -> BackupPreview {
        match page.open_backup(file, lines) {
            OpenBackupOutcome::Opened(preview) => preview,
            other => panic!("{other:?}"),
        }
    }

    fn draft(former_member_id: String) -> RestoreDraft {
        RestoreDraft {
            former_member_id,
            device_name: " New phone ".into(),
        }
    }

    /// Whose task it is on the page.
    fn assignees(device: &TestDevice, session: &Session) -> Vec<(String, Option<String>)> {
        let rows = tasks(device, session).show_tasks(TaskFilter::All).rows;
        let mut rows: Vec<_> = rows
            .into_iter()
            .map(|row| (row.title, row.assignee_name))
            .collect();
        rows.sort();
        rows
    }

    #[test]
    fn a_household_comes_back_from_file_and_sheet() {
        let (file, lines, _) = lose_everything();
        let (device, session) = (TestDevice::new(), Session::default());
        let mut page = restore(&device, &session);
        let preview = open(&mut page, &file, &lines);
        assert_eq!(preview.household_name, "Sample household");
        assert_eq!(preview.saved_by_device, "Test phone");
        assert_eq!(preview.saved_by_member, "Alex");
        assert!(!preview.is_disputed);
        assert!(preview.has_private_part);
        assert_eq!(preview.saved_by_member_id, member_id(&preview, "Alex"));
        assert_eq!(preview.members.len(), 2);
        let start = device.launch_app(&Session::default()).start();
        assert_eq!(start, StartOutcome::NoHousehold, "nothing is saved yet");

        let draft = draft(member_id(&preview, "Alex"));
        let restored = page.restore_household(&draft, PIN).unwrap();
        let RestoreHouseholdOutcome::Restored(summary) = restored else {
            panic!("{restored:?}");
        };
        assert_eq!(summary.household_name, "Sample household");
        assert_eq!(summary.member_names.len(), 2);

        // Everything is still there after a restart.
        let session = Session::default();
        let mut app = device.launch_app(&session);
        assert_eq!(app.start(), StartOutcome::Locked);
        let unlocked = app.unlock_app(PIN).unwrap();
        assert_eq!(unlocked, UnlockOutcome::SheetMissing(summary));
        let own = |title: &str, name: &str| (title.to_owned(), Some(name.to_owned()));
        assert_eq!(
            assignees(&device, &session),
            [
                own("Fix the bicycle", "Robin"),
                own("Water the plants", "Alex"),
            ]
        );
        let period = CalendarPeriod {
            view: CalendarView::Week,
            date: Some(date(2027, 3, 10)),
        };
        let shown = calendar(&device, &session).show_calendar(period);
        let mut rows = shown.days.iter().flat_map(|day| &day.rows);
        assert!(rows.any(|row| match &row.subject {
            CalendarRowSubject::Event(event) =>
                event.draft.title == "Swimming" && event.draft.person_ids.len() == 2,
            CalendarRowSubject::Busy { .. } => false,
        }));
        let access = session.read_known_devices().access;
        assert_eq!(access.devices.len(), 1, "every former device is out");
        assert_eq!(access.devices[0].name, "New phone");
        assert!(access.valid_sheet.is_none());
    }

    /// A lost phone comes back with everything it knew.
    #[test]
    fn a_device_of_the_former_household_changes_nothing() {
        let app = BackedUpDevice::new();
        let lines = app.replace_sheet();
        app.choose_folder();
        let (device, session) = (TestDevice::new(), Session::default());
        let mut page = restore(&device, &session);
        let preview = open(&mut page, &app.read_backup(), &lines);
        let draft = draft(member_id(&preview, "Alex"));
        page.restore_household(&draft, PIN).unwrap();
        let background = session.read_locked_keyring().background.unwrap();
        assert!(session.is_area_held(background.area_key.area_id));
        let known = session.read_known_devices();
        let former = app.session.read_known_devices().log;
        let entries = former.entries.into_values().map(|entry| entry.signed);
        let entries = entries.collect();
        device.log_changes(&session).receive(entries).unwrap();
        assert_eq!(session.read_known_devices(), known);
        let [new, old] = [&session, &app.session].map(Session::read_open_household);
        let secret = |open: &OpenHousehold| *open.keyring.family_key.secret.expose();
        assert_ne!(secret(&new), secret(&old), "the former key opens nothing");
    }

    #[test]
    fn somebody_else_can_go_on_from_the_same_file() {
        let (file, lines, _) = lose_everything();
        let (device, session) = (TestDevice::new(), Session::default());
        let mut page = restore(&device, &session);
        let preview = open(&mut page, &file, &lines);
        let draft = draft(member_id(&preview, "Robin"));
        page.restore_household(&draft, PIN).unwrap();
        let rows = tasks(&device, &session).show_tasks(TaskFilter::Mine).rows;
        let titles: Vec<_> = rows.iter().map(|row| row.title.as_str()).collect();
        assert_eq!(titles, ["Fix the bicycle"]);
        // The private area is new and can be used.
        assert!(session.is_private_area_open());
        let open = session.read_open_household();
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        let own = |area: &&mentalibra_core::household::Area| {
            area.member_id.to_string() != preview.members[0].member_id
                && area.member_id.to_string() != preview.members[1].member_id
        };
        assert_eq!(household.areas.iter().filter(own).count(), 1);
    }

    /// Restores as `name`, after Alex opened the private part.
    fn restore_with_private_part(name: &str) -> (TestDevice, Session) {
        let (file, lines, personal_lines) = lose_everything();
        let (device, session) = (TestDevice::new(), Session::default());
        let mut page = restore(&device, &session);
        let preview = open(&mut page, &file, &lines);
        let alex = member_id(&preview, "Alex");
        let opened = page.open_private_part(&alex, &personal_lines);
        assert_eq!(opened, OpenPrivatePartOutcome::Opened);
        let draft = draft(member_id(&preview, name));
        page.restore_household(&draft, PIN).unwrap();
        (device, session)
    }

    #[test]
    fn the_private_area_comes_back_with_the_personal_sheet() {
        let (device, _) = restore_with_private_part("Alex");
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.start();
        app.unlock_app(PIN).unwrap();
        let rows = tasks(&device, &session).show_tasks(TaskFilter::Mine).rows;
        let mut titles: Vec<_> = rows.iter().map(|row| row.title.as_str()).collect();
        titles.sort_unstable();
        assert_eq!(titles, ["Buy a present", "Water the plants"]);

        let household = session.read_open_household();
        let areas = HouseholdDocumentMapper::read_household(&household.documents).areas;
        let private = household.into_private_area().unwrap();
        let own = session.read_known_devices().access.devices[0].member_id;
        let area = Area {
            area_id: private.key.area_id,
            member_id: own,
        };
        assert_eq!(areas, [area], "and no other private area");
        let owner = HouseholdDocumentMapper::find_private_owner(&private.document);
        assert_eq!(owner, Some(own));
        // The paper still counts for the next backups.
        let sheet = HouseholdDocumentMapper::read_personal_sheet(&private.document);
        assert!(sheet.is_some());
    }

    #[test]
    fn nobody_else_gets_the_private_area() {
        let (device, session) = restore_with_private_part("Robin");
        let rows = tasks(&device, &session).show_tasks(TaskFilter::All).rows;
        assert!(rows.iter().all(|row| row.title != "Buy a present"));
        let private = session.read_open_household().into_private_area().unwrap();
        let sheet = HouseholdDocumentMapper::read_personal_sheet(&private.document);
        assert_eq!(sheet, None, "a new area");
    }

    #[test]
    fn a_private_part_that_does_not_fit_is_told_apart() {
        let (file, lines, personal_lines) = lose_everything();
        let device = TestDevice::new();
        let mut page = restore(&device, &Session::default());
        let outdated = OpenPrivatePartOutcome::Outdated;
        assert_eq!(page.open_private_part("", &personal_lines), outdated);
        let preview = open(&mut page, &file, &lines);
        let [alex, robin] = ["Alex", "Robin"].map(|name| member_id(&preview, name));
        let mut typo = personal_lines.clone();
        typo[4].pop();
        for (member_id, lines, expected) in [
            (&alex, &typo, OpenPrivatePartOutcome::Typos(vec![5])),
            (&alex, &lines, OpenPrivatePartOutcome::OtherSheet),
            (&robin, &personal_lines, OpenPrivatePartOutcome::OtherPerson),
            (
                &"nobody".to_owned(),
                &personal_lines,
                OpenPrivatePartOutcome::OtherPerson,
            ),
        ] {
            assert_eq!(page.open_private_part(member_id, lines), expected);
        }
        page.close_backup();
        assert_eq!(page.open_private_part(&alex, &personal_lines), outdated);

        // One without a private part follows.
        let mut backup = BackupCodec::decode(&file).unwrap();
        let private = backup.private.take();
        let without = BackupCodec::encode(&backup).unwrap();
        let preview = open(&mut page, &without, &lines);
        assert!(!preview.has_private_part);
        assert_eq!(page.open_private_part(&alex, &personal_lines), outdated);

        let mut altered = private.unwrap();
        *altered.ciphertext.last_mut().unwrap() ^= 1;
        backup.private = Some(altered);
        open(&mut page, &BackupCodec::encode(&backup).unwrap(), &lines);
        let opened = page.open_private_part(&alex, &personal_lines);
        assert_eq!(opened, OpenPrivatePartOutcome::Damaged);
    }

    /// Whichever moment the backup catches, the task is there once.
    #[test]
    fn a_task_on_its_way_to_another_area_is_not_lost() {
        let app = BackedUpDevice::new();
        create_task(&app, "Buy a present", None, Visibility::Private);
        let lines = app.replace_sheet();
        let personal_lines = app.replace_personal_sheet();
        app.choose_folder();
        let moving = tasks(&app.device, &app.session);
        for _ in 0..8 {
            app.make_files_older();
            thread::scope(|scope| {
                let backup = scope.spawn(|| app.page.back_up_now());
                while !backup.is_finished() {
                    let row = moving.show_tasks(TaskFilter::All).rows.remove(0);
                    let visibility = if row.is_private {
                        Visibility::Shared
                    } else {
                        Visibility::Private
                    };
                    let edit = TaskEditInput {
                        key: OccurrenceKey {
                            task_id: row.task_id,
                            number: row.number,
                            is_private: row.is_private,
                        },
                        after: TaskInput {
                            visibility,
                            ..row.draft.clone()
                        },
                        before: row.draft,
                    };
                    let edited = moving.edit_task(edit).unwrap();
                    assert_eq!(edited, EditTaskOutcome::Saved);
                }
            });
            let (device, session) = (TestDevice::new(), Session::default());
            let mut page = restore(&device, &session);
            let preview = open(&mut page, &app.read_backup(), &lines);
            let alex = preview.saved_by_member_id;
            let opened = page.open_private_part(&alex, &personal_lines);
            assert_eq!(opened, OpenPrivatePartOutcome::Opened);
            page.restore_household(&draft(alex), PIN).unwrap();
            let rows = tasks(&device, &session).show_tasks(TaskFilter::All).rows;
            assert_eq!(rows.len(), 1);
        }
    }

    /// Whoever holds the folder puts the parts of two days together.
    #[test]
    fn parts_of_two_files_do_not_fit() {
        let app = BackedUpDevice::new();
        let lines = app.replace_sheet();
        let personal_lines = app.replace_personal_sheet();
        app.choose_folder();
        let mut mixed = BackupCodec::decode(&app.read_backup()).unwrap();
        app.make_files_older();
        app.page.back_up_now();
        let newer = BackupCodec::decode(&app.read_backup()).unwrap();
        mixed.private = newer.private;
        let device = TestDevice::new();
        let mut page = restore(&device, &Session::default());
        let file = BackupCodec::encode(&mixed).unwrap();
        let preview = open(&mut page, &file, &lines);
        let opened = page.open_private_part(&preview.saved_by_member_id, &personal_lines);
        assert_eq!(opened, OpenPrivatePartOutcome::Damaged);
    }

    #[test]
    fn what_does_not_fit_is_told_apart() {
        let app = BackedUpDevice::new();
        let lines = app.replace_sheet();
        app.choose_folder();
        let file = app.read_backup();
        let device = TestDevice::new();
        let mut page = restore(&device, &Session::default());
        let mut typo = lines.clone();
        typo[1].pop();
        let opened = page.open_backup(&file, &typo);
        assert_eq!(opened, OpenBackupOutcome::Typos(vec![2]));
        let opened = page.open_backup(b"%PDF", &lines);
        let problem = BackupFileProblem::NoBackup;
        assert_eq!(opened, OpenBackupOutcome::Unreadable(problem));
        let mut altered = file.clone();
        *altered.iter_mut().nth_back(1).unwrap() ^= 1;
        let opened = page.open_backup(&altered, &lines);
        let problem = BackupFileProblem::Damaged;
        assert_eq!(opened, OpenBackupOutcome::Unreadable(problem));
        let other = app.replace_sheet();
        assert_eq!(
            page.open_backup(&file, &other),
            OpenBackupOutcome::OtherSheet
        );
        // What failed to open leaves nothing to restore.
        open(&mut page, &file, &lines);
        page.open_backup(&file, &other);
        let restored = page.restore_household(&draft("0".repeat(32)), PIN);
        assert_eq!(restored.unwrap(), RestoreHouseholdOutcome::Outdated);
    }

    #[test]
    fn a_household_that_is_there_is_never_replaced() {
        let app = BackedUpDevice::new();
        let lines = app.replace_sheet();
        app.choose_folder();
        let mut page = restore(&app.device, &app.session);
        let preview = open(&mut page, &app.read_backup(), &lines);
        let before = app.session.read_known_devices();
        let draft = draft(member_id(&preview, "Alex"));
        let restored = page.restore_household(&draft, PIN).unwrap();
        assert_eq!(restored, RestoreHouseholdOutcome::Outdated);
        assert_eq!(app.session.read_known_devices(), before);
        page.close_backup();
        assert!(page.pending.read().is_none());
    }

    #[test]
    fn input_can_be_corrected() {
        let app = BackedUpDevice::new();
        let lines = app.replace_sheet();
        app.choose_folder();
        let device = TestDevice::new();
        let mut page = restore(&device, &Session::default());
        let preview = open(&mut page, &app.read_backup(), &lines);
        let mut draft = draft(member_id(&preview, "Alex"));
        draft.device_name = " ".into();
        let restored = page.restore_household(&draft, "123").unwrap();
        let problems = vec![InputProblem::DeviceNameMissing, InputProblem::PinTooShort];
        assert_eq!(restored, RestoreHouseholdOutcome::Invalid(problems));
        draft.device_name = "New phone".into();
        let stranger = RestoreDraft {
            former_member_id: "1".repeat(32),
            ..draft.clone()
        };
        let restored = page.restore_household(&stranger, PIN).unwrap();
        assert_eq!(restored, RestoreHouseholdOutcome::Outdated);
        let restored = page.restore_household(&draft, PIN).unwrap();
        assert!(matches!(restored, RestoreHouseholdOutcome::Restored(_)));
    }

    /// Every device is gone. Robin restores the household, and Alex, who made
    /// the backup, comes back with a new phone.
    #[test]
    fn whoever_comes_back_fetches_their_private_area() {
        let (file, lines, personal_lines) = lose_everything();
        let mut peers = loopback_peers(2).into_iter();
        let robin = TestHome::new(peers.next().unwrap());
        let mut page = restore(&robin.device, &robin.session);
        let preview = open(&mut page, &file, &lines);
        let former = member_id(&preview, "Alex");
        page.restore_household(&draft(member_id(&preview, "Robin")), PIN)
            .unwrap();
        let name = "Alex".into();
        let new_person = HouseholdInvitationPurpose::NewPerson { name };
        let alex = robin.invite(peers.next().unwrap(), new_person);

        let mut page = restore(&alex.device, &alex.session);
        let open_both = |page: &mut RestoreInteractors| {
            open(page, &file, &lines);
            let opened = page.open_private_part(&former, &personal_lines);
            assert_eq!(opened, OpenPrivatePartOutcome::Opened);
        };
        let recover = |page: &mut RestoreInteractors| page.recover_private_entries().unwrap();
        assert_eq!(recover(&mut page), RecoverEntriesOutcome::Outdated);
        open_both(&mut page);
        assert_eq!(recover(&mut page), RecoverEntriesOutcome::OtherPerson);

        let household = HouseholdInteractors::new(
            alex.device.folder.path(),
            alex.session.clone(),
            alex.queue.clone(),
            alex.notices.clone(),
        );
        let members = household.show_household().members;
        assert_eq!(members.len(), 3);
        let me = members.into_iter().find(|member| member.is_me).unwrap();
        let merged = household.merge_members(&former, &me.member_id).unwrap();
        assert!(matches!(merged, MergeMembersOutcome::Merged(_)));

        alex.session.forget_private_area();
        assert_eq!(recover(&mut page), RecoverEntriesOutcome::Locked);
        alex.device
            .private_interactors(&alex.session)
            .open_private_area(PIN)
            .unwrap();
        assert_eq!(recover(&mut page), RecoverEntriesOutcome::Recovered(1));
        assert_eq!(recover(&mut page), RecoverEntriesOutcome::Outdated);
        open_both(&mut page);
        assert_eq!(recover(&mut page), RecoverEntriesOutcome::Recovered(0));

        let rows = tasks(&alex.device, &alex.session)
            .show_tasks(TaskFilter::All)
            .rows;
        let rows: Vec<_> = rows
            .iter()
            .map(|row| (row.title.as_str(), row.person_names.as_slice()))
            .collect();
        assert_eq!(rows.len(), 3);
        // Robin has another identifier today, too.
        assert!(rows.contains(&("Buy a present", &["Robin".to_owned()])));
        let private = alex.open_areas().1.document;
        assert!(HouseholdDocumentMapper::read_personal_sheet(&private).is_none());
        // Nothing of it reaches the family.
        assert!(!robin_sees(&robin, "Buy a present"));
    }

    fn robin_sees(robin: &TestHome, title: &str) -> bool {
        let rows = tasks(&robin.device, &robin.session)
            .show_tasks(TaskFilter::All)
            .rows;
        rows.iter().any(|row| row.title == title)
    }

    /// Nothing was lost but an entry.
    #[test]
    fn whoever_is_still_here_fetches_what_is_missing() {
        let app = BackedUpDevice::new();
        create_task(&app, "Buy a present", None, Visibility::Private);
        let lines = app.replace_sheet();
        let personal_lines = app.replace_personal_sheet();
        app.choose_folder();
        let mut page = restore(&app.device, &app.session);
        let preview = open(&mut page, &app.read_backup(), &lines);
        page.open_private_part(&preview.saved_by_member_id, &personal_lines);
        let access = app.session.read_known_devices().access;
        let part = page.pending.read_private_part().unwrap();
        let (_, area) = PrivateRecovery::run(app.session.read_open_household(), &access, part);
        assert!(area.is_none(), "nothing to save");
        let recovered = page.recover_private_entries().unwrap();
        assert_eq!(recovered, RecoverEntriesOutcome::Recovered(0));
    }
}
