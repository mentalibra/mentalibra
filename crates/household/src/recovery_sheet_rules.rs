//! Decides whether the recovery sheet of the household still counts.

use mentalibra_core::household::{Device, Household, RecoveryWrap};

/// Decides about the recovery sheet.
#[derive(Debug)]
pub struct RecoverySheetRules;

impl RecoverySheetRules {
    /// A sheet counts as long as the device that confirmed it was not
    /// removed: whoever removes a device has to assume its person kept the
    /// sheet. A sheet from before this rule has no creator and still counts.
    pub fn is_sheet_valid(sheet: &RecoveryWrap, devices: &[Device]) -> bool {
        sheet.created_by.is_none_or(|creator| {
            devices
                .iter()
                .any(|device| device.device_id == creator && device.removal.is_none())
        })
    }

    /// The sheet, if it counts.
    pub fn find_valid_sheet<'a>(
        sheet: Option<&'a RecoveryWrap>,
        devices: &[Device],
    ) -> Option<&'a RecoveryWrap> {
        sheet.filter(|sheet| Self::is_sheet_valid(sheet, devices))
    }

    /// "Today" suggests a new sheet if none counts, and after every removal
    /// of a device since the sheet was made: its person may have kept a copy.
    pub fn is_new_sheet_advised(household: &Household) -> bool {
        match Self::find_valid_sheet(household.recovery.as_ref(), &household.devices) {
            None => true,
            Some(sheet) => household.devices.iter().any(|device| {
                device
                    .removal
                    .is_some_and(|removal| removal.removed_at >= sheet.created_at)
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::household::{
        AreaId, DeviceId, DevicePublicKeys, DeviceRemoval, MemberId, SheetId, Timestamp,
    };

    use super::*;

    fn device(number: u8) -> Device {
        Device {
            device_id: DeviceId::from_bytes([number; 16]),
            member_id: MemberId::from_bytes([1; 16]),
            name: format!("Device {number}"),
            public_keys: DevicePublicKeys {
                endpoint: [number; 32],
                sealing: [number; 32],
            },
            removal: None,
            joined_with_sheet: None,
        }
    }

    fn removed(number: u8) -> Device {
        Device {
            removal: Some(DeviceRemoval {
                removed_at: Timestamp { unix_millis: 1 },
                removed_by: MemberId::from_bytes([1; 16]),
            }),
            ..device(number)
        }
    }

    fn sheet(created_by: Option<u8>) -> RecoveryWrap {
        RecoveryWrap {
            sheet_id: SheetId::from_bytes([9; 16]),
            area_id: AreaId::from_bytes([8; 16]),
            key_version: 1,
            salt: [0; 32],
            nonce: [0; 24],
            wrapped_key: Vec::new(),
            proof_public_key: [0; 32],
            sealing_public_key: None,
            rotated_key: None,
            created_at: Timestamp { unix_millis: 0 },
            created_by: created_by.map(|number| DeviceId::from_bytes([number; 16])),
        }
    }

    #[test]
    fn a_sheet_counts_while_its_creator_is_active() {
        let devices = [device(1), device(2)];
        assert!(RecoverySheetRules::is_sheet_valid(
            &sheet(Some(2)),
            &devices
        ));
        let devices = [device(1), removed(2)];
        assert!(!RecoverySheetRules::is_sheet_valid(
            &sheet(Some(2)),
            &devices
        ));
    }

    #[test]
    fn a_sheet_of_an_unknown_device_does_not_count() {
        assert!(!RecoverySheetRules::is_sheet_valid(
            &sheet(Some(3)),
            &[device(1)]
        ));
        assert!(!RecoverySheetRules::is_sheet_valid(&sheet(Some(3)), &[]));
    }

    #[test]
    fn a_sheet_from_before_counts() {
        assert!(RecoverySheetRules::is_sheet_valid(
            &sheet(None),
            &[removed(1)]
        ));
    }

    #[test]
    fn only_a_valid_sheet_is_found() {
        let valid = sheet(Some(1));
        let invalid = sheet(Some(2));
        let devices = [device(1), removed(2)];
        assert_eq!(
            RecoverySheetRules::find_valid_sheet(Some(&valid), &devices),
            Some(&valid)
        );
        assert_eq!(
            RecoverySheetRules::find_valid_sheet(Some(&invalid), &devices),
            None
        );
        assert_eq!(RecoverySheetRules::find_valid_sheet(None, &devices), None);
    }

    fn household(recovery: Option<RecoveryWrap>, devices: Vec<Device>) -> Household {
        Household {
            household_id: mentalibra_core::household::HouseholdId::from_bytes([9; 16]),
            name: "Sample household".into(),
            founded_at: Timestamp { unix_millis: 0 },
            members: Vec::new(),
            devices,
            areas: Vec::new(),
            relay_urls: Vec::new(),
            recovery,
        }
    }

    #[test]
    fn a_new_sheet_is_advised_without_one_and_after_a_removal() {
        assert!(RecoverySheetRules::is_new_sheet_advised(&household(
            None,
            vec![device(1)]
        )));
        let made_at = |unix_millis| RecoveryWrap {
            created_at: Timestamp { unix_millis },
            ..sheet(Some(1))
        };
        let devices = vec![device(1), removed(2)];
        let removed_at = devices[1].removal.unwrap().removed_at.unix_millis;
        assert!(RecoverySheetRules::is_new_sheet_advised(&household(
            Some(made_at(removed_at)),
            devices.clone()
        )));
        assert!(!RecoverySheetRules::is_new_sheet_advised(&household(
            Some(made_at(removed_at + 1)),
            devices
        )));
        assert!(RecoverySheetRules::is_new_sheet_advised(&household(
            Some(made_at(removed_at + 1)),
            vec![removed(1)]
        )));
    }
}
