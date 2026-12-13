//! What the pairing pages can do.

use crate::{
    dialog::ShareableInvitation, invitation_issuer::InvitationIssuer,
    invitation_rules::InvitationRules, open_invitations::OpenInvitations,
};

/// The interactions of the pairing pages.
#[derive(Debug)]
pub struct PairingInteractors {
    issuer: InvitationIssuer,
}

impl PairingInteractors {
    pub const fn new(open_invitations: OpenInvitations) -> Self {
        Self {
            issuer: InvitationIssuer::new(open_invitations),
        }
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
    };

    #[test]
    fn shown_code_opens_the_remembered_invitation() {
        let open = OpenInvitations::default();
        let page = PairingInteractors::new(open.clone());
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
        let shown = PairingInteractors::new(open.clone()).invite_own_device();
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
