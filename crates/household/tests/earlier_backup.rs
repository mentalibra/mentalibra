//! Backups that earlier versions have written. Somebody may need one years
//! later, on a new device with the newest app (ADR 0024).
//!
//! Never change a folder in `earlier-backups`. Whenever the format changes,
//! add another one with `write_backup` before the change.

use std::{fs, path::Path, sync::Arc};

use mentalibra_core::{
    household::{HouseholdDraft, TestLine},
    visibility::Visibility,
};
use mentalibra_household::{
    backup_folder_provider::FolderPicker,
    backup_interactors::{BackupInteractors, ChooseFolderOutcome},
    dialog::{RestoreDraft, TaskFilter, TaskInput},
    pending_join_approval::PendingJoinApproval,
    recovery_interactors::{RecoveryInteractors, VerifyOutcome},
    restore_interactors::{OpenBackupOutcome, RestoreHouseholdOutcome, RestoreInteractors},
    session::Session,
    setup_interactors::SetupInteractors,
    sync_notices::SyncNotices,
    sync_queue::{SyncPauses, SyncQueue},
    task_interactors::TaskInteractors,
};
use mentalibra_store::{backup::BackupFolder, keystore_provider::test_data::keystore_with};
use mentalibra_sync::rendezvous_provider::RendezvousProvider;

/// Everything here is invented.
const PIN: &str = "482913";
const MASTER_KEY: [u8; 32] = *b"the key of an invented household";
const BACKUP: &str = "household.mentalibra";
const SHEET: &str = "recovery-sheet.txt";

fn tasks(folder: &Path, session: &Session) -> TaskInteractors {
    let queue = SyncQueue::new(SyncPauses::default()).0;
    TaskInteractors::new(folder, session.clone(), queue, SyncNotices::default())
}

#[test]
fn restores_backups_of_earlier_versions() {
    let folders = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/earlier-backups");
    let mut versions = 0;
    for version in fs::read_dir(folders).unwrap() {
        let version = version.unwrap().path();
        eprintln!("restoring {}", version.display());
        check_backup(&version);
        versions += 1;
    }
    assert!(versions > 0);
}

fn check_backup(version: &Path) {
    let bytes = fs::read(version.join(BACKUP)).unwrap();
    let sheet = fs::read_to_string(version.join(SHEET)).unwrap();
    let lines: Vec<_> = sheet.lines().map(ToOwned::to_owned).collect();
    let folder = tempfile::tempdir().unwrap();
    let session = Session::default();
    let keystore = keystore_with(&MASTER_KEY);
    let mut page = RestoreInteractors::new(folder.path(), keystore, session.clone());

    let OpenBackupOutcome::Opened(preview) = page.open_backup(&bytes, &lines) else {
        panic!("the sheet does not open the backup");
    };
    assert_eq!(preview.household_name, "Birkenweg");
    assert_eq!(preview.saved_by_device, "Laptop");
    let draft = RestoreDraft {
        former_member_id: preview.members[0].member_id.clone(),
        device_name: "New laptop".into(),
    };
    let restored = page.restore_household(&draft, PIN).unwrap();
    let RestoreHouseholdOutcome::Restored(household) = restored else {
        panic!("the household was not restored");
    };
    assert_eq!(household.member_names, ["Alex"]);
    let rows = tasks(folder.path(), &session)
        .show_tasks(TaskFilter::All)
        .rows;
    assert!(rows.iter().any(|task| task.title == "Water the plants"));
}

#[derive(Debug)]
struct OnlyFolder(BackupFolder);

impl FolderPicker for OnlyFolder {
    fn pick_folder(&self) -> Option<BackupFolder> {
        Some(self.0.clone())
    }
}

/// Adds a backup of the version that is checked out:
/// `NEW_BACKUP=v0.2.0 cargo test -p mentalibra-household --test
/// earlier_backup -- --ignored`
#[test]
#[ignore = "writes a new example"]
fn write_backup() {
    let name = std::env::var("NEW_BACKUP").expect("name the folder in NEW_BACKUP");
    let target = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/earlier-backups")
        .join(name);
    assert!(!target.exists(), "an example never changes");
    let (household, backups) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let folder = household.path();
    let session = Session::default();
    let keystore = keystore_with(&MASTER_KEY);
    let queue = || SyncQueue::new(SyncPauses::default()).0;

    let draft = HouseholdDraft {
        household_name: "Birkenweg".into(),
        member_name: "Alex".into(),
        device_name: "Laptop".into(),
    };
    SetupInteractors::new(folder, keystore.clone(), session.clone())
        .create_household(&draft, PIN)
        .unwrap();
    let task = TaskInput {
        title: "Water the plants".into(),
        visibility: Visibility::Shared,
        assignee: None,
        person_ids: Vec::new(),
        due: None,
    };
    tasks(folder, &session).create_task(task).unwrap();

    let mut recovery = RecoveryInteractors::new(
        folder,
        keystore.clone(),
        session.clone(),
        queue(),
        SyncNotices::default(),
        RendezvousProvider::new(),
        PendingJoinApproval::default(),
        Arc::new(|_| {}),
    );
    let sheet = recovery.create_recovery_sheet();
    let line = TestLine {
        line_number: sheet.lines[0].line_number,
        digits: sheet.lines[0].digits.clone(),
    };
    let verified = recovery.verify_test_line(&line).unwrap();
    assert_eq!(verified, VerifyOutcome::Verified);

    let chosen = BackupInteractors::new(
        folder,
        keystore,
        session,
        queue(),
        SyncNotices::default(),
        Arc::new(OnlyFolder(BackupFolder {
            location: backups.path().to_str().unwrap().into(),
            display_name: "Backups".into(),
        })),
    )
    .choose_backup_folder()
    .unwrap();
    assert!(matches!(chosen, ChooseFolderOutcome::Chosen(_)));

    fs::create_dir_all(&target).unwrap();
    let written = fs::read_dir(backups.path()).unwrap().next().unwrap();
    fs::copy(written.unwrap().path(), target.join(BACKUP)).unwrap();
    let lines: Vec<_> = sheet.lines.into_iter().map(|line| line.digits).collect();
    fs::write(target.join(SHEET), lines.join("\n") + "\n").unwrap();
    check_backup(&target);
}
