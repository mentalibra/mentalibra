//! What is printed on a recovery sheet.

use mentalibra_core::{
    device_log::LogSheet,
    household::{Household, RecoveryCode, Timestamp},
};

use crate::dialog::RecoverySheet;

/// Puts together the sheet the user prints or copies by hand.
#[derive(Debug)]
pub struct SheetLayout;

impl SheetLayout {
    /// The sheet with everything needed to tell it from others.
    pub fn compose(
        household: &Household,
        code: &RecoveryCode,
        sheet: &LogSheet,
        created_at: Timestamp,
    ) -> RecoverySheet {
        RecoverySheet {
            household_name: household.name.clone(),
            sheet_id: sheet.sheet_id.to_string(),
            created_at,
            lines: code.lines.clone(),
        }
    }
}
