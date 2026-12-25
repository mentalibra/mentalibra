//! Which devices belong to the household, and whose they are.

use mentalibra_core::{
    household::{Device, DeviceId, DeviceRemoval, Household, JoiningIds, Timestamp},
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
    /// In the order the household knows them. A device whose member is
    /// missing, which should not happen, shows an empty member name.
    pub fn list(household: &Household, this_device: DeviceId) -> Vec<DeviceSummary> {
        household
            .devices
            .iter()
            .filter(|device| device.removal.is_none())
            .map(|device| DeviceSummary {
                device_id: device.device_id.to_string(),
                device_name: device.name.clone(),
                member_name: household
                    .members
                    .iter()
                    .find(|member| member.member_id == device.member_id)
                    .map(|member| member.name.clone())
                    .unwrap_or_default(),
                is_this_device: device.device_id == this_device,
                joined_with_sheet_at: device.joined_with_sheet.map(|join| join.joined_at),
            })
            .collect()
    }

    /// Adds a device to the family area, with its member if that one is new.
    /// Returns the changed area and the device.
    pub fn add(
        open: OpenHousehold,
        waiting: &WaitingJoin,
        ids: &JoiningIds,
    ) -> (KeyedArea, Device) {
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        let inviting_member = household
            .devices
            .iter()
            .find(|device| device.device_id == open.keyring.device_id)
            .expect("this device belongs to its household")
            .member_id;
        let (member, device) = DeviceFactory::create(waiting, ids, inviting_member);
        let mut area = open.into_family_area();
        if let Some(member) = member {
            area.document = HouseholdDocumentMapper::write_member(area.document, &member);
        }
        area.document = HouseholdDocumentMapper::write_device(area.document, &device);
        (area, device)
    }

    /// Marks another active device as removed by the current device's member.
    pub fn remove(
        household: &Household,
        this_device: DeviceId,
        target: DeviceId,
        now: Timestamp,
    ) -> Option<Device> {
        if this_device == target {
            return None;
        }
        let mut active = household
            .devices
            .iter()
            .filter(|device| device.removal.is_none());
        let this = active
            .clone()
            .find(|device| device.device_id == this_device)?;
        let mut removed = active.find(|device| device.device_id == target)?.clone();
        removed.removal = Some(DeviceRemoval {
            removed_at: now,
            removed_by: this.member_id,
        });
        Some(removed)
    }

    /// Whether the device belongs to the household and was not removed.
    pub fn is_active(household: &Household, device_id: DeviceId) -> bool {
        household
            .devices
            .iter()
            .any(|device| device.device_id == device_id && device.removal.is_none())
    }

    /// The device that proved this endpoint key. Only such devices may
    /// connect; anybody else is a stranger.
    pub fn find<'a>(household: &'a Household, endpoint_key: &[u8; 32]) -> Option<&'a Device> {
        household
            .devices
            .iter()
            .find(|device| device.removal.is_none() && device.public_keys.endpoint == *endpoint_key)
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::household::{DevicePublicKeys, HouseholdId, Member, MemberId, Timestamp};

    use super::*;

    fn member(number: u8, name: &str) -> Member {
        Member {
            member_id: MemberId::from_bytes([number; 16]),
            name: name.into(),
        }
    }

    fn device(number: u8, owner: &Member, name: &str) -> Device {
        Device {
            device_id: DeviceId::from_bytes([number; 16]),
            member_id: owner.member_id,
            removal: None,
            joined_with_sheet: None,
            name: name.into(),
            public_keys: DevicePublicKeys {
                endpoint: [number; 32],
                sealing: [number; 32],
            },
        }
    }

    fn household(members: Vec<Member>, devices: Vec<Device>) -> Household {
        Household {
            household_id: HouseholdId::from_bytes([9; 16]),
            name: "Sample household".into(),
            founded_at: Timestamp {
                unix_millis: 1_800_000_000_000,
            },
            members,
            devices,
            areas: Vec::new(),
            relay_urls: Vec::new(),
            recovery: None,
        }
    }

    fn summary(device: &Device, member_name: &str, is_this_device: bool) -> DeviceSummary {
        DeviceSummary {
            device_id: device.device_id.to_string(),
            device_name: device.name.clone(),
            member_name: member_name.into(),
            is_this_device,
            joined_with_sheet_at: device.joined_with_sheet.map(|join| join.joined_at),
        }
    }

    #[test]
    fn household_without_devices_lists_nothing() {
        let alex = member(1, "Alex");
        let listed = HouseholdDevices::list(
            &household(vec![alex], Vec::new()),
            DeviceId::from_bytes([1; 16]),
        );
        assert_eq!(listed, []);
    }

    #[test]
    fn device_of_an_unknown_member_shows_no_name() {
        let alex = member(1, "Alex");
        let stranger = member(2, "Not in the household");
        let phone = device(3, &stranger, "Phone");
        let listed =
            HouseholdDevices::list(&household(vec![alex], vec![phone.clone()]), phone.device_id);
        assert_eq!(listed, [summary(&phone, "", true)]);
    }

    #[test]
    fn only_devices_of_the_household_are_found() {
        let alex = member(1, "Alex");
        let (phone, laptop) = (device(3, &alex, "Phone"), device(4, &alex, "Laptop"));
        let all = household(vec![alex], vec![phone, laptop.clone()]);
        assert_eq!(HouseholdDevices::find(&all, &[4; 32]), Some(&laptop));
        assert_eq!(HouseholdDevices::find(&all, &[5; 32]), None);
    }

    #[test]
    fn every_device_with_its_owner_and_this_one_marked() {
        let alex = member(1, "Alex");
        let robin = member(2, "Robin");
        let phone = device(3, &alex, "Alex phone");
        let laptop = device(4, &alex, "Laptop");
        let tablet = device(5, &robin, "Robin tablet");
        let all = household(
            vec![alex, robin],
            vec![phone.clone(), laptop.clone(), tablet.clone()],
        );
        assert_eq!(
            HouseholdDevices::list(&all, laptop.device_id),
            [
                summary(&phone, "Alex", false),
                summary(&laptop, "Alex", true),
                summary(&tablet, "Robin", false),
            ]
        );
    }
}
