//! The steps every invitation has in common.

use mentalibra_store::secret_provider::SecretProvider;

use crate::{
    clock_provider::ClockProvider,
    dialog::ShareableHouseholdInvitation,
    household_invitation_codec::HouseholdInvitationCodec,
    household_invitation_rules::{HouseholdInvitationPurpose, HouseholdInvitationRules},
    open_household_invitations::OpenHouseholdInvitations,
    qr_code::QrCode,
    rendezvous_provider::RendezvousProvider,
};

/// Creates household invitations, one at a time.
#[derive(Debug)]
pub struct HouseholdInvitations {
    open_household_invitations: OpenHouseholdInvitations,
}

impl HouseholdInvitations {
    pub const fn new(open_household_invitations: OpenHouseholdInvitations) -> Self {
        Self {
            open_household_invitations,
        }
    }

    /// Opens a new invitation and returns what the user passes on.
    pub fn create(&self, purpose: HouseholdInvitationPurpose) -> ShareableHouseholdInvitation {
        let secret = SecretProvider::draw_invitation_secret();
        let now = ClockProvider::read_clock();
        let invitation = HouseholdInvitationRules::create_invitation(purpose, secret.clone(), now);
        let expires_at = invitation.expires_at;
        self.open_household_invitations
            .remember_invitation(invitation);
        RendezvousProvider::open_rendezvous(&secret);
        let invitation_code = HouseholdInvitationCodec::encode_invitation_code(&secret);
        let qr_image = QrCode::render(&invitation_code);
        ShareableHouseholdInvitation {
            invitation_code,
            qr_image,
            expires_at,
        }
    }
}
