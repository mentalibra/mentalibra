//! Where an invited device meets the inviting one.

use mentalibra_store::keys::HouseholdInvitationSecret;

/// Placeholder until issue #13 connects devices: nobody can join yet, so the
/// app must not offer invitations before that.
#[derive(Debug)]
pub struct RendezvousProvider;

impl RendezvousProvider {
    /// Makes this device reachable for whoever knows the secret.
    pub const fn open_rendezvous(_secret: &HouseholdInvitationSecret) {}
}
