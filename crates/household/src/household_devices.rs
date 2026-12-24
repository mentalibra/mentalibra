//! Which devices belong to the household, and whose they are.

use mentalibra_core::{
    device_log::{DeviceAccess, DeviceState, HouseholdAccess},
    household::{Device, DeviceId, Household},
    household_document_mapper::HouseholdDocumentMapper,
};
use mentalibra_store::keys::KeyedArea;

use crate::{
    device_factory::DeviceFactory, dialog::DeviceSummary, session::OpenHousehold,
    waiting_request::WaitingJoin,
};

/// Lists, finds and adds the devices of a household.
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

    /// The household with the devices of the device log. Whatever the family
    /// area says about devices does not count.
    pub fn replace(mut household: Household, access: &HouseholdAccess) -> Household {
        let devices = access.devices.iter();
        household.devices = devices
            .map(|device| Device {
                name: choose_name(device, &household),
                ..Device::from(device)
            })
            .collect();
        household
    }

    /// Adds a device to the family area, with its member if that one is new.
    /// Returns the changed area and the device.
    pub fn add(open: OpenHousehold, waiting: &WaitingJoin) -> (KeyedArea, Device) {
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        let inviting_member = household
            .devices
            .iter()
            .find(|device| device.device_id == open.keyring.device_id)
            .expect("this device belongs to its household")
            .member_id;
        let (member, device) = DeviceFactory::create(waiting, inviting_member);
        let mut area = open.into_family_area();
        if let Some(member) = member {
            area.document = HouseholdDocumentMapper::write_member(area.document, &member);
        }
        area.document = HouseholdDocumentMapper::write_device(area.document, &device);
        (area, device)
    }

    /// The device, if it belongs to the household and nothing is held against
    /// it.
    pub fn find_active(access: &HouseholdAccess, device_id: DeviceId) -> Option<&DeviceAccess> {
        let mut devices = access.devices.iter();
        devices.find(|device| device.device_id == device_id && device.state == DeviceState::Active)
    }
}

/// The name in the device log. A device that joined with the recovery sheet
/// has its real name only in the family area.
fn choose_name(device: &DeviceAccess, household: &Household) -> String {
    let mut devices = household.devices.iter();
    devices
        .find(|known| known.device_id == device.device_id)
        .filter(|_| device.joined_with_sheet.is_some())
        .map_or_else(|| device.name.clone(), |known| known.name.clone())
}

#[cfg(test)]
mod tests {
    use mentalibra_core::household::{
        DevicePublicKeys, DeviceRemoval, HouseholdId, Member, MemberId, SheetId, SheetJoin,
        Timestamp,
    };

    use super::*;
    use crate::setup_interactors::test_data::access_of;

    const ALEX: MemberId = MemberId::from_bytes([1; 16]);
    const ROBIN: MemberId = MemberId::from_bytes([2; 16]);

    fn device(number: u8, member_id: MemberId, name: &str) -> Device {
        Device {
            device_id: DeviceId::from_bytes([number; 16]),
            member_id,
            removal: None,
            joined_with_sheet: None,
            name: name.into(),
            public_keys: DevicePublicKeys {
                endpoint: [number; 32],
                sealing: [number; 32],
            },
        }
    }

    fn removed(mut device: Device) -> Device {
        device.removal = Some(DeviceRemoval {
            removed_at: Timestamp { unix_millis: 7 },
            removed_by: ALEX,
        });
        device
    }

    fn with_sheet(mut device: Device) -> Device {
        device.joined_with_sheet = Some(SheetJoin {
            sheet_id: SheetId::from_bytes([8; 16]),
            joined_at: Timestamp { unix_millis: 5 },
        });
        device
    }

    /// What the family area says. Only Alex has a name there.
    fn household(devices: Vec<Device>) -> Household {
        Household {
            household_id: HouseholdId::from_bytes([9; 16]),
            name: "Sample household".into(),
            founded_at: Timestamp { unix_millis: 0 },
            members: vec![Member {
                member_id: ALEX,
                name: "Alex".into(),
            }],
            devices,
            areas: Vec::new(),
            relay_urls: Vec::new(),
            recovery: None,
        }
    }

    #[test]
    fn every_device_that_was_not_removed_is_listed_with_its_owner() {
        let phone = device(3, ALEX, "Phone");
        let tablet = with_sheet(device(4, ROBIN, "New device"));
        let lost = removed(device(5, ALEX, "Lost"));
        let mut access = access_of(&[phone.clone(), tablet.clone(), lost]);
        access.devices[1].added_by = Some(phone.device_id);
        access.devices[1].added_at = Timestamp { unix_millis: 5 };
        let listed = HouseholdDevices::list(&access, &household(Vec::new()), phone.device_id);
        let expected = |device: &Device, member_name: &str| DeviceSummary {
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
    fn the_device_log_replaces_what_the_family_area_says() {
        let phone = device(3, ALEX, "Phone");
        let tablet = with_sheet(device(4, ROBIN, "New device"));
        let lost = removed(device(5, ALEX, "Lost"));
        let mut lying = device(3, ROBIN, "Somebody else");
        lying.public_keys.sealing = [9; 32];
        let claimed = household(vec![
            lying,
            device(4, ROBIN, "Tablet"),
            device(5, ALEX, "Lost"),
            device(6, ROBIN, "Made up"),
        ]);
        let access = access_of(&[phone.clone(), tablet.clone(), lost.clone()]);
        let replaced = HouseholdDevices::replace(claimed.clone(), &access);
        let named = Device {
            name: "Tablet".into(),
            ..tablet
        };
        assert_eq!(
            replaced,
            Household {
                devices: vec![phone, named, lost],
                ..claimed
            }
        );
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
