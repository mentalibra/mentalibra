//! Turns a waiting request into what the page asks about.

use crate::{
    dialog::JoinRequestSummary, household_invitation_rules::HouseholdInvitationPurpose,
    open_household_invitations::WaitingJoin,
};

impl From<&WaitingJoin> for JoinRequestSummary {
    fn from(waiting: &WaitingJoin) -> Self {
        Self {
            request_id: waiting.request_id,
            device_name: waiting.request.device_name.clone(),
            person_name: match &waiting.purpose {
                HouseholdInvitationPurpose::OwnDevice => None,
                HouseholdInvitationPurpose::NewPerson { name } => Some(name.clone()),
            },
        }
    }
}
