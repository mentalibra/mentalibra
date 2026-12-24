//! Turns a device of the device log into one of the household.

use crate::{device_log::DeviceAccess, household::Device};

impl From<&DeviceAccess> for Device {
    fn from(access: &DeviceAccess) -> Self {
        Self {
            device_id: access.device_id,
            member_id: access.member_id,
            removal: access.removal,
            joined_with_sheet: access.joined_with_sheet,
            name: access.name.clone(),
            public_keys: access.public_keys,
        }
    }
}
