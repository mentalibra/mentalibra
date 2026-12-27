//! Creating what a device says about itself.

use crate::{
    household::{DeviceId, Timestamp},
    job::DeviceStatus,
};

/// Creates the status of this device.
#[derive(Debug)]
pub struct DeviceStatusFactory;

impl DeviceStatusFactory {
    pub const fn create(
        device_id: DeviceId,
        has_mains_power: bool,
        now: Timestamp,
    ) -> DeviceStatus {
        DeviceStatus {
            device_id,
            has_mains_power,
            seen_at: now,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::test_data::*;

    #[test]
    fn a_status_says_what_holds_now() {
        let created = DeviceStatusFactory::create(device(1), true, NOON);
        assert_eq!(created, status(1, true, NOON));
    }
}
