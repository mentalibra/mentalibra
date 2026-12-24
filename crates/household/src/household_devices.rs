//! Which devices belong to the household, and whose they are.

use mentalibra_core::{
    device_log::{DeviceAccess, DeviceState, HouseholdAccess},
    household::{DeviceId, Household},
};

use crate::dialog::DeviceSummary;

/// Lists and finds the devices of a household.
#[derive(Debug)]
pub struct HouseholdDevices;

impl HouseholdDevices {
    /// Every device that was not removed, as the device log knows it. A device
    /// whose member is missing from the family area shows an empty member name.
    pub fn list(
        access: &HouseholdAccess,
        household: &Household,
        this_device: DeviceId,
    ) -> Vec<DeviceSummary> {
        let find_member = |device: &DeviceAccess| {
            let mut members = household.members.iter();
            members
                .find(|member| member.member_id == device.member_id)
                .map(|member| member.name.clone())
        };
        access
            .devices
            .iter()
            .filter(|device| device.state != DeviceState::Removed)
            .map(|device| DeviceSummary {
                device_id: device.device_id.to_string(),
                device_name: choose_name(device, household),
                member_id: device.member_id.to_string(),
                member_name: find_member(device).unwrap_or_default(),
                is_this_device: device.device_id == this_device,
                added_by: device.added_by.map(|device_id| device_id.to_string()),
                added_at: device.added_at,
                joined_with_sheet_at: device.joined_with_sheet.map(|join| join.joined_at),
            })
            .collect()
    }

    /// The name to show for a device, if the household ever had it.
    pub fn find_name(
        access: &HouseholdAccess,
        household: &Household,
        device_id: DeviceId,
    ) -> Option<String> {
        let mut devices = access.devices.iter();
        devices
            .find(|device| device.device_id == device_id)
            .map(|device| choose_name(device, household))
    }

    /// The device, if it belongs to the household and nothing is held against
    /// it.
    pub fn find_active(access: &HouseholdAccess, device_id: DeviceId) -> Option<&DeviceAccess> {
        let mut devices = access.devices.iter();
        devices.find(|device| device.device_id == device_id && device.state == DeviceState::Active)
    }
}

/// The name in the device log. A device that joined with the recovery sheet
/// chose its real name later, in the family area.
fn choose_name(device: &DeviceAccess, household: &Household) -> String {
    let mut names = household.device_names.iter();
    names
        .find(|(device_id, _)| *device_id == device.device_id)
        .filter(|_| device.joined_with_sheet.is_some())
        .map_or_else(|| device.name.clone(), |(_, name)| name.clone())
}

#[cfg(test)]
mod tests {
    use mentalibra_core::household::{HouseholdId, Member, MemberId, Timestamp};

    use super::*;
    use crate::setup_interactors::test_data::*;

    const ALEX: MemberId = MemberId::from_bytes([1; 16]);
    const ROBIN: MemberId = MemberId::from_bytes([2; 16]);

    fn device(number: u8, member_id: MemberId, name: &str) -> DeviceAccess {
        device_access(number, member_id, name)
    }

    /// What the family area says. Only Alex has a name there.
    fn household(device_names: Vec<(DeviceId, String)>) -> Household {
        Household {
            household_id: HouseholdId::from_bytes([9; 16]),
            name: "Sample household".into(),
            founded_at: Timestamp { unix_millis: 0 },
            members: vec![Member {
                member_id: ALEX,
                name: "Alex".into(),
            }],
            device_names,
            areas: Vec::new(),
            relay_urls: Vec::new(),
        }
    }

    #[test]
    fn every_device_that_was_not_removed_is_listed_with_its_owner() {
        let phone = device(3, ALEX, "Phone");
        let tablet = joined_with_sheet(device(4, ROBIN, "New device"));
        let lost = removed(device(5, ALEX, "Lost"));
        let mut access = access_of(&[phone.clone(), tablet.clone(), lost]);
        access.devices[1].added_by = Some(phone.device_id);
        access.devices[1].added_at = Timestamp { unix_millis: 5 };
        let listed = HouseholdDevices::list(&access, &household(Vec::new()), phone.device_id);
        let expected = |device: &DeviceAccess, member_name: &str| DeviceSummary {
            device_id: device.device_id.to_string(),
            device_name: device.name.clone(),
            member_id: device.member_id.to_string(),
            member_name: member_name.into(),
            is_this_device: false,
            added_by: None,
            added_at: Timestamp { unix_millis: 0 },
            joined_with_sheet_at: None,
        };
        assert_eq!(
            listed,
            [
                DeviceSummary {
                    is_this_device: true,
                    ..expected(&phone, "Alex")
                },
                DeviceSummary {
                    added_by: Some(phone.device_id.to_string()),
                    added_at: Timestamp { unix_millis: 5 },
                    joined_with_sheet_at: Some(Timestamp { unix_millis: 5 }),
                    // Nobody by that name is in the family area.
                    ..expected(&tablet, "")
                },
            ]
        );
    }

    #[test]
    fn a_device_that_waits_for_an_answer_is_listed_but_not_active() {
        let mut access = access_of(&[device(3, ALEX, "Phone")]);
        access.devices[0].state = DeviceState::Suspended;
        let phone = access.devices[0].device_id;
        let household = household(Vec::new());
        assert_eq!(HouseholdDevices::list(&access, &household, phone).len(), 1);
        assert_eq!(HouseholdDevices::find_active(&access, phone), None);
    }

    #[test]
    fn only_a_device_that_joined_with_the_sheet_names_itself() {
        let phone = device(3, ALEX, "Phone");
        let tablet = joined_with_sheet(device(4, ROBIN, "New device"));
        let lost = removed(device(5, ALEX, "Lost"));
        let names = [3, 4, 6].map(|number| (DeviceId::from_bytes([number; 16]), "Mine".into()));
        let household = household(names.to_vec());
        let find = |access: &HouseholdAccess, number| {
            HouseholdDevices::find_name(access, &household, DeviceId::from_bytes([number; 16]))
        };
        let access = access_of(&[phone, tablet, lost]);
        assert_eq!(find(&access, 3), Some("Phone".into()));
        assert_eq!(find(&access, 4), Some("Mine".into()));
        assert_eq!(find(&access, 5), Some("Lost".into()));
        assert_eq!(find(&access, 6), None, "never in the household");
        let listed = HouseholdDevices::list(&access, &household, DeviceId::from_bytes([3; 16]));
        let names: Vec<_> = listed.iter().map(|device| &device.device_name).collect();
        assert_eq!(names, ["Phone", "Mine"]);
    }

    #[test]
    fn only_active_devices_of_the_device_log_are_found() {
        let phone = device(3, ALEX, "Phone");
        let lost = removed(device(5, ALEX, "Lost"));
        let access = access_of(&[phone.clone(), lost.clone()]);
        let found = HouseholdDevices::find_active(&access, phone.device_id);
        assert_eq!(found, Some(&access.devices[0]));
        assert_eq!(HouseholdDevices::find_active(&access, lost.device_id), None);
        let unknown = DeviceId::from_bytes([6; 16]);
        assert_eq!(HouseholdDevices::find_active(&access, unknown), None);
    }
}
