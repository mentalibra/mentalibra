//! Decides who a former member may be today.

use mentalibra_core::{
    device_log::{DeviceState, HouseholdAccess},
    household::{Household, Member, MemberId},
    member_succession::{MemberHandoverStep, MemberSuccession},
};

/// Only the device log counts here: any device can write a succession into the
/// family area, but nobody can take away the devices of somebody else there.
#[derive(Debug)]
pub struct MemberSuccessionRules;

impl MemberSuccessionRules {
    /// The member, if every device they had is gone.
    pub fn find_absent(
        household: &Household,
        access: &HouseholdAccess,
        member_id: MemberId,
    ) -> Option<Member> {
        find_member(household, member_id).filter(|_| !has_device(access, member_id))
    }

    /// Whether the absent member may be `member_id` today, who has to be there
    /// with a device.
    pub fn check_merge(
        household: &Household,
        access: &HouseholdAccess,
        former: MemberId,
        member_id: MemberId,
    ) -> Option<MemberSuccession> {
        Self::find_absent(household, access, former)?;
        find_present(household, access, member_id)?;
        Some(MemberSuccession {
            former_member_id: former,
            member_id,
        })
    }

    /// The successions that count. Those of somebody who still has a device
    /// are left out, and so are those that lead to nobody.
    pub fn find_valid(
        successions: &[MemberSuccession],
        household: &Household,
        access: &HouseholdAccess,
    ) -> Vec<MemberHandoverStep> {
        let formers = successions
            .iter()
            .map(|succession| succession.former_member_id);
        formers
            .filter_map(|former| {
                let member = Self::find_present_member(successions, household, access, former)?;
                Some(MemberHandoverStep {
                    former_member_id: former,
                    member,
                })
            })
            .collect()
    }

    /// Who the former member is today. Whoever lost every device twice is
    /// found over both steps.
    pub fn find_present_member(
        successions: &[MemberSuccession],
        household: &Household,
        access: &HouseholdAccess,
        former: MemberId,
    ) -> Option<Member> {
        let mut current = former;
        // More steps than entries would be a circle.
        for _ in successions {
            if has_device(access, current) {
                return None;
            }
            let mut entries = successions.iter();
            current = entries
                .find(|entry| entry.former_member_id == current)?
                .member_id;
            if let Some(member) = find_present(household, access, current) {
                return Some(member);
            }
        }
        None
    }
}

fn find_member(household: &Household, member_id: MemberId) -> Option<Member> {
    let mut members = household.members.iter();
    members
        .find(|member| member.member_id == member_id)
        .cloned()
}

fn find_present(
    household: &Household,
    access: &HouseholdAccess,
    member_id: MemberId,
) -> Option<Member> {
    find_member(household, member_id).filter(|_| has_device(access, member_id))
}

/// A suspended device may still turn out to belong here.
fn has_device(access: &HouseholdAccess, member_id: MemberId) -> bool {
    let mut devices = access.devices.iter();
    devices.any(|device| device.member_id == member_id && device.state != DeviceState::Removed)
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        device_log::DeviceAccess,
        household::{HouseholdId, Timestamp},
    };

    use super::*;
    use crate::setup_interactors::test_data::{access_of, device_access, removed};

    type Rules = MemberSuccessionRules;

    fn id(number: u8) -> MemberId {
        MemberId::from_bytes([number; 16])
    }

    /// Members with these numbers.
    fn household(numbers: &[u8]) -> Household {
        let members = numbers.iter().map(|number| Member {
            member_id: id(*number),
            name: format!("Member {number}"),
        });
        Household {
            household_id: HouseholdId::from_bytes([1; 16]),
            name: "Sample household".into(),
            founded_at: Timestamp { unix_millis: 0 },
            members: members.collect(),
            areas: Vec::new(),
            device_names: Vec::new(),
            relay_urls: Vec::new(),
        }
    }

    fn device(number: u8) -> DeviceAccess {
        device_access(number, id(number), "Phone")
    }

    fn suspended(mut device: DeviceAccess) -> DeviceAccess {
        device.state = DeviceState::Suspended;
        device
    }

    fn succession(former: u8, member: u8) -> MemberSuccession {
        MemberSuccession {
            former_member_id: id(former),
            member_id: id(member),
        }
    }

    /// Pairs of the former and the present member.
    fn valid(entries: &[(u8, u8)], members: &[u8], devices: &[DeviceAccess]) -> Vec<(u8, u8)> {
        let entries: Vec<_> = entries.iter().map(|(a, b)| succession(*a, *b)).collect();
        let steps = Rules::find_valid(&entries, &household(members), &access_of(devices));
        let number = |member: MemberId| (0..=u8::MAX).find(|n| id(*n) == member).unwrap();
        let pairs = steps.iter();
        pairs
            .map(|step| (number(step.former_member_id), number(step.member.member_id)))
            .collect()
    }

    #[test]
    fn only_a_member_whose_devices_are_all_gone_is_absent() {
        let household = household(&[1, 2, 3, 4]);
        let access = access_of(&[
            device(1),
            suspended(device(2)),
            removed(device(3)),
            device_access(8, id(4), "Tablet"),
            removed(device(4)),
        ]);
        let is_absent = |number| Rules::find_absent(&household, &access, id(number)).is_some();
        assert_eq!(
            [1, 2, 3, 4, 5].map(is_absent),
            [false, false, true, false, false]
        );
        let found = Rules::find_absent(&household, &access, id(3)).unwrap();
        assert_eq!(found.name, "Member 3");
    }

    #[test]
    fn somebody_absent_merges_only_with_somebody_present() {
        let household = household(&[1, 2, 3, 4]);
        let access = access_of(&[device(1), device(2), removed(device(3)), device(5)]);
        let check =
            |former, member| Rules::check_merge(&household, &access, id(former), id(member));
        assert_eq!(check(3, 1), Some(succession(3, 1)));
        for (former, member) in [(2, 1), (3, 3), (3, 4), (3, 5), (5, 1), (6, 1)] {
            assert_eq!(check(former, member), None, "{former} as {member}");
        }
    }

    #[test]
    fn a_succession_leads_to_whoever_the_person_is_today() {
        let devices = [device(1), removed(device(2)), removed(device(3))];
        assert_eq!(valid(&[(3, 1)], &[1], &devices), [(3, 1)]);
        assert_eq!(valid(&[(2, 1), (3, 2)], &[1], &devices), [(2, 1), (3, 1)]);
    }

    /// Any device can write a succession into the family area.
    #[test]
    fn a_hostile_device_takes_nothing_from_anybody() {
        let devices = [device(1), device(2), removed(device(3)), removed(device(4))];
        let members = [1, 2, 3, 4];
        assert_eq!(
            valid(&[(2, 1)], &members, &devices),
            [],
            "still has a device"
        );
        assert_eq!(valid(&[(3, 4), (4, 3)], &members, &devices), [], "a circle");
        assert_eq!(valid(&[(3, 3)], &members, &devices), [], "nobody else");
        assert_eq!(valid(&[(3, 9)], &members, &devices), [], "unknown person");
        assert_eq!(valid(&[(3, 1)], &[2], &devices), [], "not in the household");
        let through = [(3, 2), (2, 1)];
        assert_eq!(
            valid(&through, &[1], &devices),
            [],
            "through somebody who is here"
        );
    }
}
