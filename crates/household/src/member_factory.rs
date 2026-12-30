//! Creates the person who joins the household with a new device.

use mentalibra_core::{
    household::{Member, RecoveryRequest},
    log_identifiers::LogIdentifiers,
};

use crate::{
    household_invitation_rules::HouseholdInvitationPurpose, open_household_invitations::WaitingJoin,
};

#[derive(Debug)]
pub struct MemberFactory;

impl MemberFactory {
    /// `None` if the device belongs to the person who invited it.
    pub fn create(waiting: &WaitingJoin) -> Option<Member> {
        let name = match &waiting.purpose {
            HouseholdInvitationPurpose::OwnDevice => return None,
            HouseholdInvitationPurpose::NewPerson { name } => name,
            HouseholdInvitationPurpose::FormerMember(former) => &former.name,
        };
        Some(Member {
            member_id: LogIdentifiers::member_id(&waiting.request.public_keys.endpoint),
            name: name.clone(),
        })
    }

    /// A device that joins with the recovery sheet always belongs to a new
    /// person. Every device that lets it in writes the same entry.
    pub fn create_recovered(request: &RecoveryRequest) -> Member {
        Member {
            member_id: LogIdentifiers::member_id(&request.public_keys.endpoint),
            name: request.person_name.trim().to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::household::{DevicePublicKeys, Timestamp};

    use super::*;

    fn request(endpoint: u8) -> RecoveryRequest {
        RecoveryRequest {
            person_name: " Alex ".into(),
            device_name: " Phone ".into(),
            public_keys: DevicePublicKeys {
                endpoint: [endpoint; 32],
                sealing: [2; 32],
            },
            requested_at: Timestamp { unix_millis: 5 },
            consent: [0; 64],
            signature: [0; 64],
        }
    }

    #[test]
    fn a_recovered_device_belongs_to_a_new_person() {
        let member = MemberFactory::create_recovered(&request(1));
        let expected = Member {
            member_id: LogIdentifiers::member_id(&[1; 32]),
            name: "Alex".into(),
        };
        assert_eq!(member, expected);
        assert_eq!(MemberFactory::create_recovered(&request(1)), expected);
        let other = MemberFactory::create_recovered(&request(4));
        assert_ne!(other.member_id, expected.member_id);
    }
}
