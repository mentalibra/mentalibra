//! What is printed on a recovery sheet.

use mentalibra_core::household::{Household, RecoveryCode, RecoveryWrap};

use crate::dialog::RecoverySheet;

/// Puts together the sheet the user prints or copies by hand.
#[derive(Debug)]
pub struct SheetComposer;

impl SheetComposer {
    /// The sheet with everything needed to tell it from others.
    pub fn compose_sheet(
        household: &Household,
        code: &RecoveryCode,
        wrap: &RecoveryWrap,
    ) -> RecoverySheet {
        RecoverySheet {
            household_name: household.name.clone(),
            sheet_id: wrap.sheet_id.to_string(),
            created_at: wrap.created_at,
            lines: code.lines.clone(),
        }
    }
}
