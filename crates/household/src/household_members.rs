//! Who belongs to the household.

use std::{cmp::Reverse, collections::BTreeSet};

use mentalibra_core::{
    device_log::{DeviceState, HouseholdAccess},
    household::{DeviceId, Household, MemberId},
    membership::Membership,
    person::CaredForPerson,
};

use crate::dialog::{CaredForPersonSummary, HouseholdMembersSummary, MemberSummary, PersonName};

/// Lists the people of a household: first whoever uses this device, then the
/// other members and the cared-for persons, each by name.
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

    /// Who belongs to the household, by the devices. The names in the family
    /// area do not count: any member can change them.
    ///
    /// `None` if the device log does not know this device.
    pub fn find_membership(access: &HouseholdAccess, this_device: DeviceId) -> Option<Membership> {
        let list_with = |states: &[DeviceState]| -> BTreeSet<MemberId> {
            let devices = access.devices.iter();
            let devices = devices.filter(|device| states.contains(&device.state));
            devices.map(|device| device.member_id).collect()
        };
        Some(Membership {
            me: Self::find_own(access, this_device)?,
            member_ids: list_with(&[DeviceState::Active, DeviceState::Suspended]),
            reachable_ids: list_with(&[DeviceState::Active]),
        })
    }

    /// Everybody by name. Whoever is both counts as a member.
    pub fn list(
        access: &HouseholdAccess,
        household: &Household,
        persons: &[CaredForPerson],
        this_device: DeviceId,
    ) -> Vec<PersonName> {
        let summary = Self::summarize(access, household, persons, this_device);
        let members = summary.members.into_iter().map(|member| PersonName {
            person_id: member.member_id,
            name: member.name,
            is_member: true,
            is_me: member.is_me,
        });
        let persons = summary.cared_for_persons.into_iter();
        let persons = persons.map(|person| PersonName {
            person_id: person.person_id,
            name: person.name,
            is_member: false,
            is_me: false,
        });
        members.chain(persons).collect()
    }

    /// The same as the household page shows it.
    pub fn summarize(
        access: &HouseholdAccess,
        household: &Household,
        persons: &[CaredForPerson],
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
        let is_member = |person: &&CaredForPerson| {
            let mut members = household.members.iter();
            members.any(|member| member.member_id == person.person_id)
        };
        let mut cared_for_persons: Vec<_> = persons
            .iter()
            .filter(|person| !is_member(person))
            .map(CaredForPersonSummary::from)
            .collect();
        cared_for_persons.sort_by_cached_key(|person| person.name.to_lowercase());
        HouseholdMembersSummary {
            household_name: household.name.clone(),
            members,
            cared_for_persons,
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
    use mentalibra_core::{
        device_log::DeviceAccess,
        household::{HouseholdId, Member, Timestamp},
    };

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
            HouseholdMembers::summarize(&access, &household, &[], device(12)),
            HouseholdMembersSummary {
                household_name: "Sample household".into(),
                members: vec![
                    member(ROBIN, "Robin", true, 2),
                    member(ALEX, "Alex", false, 1),
                    member(KIM, "kim", false, 0),
                ],
                cared_for_persons: Vec::new(),
            }
        );
    }

    #[test]
    fn a_member_has_a_device_that_was_not_removed() {
        let suspended = |device| DeviceAccess {
            state: DeviceState::Suspended,
            ..device
        };
        let access = access_of(&[
            device_access(11, ALEX, "Phone"),
            suspended(device_access(12, ROBIN, "Phone")),
            removed(device_access(13, ALEX, "Tablet")),
            removed(device_access(14, KIM, "Lost")),
        ]);
        let expected = Membership {
            me: ALEX,
            member_ids: BTreeSet::from([ALEX, ROBIN]),
            reachable_ids: BTreeSet::from([ALEX]),
        };
        let find = |number| HouseholdMembers::find_membership(&access, device(number));
        assert_eq!(find(11), Some(expected));
        assert_eq!(find(15), None);
    }

    #[test]
    fn a_device_missing_from_the_log_belongs_to_nobody() {
        let access = access_of(&[device_access(11, ALEX, "Phone")]);
        assert_eq!(HouseholdMembers::find_own(&access, device(11)), Some(ALEX));
        assert_eq!(HouseholdMembers::find_own(&access, device(12)), None);
        let summary =
            HouseholdMembers::summarize(&access, &household(&[(ALEX, "Alex")]), &[], device(12));
        assert!(!summary.members[0].is_me);
    }

    fn person(person_id: MemberId, name: &str) -> CaredForPerson {
        CaredForPerson {
            person_id,
            name: name.into(),
            birth_date: None,
        }
    }

    #[test]
    fn cared_for_persons_follow_the_members_by_name() {
        let access = access_of(&[device_access(11, ALEX, "Phone")]);
        let mia = person(MemberId::from_bytes([4; 16]), "mia");
        let jonas = person(MemberId::from_bytes([5; 16]), "Jonas");
        let household = household(&[(ROBIN, "Robin"), (ALEX, "Alex")]);
        let listed = HouseholdMembers::list(&access, &household, &[mia, jonas], device(11));
        let names: Vec<_> = listed.iter().map(|person| person.name.as_str()).collect();
        assert_eq!(names, ["Alex", "Robin", "Jonas", "mia"]);
    }

    #[test]
    fn a_child_that_became_a_member_is_listed_once_as_a_member() {
        let access = access_of(&[device_access(11, ALEX, "Phone")]);
        let household = household(&[(ALEX, "Alex"), (KIM, "Kim")]);
        let persons = [person(KIM, "Kim as a child"), person(ROBIN, "Robin")];
        let summary = HouseholdMembers::summarize(&access, &household, &persons, device(11));
        assert_eq!(
            summary.cared_for_persons,
            [CaredForPersonSummary::from(&persons[1])]
        );
        let listed = HouseholdMembers::list(&access, &household, &persons, device(11));
        let shown: Vec<_> = listed
            .iter()
            .map(|person| (person.name.as_str(), person.is_member))
            .collect();
        assert_eq!(shown, [("Alex", true), ("Kim", true), ("Robin", false)]);
    }
}
