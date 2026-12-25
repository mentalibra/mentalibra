//! Who belongs to the household.

use std::cmp::Reverse;

use mentalibra_core::{
    device_log::{DeviceState, HouseholdAccess},
    household::{DeviceId, Household, MemberId},
};

use crate::dialog::{HouseholdMembersSummary, MemberSummary};

/// Lists the people of a household.
#[derive(Debug)]
pub struct HouseholdMembers;

impl HouseholdMembers {
    /// Who uses this device. `None` if the device log does not know it.
    pub fn find_own(access: &HouseholdAccess, this_device: DeviceId) -> Option<MemberId> {
        let mut devices = access.devices.iter();
        devices
            .find(|device| device.device_id == this_device)
            .map(|device| device.member_id)
    }

    /// First whoever uses this device, then the others by name.
    pub fn summarize(
        access: &HouseholdAccess,
        household: &Household,
        this_device: DeviceId,
    ) -> HouseholdMembersSummary {
        let own = Self::find_own(access, this_device);
        let mut members: Vec<_> = household
            .members
            .iter()
            .map(|member| MemberSummary {
                member_id: member.member_id.to_string(),
                name: member.name.clone(),
                is_me: Some(member.member_id) == own,
                device_count: count_devices(access, member.member_id),
            })
            .collect();
        members.sort_by_cached_key(|member| (Reverse(member.is_me), member.name.to_lowercase()));
        HouseholdMembersSummary {
            household_name: household.name.clone(),
            members,
        }
    }
}

fn count_devices(access: &HouseholdAccess, member_id: MemberId) -> usize {
    let devices = access.devices.iter();
    devices
        .filter(|device| device.member_id == member_id && device.state != DeviceState::Removed)
        .count()
}

#[cfg(test)]
mod tests {
    use mentalibra_core::household::{HouseholdId, Member, Timestamp};

    use super::*;
    use crate::setup_interactors::test_data::{access_of, device_access, removed};

    const ALEX: MemberId = MemberId::from_bytes([1; 16]);
    const ROBIN: MemberId = MemberId::from_bytes([2; 16]);
    const KIM: MemberId = MemberId::from_bytes([3; 16]);

    fn household(members: &[(MemberId, &str)]) -> Household {
        let members = members.iter().map(|(member_id, name)| Member {
            member_id: *member_id,
            name: (*name).into(),
        });
        Household {
            household_id: HouseholdId::from_bytes([9; 16]),
            name: "Sample household".into(),
            founded_at: Timestamp { unix_millis: 0 },
            members: members.collect(),
            device_names: Vec::new(),
            areas: Vec::new(),
            relay_urls: Vec::new(),
        }
    }

    fn device(number: u8) -> DeviceId {
        DeviceId::from_bytes([number; 16])
    }

    #[test]
    fn whoever_uses_this_device_comes_first_and_the_others_by_name() {
        let access = access_of(&[
            device_access(11, ALEX, "Phone"),
            device_access(12, ROBIN, "Phone"),
            device_access(13, ROBIN, "Tablet"),
            removed(device_access(14, ROBIN, "Lost")),
        ]);
        let household = household(&[(ALEX, "Alex"), (KIM, "kim"), (ROBIN, "Robin")]);
        let member = |member_id: MemberId, name: &str, is_me, device_count| MemberSummary {
            member_id: member_id.to_string(),
            name: name.into(),
            is_me,
            device_count,
        };
        assert_eq!(
            HouseholdMembers::summarize(&access, &household, device(12)),
            HouseholdMembersSummary {
                household_name: "Sample household".into(),
                members: vec![
                    member(ROBIN, "Robin", true, 2),
                    member(ALEX, "Alex", false, 1),
                    member(KIM, "kim", false, 0),
                ],
            }
        );
    }

    #[test]
    fn a_device_missing_from_the_log_belongs_to_nobody() {
        let access = access_of(&[device_access(11, ALEX, "Phone")]);
        assert_eq!(HouseholdMembers::find_own(&access, device(11)), Some(ALEX));
        assert_eq!(HouseholdMembers::find_own(&access, device(12)), None);
        let summary =
            HouseholdMembers::summarize(&access, &household(&[(ALEX, "Alex")]), device(12));
        assert!(!summary.members[0].is_me);
    }
}
