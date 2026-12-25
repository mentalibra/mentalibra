//! Decides whether the household needs a new recovery sheet.

use mentalibra_core::device_log::HouseholdAccess;

/// Decides about the recovery sheet.
#[derive(Debug)]
pub struct RecoverySheetRules;

impl RecoverySheetRules {
    /// "Today" suggests a new sheet if none counts, and after every removal
    /// of a device since the sheet was made: its person may have kept a copy.
    pub fn is_new_sheet_advised(access: &HouseholdAccess) -> bool {
        access.valid_sheet.is_none_or(|valid| {
            let mut removals = access.devices.iter().filter_map(|device| device.removal);
            removals.any(|removal| removal.removed_at >= valid.created_at)
        })
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::household::{DeviceId, MemberId, Timestamp};

    use super::*;
    use crate::setup_interactors::test_data::*;

    #[test]
    fn a_new_sheet_is_advised_without_one_and_after_a_removal() {
        let person = MemberId::from_bytes([1; 16]);
        let phone = device_access(1, person, "Phone");
        let lost = removed(device_access(2, person, "Lost"));
        let removed_at = lost.removal.unwrap().removed_at.unix_millis;
        let is_advised = |made_at: Option<i64>, devices: &[_]| {
            let mut access = access_of(devices);
            access.valid_sheet = made_at.map(|unix_millis| {
                let mut sheet = valid_sheet(9, DeviceId::from_bytes([1; 16]));
                sheet.created_at = Timestamp { unix_millis };
                sheet
            });
            RecoverySheetRules::is_new_sheet_advised(&access)
        };
        let [only_phone, both] = [vec![phone.clone()], vec![phone, lost]];
        assert!(is_advised(None, &only_phone));
        assert!(!is_advised(Some(0), &only_phone));
        assert!(is_advised(Some(removed_at), &both));
        assert!(!is_advised(Some(removed_at + 1), &both));
    }
}
