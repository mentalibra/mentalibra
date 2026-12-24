//! Which notices about the recovery sheet and lost devices are new on this
//! device.

use mentalibra_core::{
    device_log::DeviceState,
    household::{DeviceId, Household},
};
use mentalibra_store::shown_notice_store::ShownNotices;

use crate::{
    dialog::{DeviceSummary, RecoveryNotices},
    household_devices::HouseholdDevices,
    session::KnownDevices,
};

/// Compares the household with what this device has shown.
#[derive(Debug)]
pub struct RecoveryNoticeRules;

impl RecoveryNoticeRules {
    /// Joins with the sheet and lost devices that were not shown yet, and
    /// whether another device confirmed a sheet since. This device's own
    /// doings are no news.
    pub fn new_notices(
        known: &KnownDevices,
        household: &Household,
        this_device: DeviceId,
        shown: &ShownNotices,
    ) -> RecoveryNotices {
        let access = &known.access;
        let is_new = |seen: &[DeviceId], device: &DeviceSummary| {
            let mut seen = seen.iter();
            !device.is_this_device && seen.all(|seen| seen.to_string() != device.device_id)
        };
        let mut sheet_joins = HouseholdDevices::list(access, household, this_device);
        sheet_joins.retain(|device| {
            device.joined_with_sheet_at.is_some() && is_new(&shown.sheet_joins, device)
        });
        let mut dropped_devices = HouseholdDevices::list_dropped(known, household, this_device);
        dropped_devices.retain(|device| is_new(&shown.dropped_devices, device));
        let sheet_replaced = access.valid_sheet.is_some_and(|valid| {
            shown
                .sheet_id
                .is_some_and(|seen| seen != valid.sheet.sheet_id)
                && valid.created_by != this_device
        });
        RecoveryNotices {
            sheet_joins,
            dropped_devices,
            sheet_replaced,
            sheet_id: access
                .valid_sheet
                .map(|valid| valid.sheet.sheet_id.to_string()),
        }
    }

    /// Adds what the page showed, and nothing that arrived since.
    pub fn mark_shown(mut shown: ShownNotices, read: ShownNotices) -> ShownNotices {
        for (known, read) in [
            (&mut shown.sheet_joins, read.sheet_joins),
            (&mut shown.dropped_devices, read.dropped_devices),
        ] {
            known.extend(read);
            known.sort();
            known.dedup();
        }
        shown.sheet_id = read.sheet_id.or(shown.sheet_id);
        shown
    }

    /// Everything there is now counts as shown.
    pub fn all_shown(known: &KnownDevices) -> ShownNotices {
        let access = &known.access;
        let joined = access.devices.iter();
        let removed = joined.clone();
        ShownNotices {
            sheet_joins: joined
                .filter(|device| device.joined_with_sheet.is_some())
                .map(|device| device.device_id)
                .collect(),
            dropped_devices: removed
                .filter(|device| device.state == DeviceState::Removed)
                .map(|device| device.device_id)
                .collect(),
            sheet_id: access.valid_sheet.map(|valid| valid.sheet.sheet_id),
        }
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        device_log::{DeviceAccess, HouseholdAccess, ValidSheet},
        household::{HouseholdId, Member, MemberId, SheetId, Timestamp},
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
    fn known() -> KnownDevices {
        KnownDevices {
            access: HouseholdAccess {
                valid_sheet: sheet(9, 1),
                ..access_of(&[device(1, false), device(2, true)])
            },
            ..known_devices()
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
        let known = known();
        let notices =
            RecoveryNoticeRules::new_notices(&known, &household(), ME, &ShownNotices::default());
        assert_eq!(notices.sheet_joins.len(), 1);
        assert_eq!(notices.sheet_joins[0].device_name, "Device 2");
        let shown = RecoveryNoticeRules::all_shown(&known);
        let later = RecoveryNoticeRules::new_notices(&known, &household(), ME, &shown);
        assert!(later.sheet_joins.is_empty());
        assert!(!later.sheet_replaced);
    }

    #[test]
    fn only_what_was_shown_counts_as_read() {
        let mut known = known();
        let shown = RecoveryNoticeRules::all_shown(&known);
        known.access.devices.push(device(3, true));
        known.access.valid_sheet = sheet(10, 3);
        let marked = RecoveryNoticeRules::mark_shown(
            shown,
            ShownNotices {
                sheet_joins: vec![DeviceId::from_bytes([2; 16])],
                dropped_devices: Vec::new(),
                sheet_id: Some(SheetId::from_bytes([9; 16])),
            },
        );
        let notices = RecoveryNoticeRules::new_notices(&known, &household(), ME, &marked);
        assert_eq!(notices.sheet_joins.len(), 1);
        assert_eq!(notices.sheet_joins[0].device_name, "Device 3");
        assert!(notices.sheet_replaced);
    }

    #[test]
    fn a_device_that_left_with_another_one_shows_until_it_was_read() {
        let mut known = known();
        let shown = RecoveryNoticeRules::all_shown(&known);
        let mut dropped = [device(3, false), device(1, false)].map(removed);
        // This device knows it already.
        dropped[1].device_id = ME;
        known.access.devices = dropped.to_vec();
        let find = |shown: &ShownNotices| {
            let notices = RecoveryNoticeRules::new_notices(&known, &household(), ME, shown);
            let names = notices.dropped_devices.into_iter();
            names.map(|device| device.device_name).collect::<Vec<_>>()
        };
        assert_eq!(find(&shown), ["Device 3"]);
        let read = ShownNotices {
            dropped_devices: vec![dropped[0].device_id],
            ..ShownNotices::default()
        };
        let marked = RecoveryNoticeRules::mark_shown(shown.clone(), read.clone());
        assert!(find(&marked).is_empty());
        assert_eq!(marked.sheet_id, shown.sheet_id, "nothing else was read");
        assert_eq!(marked.sheet_joins, shown.sheet_joins);
        assert_eq!(
            RecoveryNoticeRules::mark_shown(marked.clone(), read),
            marked
        );
        assert!(find(&RecoveryNoticeRules::all_shown(&known)).is_empty());
    }

    #[test]
    fn an_own_join_is_no_news() {
        let known = known();
        let notices = RecoveryNoticeRules::new_notices(
            &known,
            &household(),
            DeviceId::from_bytes([2; 16]),
            &ShownNotices::default(),
        );
        assert!(notices.sheet_joins.is_empty());
    }

    #[test]
    fn only_a_sheet_of_another_device_counts_as_replaced() {
        let mut known = known();
        let shown = RecoveryNoticeRules::all_shown(&known);
        known.access.valid_sheet = sheet(10, 3);
        assert!(RecoveryNoticeRules::new_notices(&known, &household(), ME, &shown).sheet_replaced);
        known.access.valid_sheet = sheet(10, 1);
        assert!(!RecoveryNoticeRules::new_notices(&known, &household(), ME, &shown).sheet_replaced);
    }

    #[test]
    fn without_a_record_of_a_sheet_nothing_counts_as_replaced() {
        let known = known();
        let notices =
            RecoveryNoticeRules::new_notices(&known, &household(), ME, &ShownNotices::default());
        assert!(!notices.sheet_replaced);
    }
}
