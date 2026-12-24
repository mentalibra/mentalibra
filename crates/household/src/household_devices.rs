//! Which devices belong to the household, and whose they are.

use std::collections::BTreeSet;

use mentalibra_core::{
    device_log::{DeviceAccess, DeviceState, HouseholdAccess, LogChange},
    household::{DeviceId, Household},
};

use crate::{
    dialog::{DeviceSummary, DisputedRemovalSummary},
    session::KnownDevices,
};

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
        access
            .devices
            .iter()
            .filter(|device| device.state != DeviceState::Removed)
            .map(|device| summarize(device, household, this_device))
            .collect()
    }

    /// The devices that nobody removed, but that lost their place with the
    /// device that let them in.
    pub fn list_dropped(
        known: &KnownDevices,
        household: &Household,
        this_device: DeviceId,
    ) -> Vec<DeviceSummary> {
        let is_removal_rejected =
            |entry_id| known.decisions.decisions.get(entry_id) == Some(&false);
        let named: BTreeSet<DeviceId> = known
            .log
            .entries
            .iter()
            .filter(|(entry_id, _)| !is_removal_rejected(entry_id))
            .filter_map(|(_, entry)| match &entry.entry.change {
                LogChange::DevicesRemoved { device_ids } => Some(device_ids),
                _ => None,
            })
            .flatten()
            .copied()
            .collect();
        let mut dropped = known.access.devices.clone();
        dropped.retain(|device| {
            device.state == DeviceState::Removed && !named.contains(&device.device_id)
        });
        dropped
            .iter()
            .map(|device| summarize(device, household, this_device))
            .collect()
    }

    /// Every removal that contradicts another one, answered or not.
    pub fn list_disputed(
        access: &HouseholdAccess,
        household: &Household,
        this_device: DeviceId,
    ) -> Vec<DisputedRemovalSummary> {
        let find = |device_id: DeviceId| {
            let mut devices = access.devices.iter();
            devices
                .find(|device| device.device_id == device_id)
                .map(|device| summarize(device, household, this_device))
        };
        access
            .disputed
            .iter()
            .filter_map(|removal| {
                Some(DisputedRemovalSummary {
                    entry_id: removal.entry_id.to_string(),
                    removed_by: find(removal.removed_by_device)?,
                    removed_devices: removal
                        .removed_devices
                        .iter()
                        .filter_map(|device_id| find(*device_id))
                        .collect(),
                    counts: removal.counts,
                })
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

fn summarize(device: &DeviceAccess, household: &Household, this_device: DeviceId) -> DeviceSummary {
    let mut members = household.members.iter();
    let member = members.find(|member| member.member_id == device.member_id);
    DeviceSummary {
        device_id: device.device_id.to_string(),
        device_name: choose_name(device, household),
        member_id: device.member_id.to_string(),
        member_name: member.map_or_else(String::new, |member| member.name.clone()),
        is_this_device: device.device_id == this_device,
        added_by: device.added_by.map(|device_id| device_id.to_string()),
        added_at: device.added_at,
        joined_with_sheet_at: device.joined_with_sheet.map(|join| join.joined_at),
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
    use mentalibra_core::{
        device_log::{DeviceLog, Ownership, RemovalDecisions},
        device_log_merge::DeviceLogMerge,
        device_log_rules::DeviceLogRules,
        household::{HouseholdId, Member, MemberId, Timestamp},
    };
    use mentalibra_store::secret_provider::SecretProvider;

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

    fn known_by(log: DeviceLog, decisions: RemovalDecisions) -> KnownDevices {
        KnownDevices {
            access: DeviceLogRules::decide_access(&log, &decisions),
            log,
            decisions,
            is_saved: true,
        }
    }

    fn ids(devices: &[DeviceSummary]) -> Vec<&str> {
        let ids = devices.iter();
        ids.map(|device| device.device_id.as_str()).collect()
    }

    #[test]
    fn a_device_that_nobody_removed_is_told_apart_from_a_removed_one() {
        let (phone, log) = founding_log();
        let [tablet, laptop] = [(); 2].map(|()| SecretProvider::draw_device_secrets());
        let log = add_to_log(&log, &phone, &tablet, Ownership::NewPerson);
        // The tablet lets in the laptop, and the phone does not know yet.
        let removed = remove_from_log(&log, &phone, &[id_of(&tablet)]);
        let added = add_to_log(&log, &tablet, &laptop, Ownership::OwnDevice);
        let log = DeviceLogMerge::add(removed, added.entries.into_values());
        let known = known_by(log, RemovalDecisions::default());
        let household = household(Vec::new());
        let dropped = HouseholdDevices::list_dropped(&known, &household, id_of(&phone));
        assert_eq!(ids(&dropped), [id_of(&laptop).to_string()]);
        let left = HouseholdDevices::list(&known.access, &household, id_of(&phone));
        assert_eq!(ids(&left), [id_of(&phone).to_string()]);
    }

    #[test]
    fn a_disputed_removal_names_everybody_and_the_answer() {
        let (phone, log) = founding_log();
        let tablet = SecretProvider::draw_device_secrets();
        let log = add_to_log(&log, &phone, &tablet, Ownership::NewPerson);
        let one = remove_from_log(&log, &phone, &[id_of(&tablet)]);
        let two = remove_from_log(&log, &tablet, &[id_of(&phone)]);
        let log = DeviceLogMerge::add(one, two.entries.into_values());
        let known = known_by(log.clone(), RemovalDecisions::default());
        let household = household(Vec::new());
        let list = |known: &KnownDevices| {
            HouseholdDevices::list_disputed(&known.access, &household, id_of(&tablet))
        };
        let disputed = list(&known);
        assert_eq!(disputed.len(), 2);
        let by_phone = disputed
            .iter()
            .find(|removal| !removal.removed_by.is_this_device)
            .unwrap();
        assert_eq!(by_phone.removed_by.device_id, id_of(&phone).to_string());
        assert_eq!(ids(&by_phone.removed_devices), [id_of(&tablet).to_string()]);
        assert!(disputed.iter().all(|removal| removal.counts.is_none()));
        // Suspended is not gone.
        assert!(HouseholdDevices::list_dropped(&known, &household, id_of(&tablet)).is_empty());

        let entry_ids = known.access.disputed.iter().map(|removal| removal.entry_id);
        let decisions = entry_ids
            .map(|entry_id| (entry_id, entry_id.to_string() == by_phone.entry_id))
            .collect();
        let answered = known_by(log, RemovalDecisions { decisions });
        for removal in list(&answered) {
            let counts = removal.entry_id == by_phone.entry_id;
            assert_eq!(removal.counts, Some(counts));
        }
    }

    #[test]
    fn a_rejected_removal_does_not_hide_that_a_device_left_with_another_one() {
        let (phone, log) = founding_log();
        let [tablet, laptop, guest] = [(); 3].map(|()| SecretProvider::draw_device_secrets());
        let log = add_to_log(&log, &phone, &tablet, Ownership::NewPerson);
        let log = add_to_log(&log, &phone, &laptop, Ownership::NewPerson);
        let with_guest = add_to_log(&log, &tablet, &guest, Ownership::OwnDevice);
        // The laptop removes the guest. Tablet and laptop remove each other,
        // and the phone removes the tablet without knowing the guest.
        let one = remove_from_log(&with_guest, &laptop, &[id_of(&guest), id_of(&tablet)]);
        let two = remove_from_log(&with_guest, &tablet, &[id_of(&laptop)]);
        let three = remove_from_log(&log, &phone, &[id_of(&tablet)]);
        let log = DeviceLogMerge::add(one, two.entries.into_values());
        let log = DeviceLogMerge::add(log, three.entries.into_values());
        let open = known_by(log.clone(), RemovalDecisions::default());
        let decisions = open.access.disputed.iter();
        let decisions = decisions.map(|removal| (removal.entry_id, false)).collect();
        let known = known_by(log, RemovalDecisions { decisions });
        let household = household(Vec::new());
        let dropped = HouseholdDevices::list_dropped(&known, &household, id_of(&phone));
        assert_eq!(ids(&dropped), [id_of(&guest).to_string()]);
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
