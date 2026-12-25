//! The recovery sheet whose test line is still missing.

use mentalibra_core::household::{RecoveryCode, RecoveryWrap, TestLine};

/// The line belongs to another sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mismatch;

/// Holds the newest sheet until it is confirmed. Only in memory.
#[derive(Debug, Default)]
pub struct PendingSheet {
    sheet: Option<(RecoveryCode, RecoveryWrap)>,
}

impl PendingSheet {
    /// Replaces a sheet that was never confirmed.
    pub fn hold_pending_sheet(&mut self, code: RecoveryCode, wrap: RecoveryWrap) {
        self.sheet = Some((code, wrap));
    }

    /// The wrapped key of the sheet, if the line is on it.
    pub fn compare_with_pending_sheet(&self, line: &TestLine) -> Result<RecoveryWrap, Mismatch> {
        let (code, wrap) = self.sheet.as_ref().ok_or(Mismatch)?;
        code.lines
            .iter()
            .any(|own| own.line_number == line.line_number && own.digits == line.digits)
            .then(|| wrap.clone())
            .ok_or(Mismatch)
    }

    /// Forgets the code.
    pub fn discard_pending_sheet(&mut self) {
        self.sheet = None;
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::household::{AreaId, SheetId, Timestamp};
    use mentalibra_store::secret_provider::SecretProvider;

    use super::*;
    use crate::recovery_code_factory::RecoveryCodeFactory;

    fn code() -> RecoveryCode {
        RecoveryCodeFactory::create(&SecretProvider::draw_recovery_digits())
    }

    fn wrap(number: u8) -> RecoveryWrap {
        RecoveryWrap {
            sheet_id: SheetId::from_bytes([number; 16]),
            area_id: AreaId::from_bytes([1; 16]),
            key_version: 1,
            salt: [0; 32],
            nonce: [0; 24],
            wrapped_key: Vec::new(),
            proof_public_key: [0; 32],
            sealing_public_key: None,
            rotated_key: None,
            created_at: Timestamp { unix_millis: 0 },
            created_by: None,
        }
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
        pending.hold_pending_sheet(old.clone(), wrap(1));
        pending.hold_pending_sheet(new.clone(), wrap(2));
        for index in 0..5 {
            let compare = |code| pending.compare_with_pending_sheet(&line(code, index));
            assert_eq!(compare(&new), Ok(wrap(2)));
            assert_eq!(compare(&old), Err(Mismatch));
        }
    }

    #[test]
    fn line_must_have_its_own_number() {
        let code = code();
        let mut pending = PendingSheet::default();
        pending.hold_pending_sheet(code.clone(), wrap(1));
        let mut line = line(&code, 0);
        line.line_number = 2;
        assert_eq!(pending.compare_with_pending_sheet(&line), Err(Mismatch));
    }

    #[test]
    fn nothing_matches_after_discarding() {
        let code = code();
        let mut pending = PendingSheet::default();
        pending.hold_pending_sheet(code.clone(), wrap(1));
        pending.discard_pending_sheet();
        assert_eq!(
            pending.compare_with_pending_sheet(&line(&code, 0)),
            Err(Mismatch)
        );
    }
}
