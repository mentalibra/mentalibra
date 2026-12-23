//! What the recovery sheet page can do.

use std::path::Path;

use mentalibra_core::{household::TestLine, household_document_mapper::HouseholdDocumentMapper};
use mentalibra_store::{
    area_store::AreaStore, household_file_provider::HouseholdFileProvider, key_wrapper::KeyWrapper,
    save_error::SaveError, secret_provider::SecretProvider,
};
use serde::Serialize;

use crate::{
    area_changes::AreaChanges,
    clock_provider::ClockProvider,
    dialog::RecoverySheet,
    pending_sheet::{Mismatch, PendingSheet},
    recovery_code_factory::RecoveryCodeFactory,
    recovery_code_rules::{RecoveryCodeRules, Typo},
    session::Session,
    sheet_layout::SheetLayout,
    sync_queue::SyncQueue,
};

/// What became of typing a line of the sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum VerifyOutcome {
    /// The sheet is valid from now on and replaces an older one.
    Verified,
    /// The line with this number was not copied correctly.
    Typo(u8),
    /// The line belongs to another sheet.
    Mismatch,
}

/// The interactions of the recovery sheet page.
#[derive(Debug)]
pub struct RecoveryInteractors {
    session: Session,
    area_changes: AreaChanges,
    pending: PendingSheet,
}

impl RecoveryInteractors {
    /// Works on the household in `folder` once `session` is open.
    pub fn new(folder: &Path, session: Session, sync_queue: SyncQueue) -> Self {
        let areas = AreaStore::new(HouseholdFileProvider::new(folder));
        Self {
            area_changes: AreaChanges::new(session.clone(), areas, sync_queue),
            session,
            pending: PendingSheet::default(),
        }
    }

    /// Draws a new sheet. Saves nothing: the sheet counts once a line of it
    /// was typed.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn create_recovery_sheet(&mut self) -> RecoverySheet {
        let digits = SecretProvider::draw_recovery_digits();
        let code = RecoveryCodeFactory::create(digits.as_slice());
        let now = ClockProvider::read_clock();
        let open = self.session.read_open_household();
        let mut wrap = KeyWrapper::wrap_with_recovery_code(&code, &open.keyring.family_key, now);
        wrap.created_by = Some(open.keyring.device_id);
        self.pending.hold_pending_sheet(code.clone(), wrap.clone());
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        SheetLayout::compose(&household, &code, &wrap)
    }

    /// Makes the new sheet valid if the line was copied from it.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn verify_test_line(&mut self, line: &TestLine) -> Result<VerifyOutcome, SaveError> {
        let line = match RecoveryCodeRules::check_line(line) {
            Ok(line) => line,
            Err(Typo { line_number }) => return Ok(VerifyOutcome::Typo(line_number)),
        };
        let wrap = match self.pending.compare_with_pending_sheet(&line) {
            Ok(wrap) => wrap,
            Err(Mismatch) => return Ok(VerifyOutcome::Mismatch),
        };
        self.area_changes.save_and_commit(|open| {
            let mut family = open.into_family_area();
            let mut wrap = wrap;
            // The key may have changed since the sheet was shown, even if a
            // concurrent rotation used the same version.
            wrap.rotated_key = KeyWrapper::wrap_for_recovery_sheet(&family.key, &wrap);
            family.document = HouseholdDocumentMapper::write_recovery_wrap(family.document, &wrap);
            Some(family)
        })?;
        self.pending.discard_pending_sheet();
        Ok(VerifyOutcome::Verified)
    }
}

/// The interactions on real files, with every object dropped in between.
#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, fs, path::PathBuf};

    use mentalibra_core::household::CodeLine;

    use super::*;
    use crate::{
        session::Session,
        setup_interactors::{UnlockOutcome, test_data::*},
    };

    fn recovery(device: &TestDevice, session: &Session) -> RecoveryInteractors {
        RecoveryInteractors::new(device.folder.path(), session.clone(), unheard_queue())
    }

    /// A founded household and its open session.
    fn founded() -> (TestDevice, Session) {
        let device = TestDevice::new();
        let session = Session::default();
        device
            .launch_app(&session)
            .create_household(&draft(), PIN)
            .unwrap();
        (device, session)
    }

    fn unlock(device: &TestDevice) -> (UnlockOutcome, Session) {
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.start();
        (app.unlock_app(PIN).unwrap(), session)
    }

    fn test_line(line: &CodeLine) -> TestLine {
        TestLine {
            line_number: line.line_number,
            digits: line.digits.clone(),
        }
    }

    fn files(device: &TestDevice) -> BTreeMap<PathBuf, Vec<u8>> {
        let folder = device.folder.path();
        [folder.to_path_buf(), folder.join("areas")]
            .iter()
            .flat_map(|folder| fs::read_dir(folder).unwrap())
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_file())
            .map(|path| (path.clone(), fs::read(path).unwrap()))
            .collect()
    }

    #[test]
    fn creating_a_sheet_writes_nothing() {
        let (device, session) = founded();
        let before = files(&device);
        assert_eq!(before.len(), 3);
        let sheet = recovery(&device, &session).create_recovery_sheet();
        assert_eq!(sheet.household_name, draft().household_name);
        assert_eq!(sheet.lines.len(), 5);
        assert_eq!(files(&device), before);
        assert!(matches!(unlock(&device).0, UnlockOutcome::SheetMissing(_)));
    }

    #[test]
    fn verified_sheet_finishes_the_setup_and_opens_the_family_key() {
        let (device, session) = founded();
        let mut page = recovery(&device, &session);
        let sheet = page.create_recovery_sheet();
        assert_eq!(
            page.verify_test_line(&test_line(&sheet.lines[2])).unwrap(),
            VerifyOutcome::Verified
        );

        let (outcome, session) = unlock(&device);
        assert_eq!(outcome, UnlockOutcome::Ready(summary()));
        let open = session.read_open_household();
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        let wrap = household.recovery.unwrap();
        assert_eq!(wrap.sheet_id.to_string(), sheet.sheet_id);
        assert_eq!(wrap.created_at, sheet.created_at);
        assert_eq!(wrap.created_by, Some(open.keyring.device_id));
        let code = mentalibra_core::household::RecoveryCode { lines: sheet.lines };
        let key = KeyWrapper::unwrap_with_recovery_code(&code, &wrap).unwrap();
        assert_eq!(key.secret.expose(), open.keyring.family_key.secret.expose());
    }

    #[test]
    fn wrong_lines_change_nothing_and_can_be_corrected() {
        let (device, session) = founded();
        let mut page = recovery(&device, &session);
        let old = page.create_recovery_sheet();
        let sheet = page.create_recovery_sheet();
        let before = files(&device);

        let mut typo = test_line(&sheet.lines[3]);
        typo.digits.pop();
        assert_eq!(
            page.verify_test_line(&typo).unwrap(),
            VerifyOutcome::Typo(4)
        );
        assert_eq!(
            page.verify_test_line(&test_line(&old.lines[0])).unwrap(),
            VerifyOutcome::Mismatch
        );
        assert_eq!(files(&device), before);
        assert_eq!(
            page.verify_test_line(&test_line(&sheet.lines[0])).unwrap(),
            VerifyOutcome::Verified
        );
    }

    #[test]
    fn confirmed_code_is_forgotten() {
        let (device, session) = founded();
        let mut page = recovery(&device, &session);
        let line = test_line(&page.create_recovery_sheet().lines[0]);
        page.verify_test_line(&line).unwrap();
        assert_eq!(
            page.verify_test_line(&line).unwrap(),
            VerifyOutcome::Mismatch
        );
    }

    #[test]
    fn line_can_be_typed_again_if_saving_fails() {
        let (device, session) = founded();
        let mut page = recovery(&device, &session);
        let line = test_line(&page.create_recovery_sheet().lines[0]);
        let areas = device.folder.path().join("areas");
        let moved = device.folder.path().join("moved");
        fs::rename(&areas, &moved).unwrap();
        fs::write(&areas, b"in the way").unwrap();
        assert!(page.verify_test_line(&line).is_err());

        fs::remove_file(&areas).unwrap();
        fs::rename(&moved, &areas).unwrap();
        assert_eq!(
            page.verify_test_line(&line).unwrap(),
            VerifyOutcome::Verified
        );
        assert_eq!(unlock(&device).0, UnlockOutcome::Ready(summary()));
    }

    #[test]
    fn newer_sheet_replaces_the_older_one() {
        let (device, session) = founded();
        let mut page = recovery(&device, &session);
        let mut confirm = || {
            let sheet = page.create_recovery_sheet();
            page.verify_test_line(&test_line(&sheet.lines[0])).unwrap();
            sheet.sheet_id
        };
        let (_, newer) = (confirm(), confirm());
        let open = unlock(&device).1.read_open_household();
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        assert_eq!(household.recovery.unwrap().sheet_id.to_string(), newer);
    }
}
