//! The recovery sheet whose test line is still missing.

use mentalibra_core::{
    device_log::{EntryId, LogSheet},
    household::{RecoveryCode, TestLine},
};
use mentalibra_store::key_wrapper::KeyWrapper;

/// The line belongs to another sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mismatch;

/// Holds the newest sheet until it is confirmed. Only in memory.
#[derive(Debug, Default)]
pub struct PendingSheet {
    sheet: Option<(RecoveryCode, LogSheet)>,
}

impl PendingSheet {
    /// Replaces a sheet that was never confirmed.
    pub fn hold_pending_sheet(&mut self, code: RecoveryCode, sheet: LogSheet) {
        self.sheet = Some((code, sheet));
    }

    /// The public part of the sheet, if the line is on it.
    pub fn compare_with_pending_sheet(&self, line: &TestLine) -> Result<LogSheet, Mismatch> {
        let (code, sheet) = self.sheet.as_ref().ok_or(Mismatch)?;
        code.lines
            .iter()
            .any(|own| own.line_number == line.line_number && own.digits == line.digits)
            .then_some(*sheet)
            .ok_or(Mismatch)
    }

    /// Seals the household for this sheet, while the code is still known.
    pub fn seal_household(&self, household_anchor: EntryId) -> Option<[u8; 32]> {
        let (code, _) = self.sheet.as_ref()?;
        Some(KeyWrapper::seal_household(code, household_anchor))
    }

    /// Forgets the code.
    pub fn discard_pending_sheet(&mut self) {
        self.sheet = None;
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::household::DeviceId;
    use mentalibra_store::secret_provider::SecretProvider;

    use super::*;
    use crate::{
        recovery_code_factory::RecoveryCodeFactory, setup_interactors::test_data::valid_sheet,
    };

    fn code() -> RecoveryCode {
        RecoveryCodeFactory::create(&SecretProvider::draw_recovery_digits())
    }

    fn sheet(number: u8) -> LogSheet {
        valid_sheet(number, DeviceId::from_bytes([1; 16])).sheet
    }

    fn line(code: &RecoveryCode, index: usize) -> TestLine {
        TestLine {
            line_number: code.lines[index].line_number,
            digits: code.lines[index].digits.clone(),
        }
    }

    #[test]
    fn every_line_of_the_newest_sheet_matches() {
        let (old, new) = (code(), code());
        let mut pending = PendingSheet::default();
        pending.hold_pending_sheet(old.clone(), sheet(1));
        pending.hold_pending_sheet(new.clone(), sheet(2));
        for index in 0..5 {
            let compare = |code| pending.compare_with_pending_sheet(&line(code, index));
            assert_eq!(compare(&new), Ok(sheet(2)));
            assert_eq!(compare(&old), Err(Mismatch));
        }
    }

    #[test]
    fn line_must_have_its_own_number() {
        let code = code();
        let mut pending = PendingSheet::default();
        pending.hold_pending_sheet(code.clone(), sheet(1));
        let mut line = line(&code, 0);
        line.line_number = 2;
        assert_eq!(pending.compare_with_pending_sheet(&line), Err(Mismatch));
    }

    #[test]
    fn nothing_matches_after_discarding() {
        let code = code();
        let mut pending = PendingSheet::default();
        pending.hold_pending_sheet(code.clone(), sheet(1));
        pending.discard_pending_sheet();
        assert_eq!(
            pending.compare_with_pending_sheet(&line(&code, 0)),
            Err(Mismatch)
        );
    }
}
