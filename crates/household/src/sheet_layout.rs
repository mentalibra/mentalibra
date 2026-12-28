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
            person_name: None,
            sheet_id: sheet.sheet_id.to_string(),
            created_at,
            lines: code.lines.clone(),
        }
    }

    /// The sheet of one person. Their name keeps it apart from the one of the
    /// household.
    pub fn compose_personal(
        household: &Household,
        person_name: &str,
        code: &RecoveryCode,
        sheet: &LogSheet,
        created_at: Timestamp,
    ) -> RecoverySheet {
        RecoverySheet {
            person_name: Some(person_name.to_owned()),
            ..Self::compose(household, code, sheet, created_at)
        }
    }
}
