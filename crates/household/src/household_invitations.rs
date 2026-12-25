//! The steps every invitation has in common.

use std::sync::Arc;

use mentalibra_core::household_document_mapper::HouseholdDocumentMapper;
use mentalibra_store::secret_provider::SecretProvider;
use mentalibra_sync::rendezvous_provider::{RendezvousProvider, RequestListener};

use crate::{
    clock_provider::ClockProvider, dialog::ShareableHouseholdInvitation,
    household_invitation_codec::HouseholdInvitationCodec,
    household_invitation_factory::HouseholdInvitationFactory,
    household_invitation_rules::HouseholdInvitationPurpose,
    open_household_invitations::OpenHouseholdInvitations, qr_code::QrCode, session::Session,
};

/// Creates household invitations, one at a time.
#[derive(Debug)]
pub struct HouseholdInvitations {
    session: Session,
    open_household_invitations: OpenHouseholdInvitations,
    rendezvous: Arc<RendezvousProvider>,
}

impl HouseholdInvitations {
    pub const fn new(
        session: Session,
        open_household_invitations: OpenHouseholdInvitations,
        rendezvous: Arc<RendezvousProvider>,
    ) -> Self {
        Self {
            session,
            open_household_invitations,
            rendezvous,
        }
    }

    /// Opens a new invitation and returns what the user passes on. Requests
    /// go to the listener.
    ///
    /// # Panics
    /// If the household is not open.
    pub fn create(
        &self,
        purpose: HouseholdInvitationPurpose,
        listener: RequestListener,
    ) -> ShareableHouseholdInvitation {
        let open = self.session.read_open_household();
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        let secret = SecretProvider::draw_invitation_secret();
        let now = ClockProvider::read_clock();
        let invitation = HouseholdInvitationFactory::create(
            purpose,
            self.session.read_known_devices().log.household_anchor,
            open.keyring.device_secrets.public_keys().endpoint,
            secret.clone(),
            now,
        );
        let (expires_at, offer) = (invitation.expires_at, invitation.offer);
        self.open_household_invitations
            .remember_invitation(invitation);
        self.rendezvous
            .open_rendezvous(&secret, &household.relay_urls, offer, listener);
        let invitation_code = HouseholdInvitationCodec::encode_invitation_code(&secret);
        let qr_image = QrCode::render(&invitation_code);
        ShareableHouseholdInvitation {
            invitation_code,
            qr_image,
            expires_at,
        }
    }
}
