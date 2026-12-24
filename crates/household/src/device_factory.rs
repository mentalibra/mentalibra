//! Creates the entry of a device that joins the household.

use mentalibra_core::{
    household::{Device, Member, MemberId, RecoveryRequest, SheetId, SheetJoin},
    log_identifiers::LogIdentifiers,
};

use crate::{household_invitation_rules::HouseholdInvitationPurpose, waiting_request::WaitingJoin};

#[derive(Debug)]
pub struct DeviceFactory;

impl DeviceFactory {
    /// The new device and, if somebody new joins, the new member.
    ///
    /// `inviting_member` uses the device that invited.
    pub fn create(waiting: &WaitingJoin, inviting_member: MemberId) -> (Option<Member>, Device) {
        let endpoint_key = &waiting.request.public_keys.endpoint;
        let member = match &waiting.purpose {
            HouseholdInvitationPurpose::OwnDevice => None,
            HouseholdInvitationPurpose::NewPerson { name } => Some(Member {
                member_id: LogIdentifiers::member_id(endpoint_key),
                name: name.clone(),
            }),
        };
        let device = Device {
            device_id: LogIdentifiers::device_id(endpoint_key),
            member_id: member
                .as_ref()
                .map_or(inviting_member, |member| member.member_id),
            removal: None,
            joined_with_sheet: None,
            name: waiting.request.device_name.clone(),
            public_keys: waiting.request.public_keys,
        };
        (member, device)
    }

    /// A device that joins with the recovery sheet always belongs to a new
    /// person. Its identifiers follow from its endpoint key, and the time
    /// comes from its request, so every device that lets it in writes the
    /// same entry.
    pub fn create_recovered(request: &RecoveryRequest, sheet_id: SheetId) -> (Member, Device) {
        let endpoint_key = &request.public_keys.endpoint;
        let member_id = LogIdentifiers::member_id(endpoint_key);
        let member = Member {
            member_id,
            name: request.person_name.trim().to_owned(),
        };
        let device = Device {
            device_id: LogIdentifiers::device_id(endpoint_key),
            member_id,
            name: request.device_name.trim().to_owned(),
            public_keys: request.public_keys,
            removal: None,
            joined_with_sheet: Some(SheetJoin {
                sheet_id,
                joined_at: request.requested_at,
            }),
        };
        (member, device)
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
        let sheet_id = SheetId::from_bytes([3; 16]);
        let (member, device) = DeviceFactory::create_recovered(&request(1), sheet_id);
        let member_id = LogIdentifiers::member_id(&[1; 32]);
        let device_id = LogIdentifiers::device_id(&[1; 32]);
        assert_eq!(
            member,
            Member {
                member_id,
                name: "Alex".into(),
            }
        );
        assert_eq!(
            device,
            Device {
                device_id,
                member_id,
                name: "Phone".into(),
                public_keys: request(1).public_keys,
                removal: None,
                joined_with_sheet: Some(SheetJoin {
                    sheet_id,
                    joined_at: Timestamp { unix_millis: 5 },
                }),
            }
        );
    }

    #[test]
    fn the_same_request_gives_the_same_entry_and_another_key_another() {
        let sheet_id = SheetId::from_bytes([3; 16]);
        let one = DeviceFactory::create_recovered(&request(1), sheet_id);
        assert_eq!(DeviceFactory::create_recovered(&request(1), sheet_id), one);
        let other = DeviceFactory::create_recovered(&request(4), sheet_id);
        assert_ne!(other.0.member_id, one.0.member_id);
        assert_ne!(other.1.device_id, one.1.device_id);
    }
}
