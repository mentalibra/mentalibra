//! Which notices about the recovery sheet are new on this device.

use mentalibra_core::{
    device_log::HouseholdAccess,
    household::{DeviceId, Household, SheetId},
};
use mentalibra_store::shown_notice_store::ShownNotices;

use crate::{dialog::RecoveryNotices, household_devices::HouseholdDevices};

/// Compares the household with what this device has shown.
#[derive(Debug)]
pub struct RecoveryNoticeRules;

impl RecoveryNoticeRules {
    /// Joins with the sheet that were not shown yet, and whether another
    /// device confirmed a sheet since. This device's own doings are no news.
    pub fn new_notices(
        access: &HouseholdAccess,
        household: &Household,
        this_device: DeviceId,
        shown: &ShownNotices,
    ) -> RecoveryNotices {
        let unseen = |device_id: &str| {
            !shown
                .sheet_joins
                .iter()
                .any(|seen| seen.to_string() == device_id)
        };
        let sheet_joins = HouseholdDevices::list(access, household, this_device)
            .into_iter()
            .filter(|device| {
                device.joined_with_sheet_at.is_some()
                    && !device.is_this_device
                    && unseen(&device.device_id)
            })
            .collect();
        let sheet_replaced = access.valid_sheet.is_some_and(|valid| {
            shown
                .sheet_id
                .is_some_and(|seen| seen != valid.sheet.sheet_id)
                && valid.created_by != this_device
        });
        RecoveryNotices {
            sheet_joins,
            sheet_replaced,
            sheet_id: access
                .valid_sheet
                .map(|valid| valid.sheet.sheet_id.to_string()),
        }
    }

    /// Adds what the page showed, and nothing that arrived since.
    pub fn mark_shown(
        mut shown: ShownNotices,
        device_ids: &[DeviceId],
        sheet_id: Option<SheetId>,
    ) -> ShownNotices {
        for device_id in device_ids {
            if !shown.sheet_joins.contains(device_id) {
                shown.sheet_joins.push(*device_id);
            }
        }
        if sheet_id.is_some() {
            shown.sheet_id = sheet_id;
        }
        shown
    }

    /// Everything there is now counts as shown.
    pub fn all_shown(access: &HouseholdAccess) -> ShownNotices {
        ShownNotices {
            sheet_joins: access
                .devices
                .iter()
                .filter(|device| device.joined_with_sheet.is_some())
                .map(|device| device.device_id)
                .collect(),
            sheet_id: access.valid_sheet.map(|valid| valid.sheet.sheet_id),
        }
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        device_log::{DeviceAccess, ValidSheet},
        household::{HouseholdId, Member, MemberId, Timestamp},
    };

    use crate::setup_interactors::test_data::*;

    use super::*;

    fn device(number: u8, joined: bool) -> DeviceAccess {
        let person = MemberId::from_bytes([1; 16]);
        let device = device_access(number, person, &format!("Device {number}"));
        if joined {
            joined_with_sheet(device)
        } else {
            device
        }
    }

    fn sheet(number: u8, created_by: u8) -> Option<ValidSheet> {
        Some(valid_sheet(number, DeviceId::from_bytes([created_by; 16])))
    }

    /// This device is 1, device 2 joined with the sheet.
    fn access() -> HouseholdAccess {
        HouseholdAccess {
            valid_sheet: sheet(9, 1),
            ..access_of(&[device(1, false), device(2, true)])
        }
    }

    fn household() -> Household {
        Household {
            household_id: HouseholdId::from_bytes([7; 16]),
            name: "Test household".into(),
            founded_at: Timestamp { unix_millis: 0 },
            members: vec![Member {
                member_id: MemberId::from_bytes([1; 16]),
                name: "Alex".into(),
            }],
            device_names: Vec::new(),
            areas: Vec::new(),
            relay_urls: Vec::new(),
        }
    }

    const ME: DeviceId = DeviceId::from_bytes([1; 16]);

    #[test]
    fn a_join_shows_until_it_was_read() {
        let access = access();
        let notices =
            RecoveryNoticeRules::new_notices(&access, &household(), ME, &ShownNotices::default());
        assert_eq!(notices.sheet_joins.len(), 1);
        assert_eq!(notices.sheet_joins[0].device_name, "Device 2");
        let shown = RecoveryNoticeRules::all_shown(&access);
        let later = RecoveryNoticeRules::new_notices(&access, &household(), ME, &shown);
        assert!(later.sheet_joins.is_empty());
        assert!(!later.sheet_replaced);
    }

    #[test]
    fn only_what_was_shown_counts_as_read() {
        let mut access = access();
        let shown = RecoveryNoticeRules::all_shown(&access);
        access.devices.push(device(3, true));
        access.valid_sheet = sheet(10, 3);
        let marked = RecoveryNoticeRules::mark_shown(
            shown,
            &[DeviceId::from_bytes([2; 16])],
            Some(SheetId::from_bytes([9; 16])),
        );
        let notices = RecoveryNoticeRules::new_notices(&access, &household(), ME, &marked);
        assert_eq!(notices.sheet_joins.len(), 1);
        assert_eq!(notices.sheet_joins[0].device_name, "Device 3");
        assert!(notices.sheet_replaced);
    }

    #[test]
    fn an_own_join_is_no_news() {
        let access = access();
        let notices = RecoveryNoticeRules::new_notices(
            &access,
            &household(),
            DeviceId::from_bytes([2; 16]),
            &ShownNotices::default(),
        );
        assert!(notices.sheet_joins.is_empty());
    }

    #[test]
    fn only_a_sheet_of_another_device_counts_as_replaced() {
        let mut access = access();
        let shown = RecoveryNoticeRules::all_shown(&access);
        access.valid_sheet = sheet(10, 3);
        assert!(RecoveryNoticeRules::new_notices(&access, &household(), ME, &shown).sheet_replaced);
        access.valid_sheet = sheet(10, 1);
        assert!(
            !RecoveryNoticeRules::new_notices(&access, &household(), ME, &shown).sheet_replaced
        );
    }

    #[test]
    fn without_a_record_of_a_sheet_nothing_counts_as_replaced() {
        let access = access();
        let notices =
            RecoveryNoticeRules::new_notices(&access, &household(), ME, &ShownNotices::default());
        assert!(!notices.sheet_replaced);
    }
}
