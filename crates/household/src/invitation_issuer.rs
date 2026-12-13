//! The steps every invitation has in common.

use mentalibra_store::secret_provider::SecretProvider;

use crate::{
    clock_provider::ClockProvider,
    dialog::ShareableInvitation,
    invitation_codec::InvitationCodec,
    invitation_rules::{InvitationPurpose, InvitationRules},
    open_invitations::OpenInvitations,
    qr_image_renderer::QrImageRenderer,
    rendezvous_provider::RendezvousProvider,
};

/// Issues invitations, one at a time.
#[derive(Debug)]
pub struct InvitationIssuer {
    open_invitations: OpenInvitations,
}

impl InvitationIssuer {
    pub const fn new(open_invitations: OpenInvitations) -> Self {
        Self { open_invitations }
    }

    /// Opens a new invitation and returns what the user passes on.
    pub fn issue_invitation(&self, purpose: InvitationPurpose) -> ShareableInvitation {
        let secret = SecretProvider::draw_invitation_secret();
        let now = ClockProvider::read_clock();
        let invitation = InvitationRules::create_invitation(purpose, secret.clone(), now);
        let expires_at = invitation.expires_at;
        self.open_invitations.remember_invitation(invitation);
        RendezvousProvider::open_rendezvous(&secret);
        let invitation_code = InvitationCodec::encode_invitation_code(&secret);
        let qr_image = QrImageRenderer::render_qr_image(&invitation_code);
        ShareableInvitation {
            invitation_code,
            qr_image,
            expires_at,
        }
    }
}
