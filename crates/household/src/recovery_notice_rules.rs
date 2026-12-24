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
        let sheet_replaced = household.recovery.as_ref().is_some_and(|sheet| {
            shown.sheet_id.is_some_and(|seen| seen != sheet.sheet_id)
                && sheet.created_by != Some(this_device)
        });
        RecoveryNotices {
            sheet_joins,
            sheet_replaced,
            sheet_id: household
                .recovery
                .as_ref()
                .map(|sheet| sheet.sheet_id.to_string()),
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
    pub fn all_shown(access: &HouseholdAccess, household: &Household) -> ShownNotices {
        ShownNotices {
            sheet_joins: access
                .devices
                .iter()
                .filter(|device| device.joined_with_sheet.is_some())
                .map(|device| device.device_id)
                .collect(),
            sheet_id: household.recovery.as_ref().map(|sheet| sheet.sheet_id),
        }
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::household::{
        AreaId, Device, DevicePublicKeys, HouseholdId, Member, MemberId, RecoveryWrap, SheetJoin,
        Timestamp,
    };

    use crate::setup_interactors::test_data::access_of;

    use super::*;

    fn device(number: u8, joined: bool) -> Device {
        Device {
            device_id: DeviceId::from_bytes([number; 16]),
            member_id: MemberId::from_bytes([1; 16]),
            name: format!("Device {number}"),
            public_keys: DevicePublicKeys {
                endpoint: [number; 32],
                sealing: [number; 32],
            },
            removal: None,
            joined_with_sheet: joined.then_some(SheetJoin {
                sheet_id: SheetId::from_bytes([9; 16]),
                joined_at: Timestamp { unix_millis: 5 },
            }),
        }
    }

    fn sheet(number: u8, created_by: u8) -> RecoveryWrap {
        RecoveryWrap {
            sheet_id: SheetId::from_bytes([number; 16]),
            area_id: AreaId::from_bytes([8; 16]),
            key_version: 1,
            salt: [0; 32],
            nonce: [0; 24],
            wrapped_key: Vec::new(),
            proof_public_key: [0; 32],
            sealing_public_key: None,
            rotated_key: None,
            created_at: Timestamp { unix_millis: 1 },
            created_by: Some(DeviceId::from_bytes([created_by; 16])),
        }
    }

    /// This device is 1, device 2 joined with the sheet.
    fn household() -> Household {
        Household {
            household_id: HouseholdId::from_bytes([7; 16]),
            name: "Test household".into(),
            founded_at: Timestamp { unix_millis: 0 },
            members: vec![Member {
                member_id: MemberId::from_bytes([1; 16]),
                name: "Alex".into(),
            }],
            devices: vec![device(1, false), device(2, true)],
            areas: Vec::new(),
            relay_urls: Vec::new(),
            recovery: Some(sheet(9, 1)),
        }
    }

    fn access(household: &Household) -> HouseholdAccess {
        access_of(&household.devices)
    }

    const ME: DeviceId = DeviceId::from_bytes([1; 16]);

    #[test]
    fn a_join_shows_until_it_was_read() {
        let household = household();
        let notices = RecoveryNoticeRules::new_notices(
            &access(&household),
            &household,
            ME,
            &ShownNotices::default(),
        );
        assert_eq!(notices.sheet_joins.len(), 1);
        assert_eq!(notices.sheet_joins[0].device_name, "Device 2");
        let shown = RecoveryNoticeRules::all_shown(&access(&household), &household);
        let later = RecoveryNoticeRules::new_notices(&access(&household), &household, ME, &shown);
        assert!(later.sheet_joins.is_empty());
        assert!(!later.sheet_replaced);
    }

    #[test]
    fn only_what_was_shown_counts_as_read() {
        let mut household = household();
        let shown = RecoveryNoticeRules::all_shown(&access(&household), &household);
        household.devices.push(device(3, true));
        household.recovery = Some(sheet(10, 3));
        let marked = RecoveryNoticeRules::mark_shown(
            shown,
            &[DeviceId::from_bytes([2; 16])],
            Some(SheetId::from_bytes([9; 16])),
        );
        let notices =
            RecoveryNoticeRules::new_notices(&access(&household), &household, ME, &marked);
        assert_eq!(notices.sheet_joins.len(), 1);
        assert_eq!(notices.sheet_joins[0].device_name, "Device 3");
        assert!(notices.sheet_replaced);
    }

    #[test]
    fn an_own_join_is_no_news() {
        let household = household();
        let notices = RecoveryNoticeRules::new_notices(
            &access(&household),
            &household,
            DeviceId::from_bytes([2; 16]),
            &ShownNotices::default(),
        );
        assert!(notices.sheet_joins.is_empty());
    }

    #[test]
    fn only_a_sheet_of_another_device_counts_as_replaced() {
        let mut household = household();
        let shown = RecoveryNoticeRules::all_shown(&access(&household), &household);
        household.recovery = Some(sheet(10, 3));
        assert!(
            RecoveryNoticeRules::new_notices(&access(&household), &household, ME, &shown)
                .sheet_replaced
        );
        household.recovery = Some(sheet(10, 1));
        assert!(
            !RecoveryNoticeRules::new_notices(&access(&household), &household, ME, &shown)
                .sheet_replaced
        );
    }

    #[test]
    fn without_a_record_of_a_sheet_nothing_counts_as_replaced() {
        let household = household();
        let notices = RecoveryNoticeRules::new_notices(
            &access(&household),
            &household,
            ME,
            &ShownNotices::default(),
        );
        assert!(!notices.sheet_replaced);
    }
}
