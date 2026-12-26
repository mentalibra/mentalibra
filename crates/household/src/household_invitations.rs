//! The steps every invitation has in common.

use std::sync::Arc;

use mentalibra_core::{
    household::JoinRequest,
    household_document_mapper::HouseholdDocumentMapper,
    number_comparison::{ComparisonNonce, NumberComparison},
};
use mentalibra_store::secret_provider::SecretProvider;
use mentalibra_sync::rendezvous_provider::{Reception, RendezvousProvider};

use crate::{
    clock_provider::ClockProvider, dialog::ShareableHouseholdInvitation,
    household_invitation_codec::HouseholdInvitationCodec,
    household_invitation_factory::HouseholdInvitationFactory,
    household_invitation_rules::HouseholdInvitationPurpose,
    open_household_invitations::OpenHouseholdInvitations, qr_code::QrCode, session::Session,
};

/// Called with every request, the identifier of the invitation it answers and
/// the share of the device that sent it.
pub type InvitationListener =
    Box<dyn Fn(u64, JoinRequest, ComparisonNonce) -> Reception + Send + Sync>;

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
        listener: InvitationListener,
    ) -> ShareableHouseholdInvitation {
        let open = self.session.read_open_household();
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        let secret = SecretProvider::draw_invitation_secret();
        let nonce = SecretProvider::draw_comparison_nonce();
        let now = ClockProvider::read_clock();
        let invitation = HouseholdInvitationFactory::create(
            purpose,
            self.session.read_known_devices().log.household_anchor,
            open.keyring.device_secrets.public_keys().endpoint,
            secret.clone(),
            nonce,
            now,
        );
        let (expires_at, offer) = (invitation.expires_at, invitation.offer);
        let invitation_id = self
            .open_household_invitations
            .remember_invitation(invitation);
        self.rendezvous.open_rendezvous(
            invitation_id,
            &secret,
            &household.relay_urls,
            offer,
            NumberComparison::commit(&offer, &nonce),
            Arc::new(move |request, nonce| listener(invitation_id, request, nonce)),
        );
        let invitation_code = HouseholdInvitationCodec::encode_invitation_code(&secret);
        let qr_image = QrCode::render(&invitation_code);
        ShareableHouseholdInvitation {
            invitation_id,
            invitation_code,
            qr_image,
            expires_at,
        }
    }
}
