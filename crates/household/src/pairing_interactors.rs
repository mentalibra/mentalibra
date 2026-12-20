//! What the pairing pages can do.

use mentalibra_core::household_document_mapper::HouseholdDocumentMapper;

use crate::{
    dialog::{DeviceSummary, ShareableHouseholdInvitation},
    household_devices::HouseholdDevices,
    household_invitation_rules::HouseholdInvitationRules,
    household_invitations::HouseholdInvitations,
    open_household_invitations::OpenHouseholdInvitations,
    session::Session,
};

/// The interactions of the pairing pages.
#[derive(Debug)]
pub struct PairingInteractors {
    household_invitations: HouseholdInvitations,
    session: Session,
}

impl PairingInteractors {
    pub const fn new(
        open_household_invitations: OpenHouseholdInvitations,
        session: Session,
    ) -> Self {
        Self {
            household_invitations: HouseholdInvitations::new(open_household_invitations),
            session,
        }
    }

    /// Every device of the household and whose it is.
    ///
    /// # Panics
    /// If the household is not open.
    pub fn show_devices(&self) -> Vec<DeviceSummary> {
        let open = self.session.read_open_household();
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        HouseholdDevices::list(&household, open.keyring.device_id)
    }

    /// Invites another device of the member who uses this one.
    pub fn invite_own_device(&self) -> ShareableHouseholdInvitation {
        let purpose = HouseholdInvitationRules::plan_own_device();
        self.household_invitations.create(purpose)
    }

    /// Invites somebody who is not in the household yet.
    pub fn invite_person(&self, name: &str) -> ShareableHouseholdInvitation {
        let purpose = HouseholdInvitationRules::plan_new_person(name);
        self.household_invitations.create(purpose)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        clock_provider::ClockProvider,
        household_invitation_codec::HouseholdInvitationCodec,
        household_invitation_rules::{Expired, HouseholdInvitationPurpose},
        qr_code::QrCode,
        setup_interactors::test_data::{PIN, TestDevice, draft},
    };

    #[test]
    fn founded_household_shows_its_one_device_as_this_one() {
        let device = TestDevice::new();
        let session = Session::default();
        device
            .launch_app(&session)
            .create_household(&draft(), PIN)
            .unwrap();
        let shown =
            PairingInteractors::new(OpenHouseholdInvitations::default(), session).show_devices();
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].device_name, draft().device_name);
        assert_eq!(shown[0].member_name, draft().member_name);
        assert!(shown[0].is_this_device);
    }

    #[test]
    fn shown_code_opens_the_remembered_invitation() {
        let open = OpenHouseholdInvitations::default();
        let page = PairingInteractors::new(open.clone(), Session::default());
        let person = HouseholdInvitationPurpose::NewPerson {
            name: "Robin".into(),
        };
        let invite = |name: Option<&str>| match name {
            Some(name) => page.invite_person(name),
            None => page.invite_own_device(),
        };
        for (name, purpose) in [
            (None, HouseholdInvitationPurpose::OwnDevice),
            (Some(" Robin "), person),
        ] {
            let shown = invite(name);
            let remembered = open.read_open_invitation().unwrap();
            assert_eq!(remembered.purpose, purpose);
            let typed = HouseholdInvitationCodec::decode_invitation_code(&shown.invitation_code);
            assert_eq!(typed, Ok(remembered.secret));
            assert_eq!(shown.qr_image, QrCode::render(&shown.invitation_code));
        }
    }

    #[test]
    fn invitation_expires_when_the_page_says_so() {
        let open = OpenHouseholdInvitations::default();
        let shown = PairingInteractors::new(open.clone(), Session::default()).invite_own_device();
        let invitation = open.read_open_invitation().unwrap();
        assert_eq!(invitation.expires_at, shown.expires_at);
        let now = ClockProvider::read_clock();
        assert!(HouseholdInvitationRules::check_invitation(&invitation, now).is_ok());
        assert_eq!(
            HouseholdInvitationRules::check_invitation(&invitation, shown.expires_at),
            Err(Expired)
        );
    }
}
