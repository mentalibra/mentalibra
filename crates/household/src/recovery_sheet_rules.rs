//! Decides whether the recovery sheet of the household still counts.

use mentalibra_core::household::{Device, RecoveryWrap};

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
}
