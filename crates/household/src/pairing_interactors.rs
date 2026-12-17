//! What the pairing pages can do.

use mentalibra_core::household_document_mapper::HouseholdDocumentMapper;

use crate::{
    device_lister::DeviceLister,
    dialog::{DeviceSummary, ShareableInvitation},
    invitation_issuer::InvitationIssuer,
    invitation_rules::InvitationRules,
    open_invitations::OpenInvitations,
    session::Session,
};

/// The interactions of the pairing pages.
#[derive(Debug)]
pub struct PairingInteractors {
    issuer: InvitationIssuer,
    session: Session,
}

impl PairingInteractors {
    pub const fn new(open_invitations: OpenInvitations, session: Session) -> Self {
        Self {
            issuer: InvitationIssuer::new(open_invitations),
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
        DeviceLister::list_devices(&household, open.keyring.device_id)
    }

    /// Invites another device of the member who uses this one.
    pub fn invite_own_device(&self) -> ShareableInvitation {
        let purpose = InvitationRules::plan_own_device();
        self.issuer.issue_invitation(purpose)
    }

    /// Invites somebody who is not in the household yet.
    pub fn invite_person(&self, name: &str) -> ShareableInvitation {
        let purpose = InvitationRules::plan_new_person(name);
        self.issuer.issue_invitation(purpose)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        clock_provider::ClockProvider,
        invitation_codec::InvitationCodec,
        invitation_rules::{Expired, InvitationPurpose},
        qr_image_renderer::QrImageRenderer,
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
        let shown = PairingInteractors::new(OpenInvitations::default(), session).show_devices();
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].device_name, draft().device_name);
        assert_eq!(shown[0].member_name, draft().member_name);
        assert!(shown[0].is_this_device);
    }

    #[test]
    fn shown_code_opens_the_remembered_invitation() {
        let open = OpenInvitations::default();
        let page = PairingInteractors::new(open.clone(), Session::default());
        let person = InvitationPurpose::NewPerson {
            name: "Robin".into(),
        };
        let invite = |name: Option<&str>| match name {
            Some(name) => page.invite_person(name),
            None => page.invite_own_device(),
        };
        for (name, purpose) in [
            (None, InvitationPurpose::OwnDevice),
            (Some(" Robin "), person),
        ] {
            let shown = invite(name);
            let remembered = open.read_open_invitation().unwrap();
            assert_eq!(remembered.purpose, purpose);
            let typed = InvitationCodec::decode_invitation_code(&shown.invitation_code);
            assert_eq!(typed, Ok(remembered.secret));
            assert_eq!(
                shown.qr_image,
                QrImageRenderer::render_qr_image(&shown.invitation_code)
            );
        }
    }

    #[test]
    fn invitation_expires_when_the_page_says_so() {
        let open = OpenInvitations::default();
        let shown = PairingInteractors::new(open.clone(), Session::default()).invite_own_device();
        let invitation = open.read_open_invitation().unwrap();
        assert_eq!(invitation.expires_at, shown.expires_at);
        let now = ClockProvider::read_clock();
        assert!(InvitationRules::check_invitation(&invitation, now).is_ok());
        assert_eq!(
            InvitationRules::check_invitation(&invitation, shown.expires_at),
            Err(Expired)
        );
    }
}
