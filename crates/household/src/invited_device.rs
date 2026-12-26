//! Lets in a device that was invited, once its number was checked.

use std::sync::Arc;

use mentalibra_core::{
    device_log::Ownership, household_document_mapper::HouseholdDocumentMapper,
    log_identifiers::LogIdentifiers,
};
use mentalibra_store::keys::KeyedArea;
use mentalibra_sync::rendezvous_provider::RendezvousProvider;

use crate::{
    area_changes::AreaChanges,
    device_log_changes::{DeviceLogChanges, LogProblem},
    family_key_rotation::FamilyKeyRotation,
    household_devices::HouseholdDevices,
    join_approval_envelope::JoinApprovalEnvelope,
    log_entry_factory::LogEntryFactory,
    member_factory::MemberFactory,
    open_household_invitations::{OpenHouseholdInvitations, WaitingJoin},
    session::Session,
};

/// Adds an invited device to the household and sends it what it needs.
#[derive(Debug)]
pub struct InvitedDevice {
    session: Session,
    open_household_invitations: OpenHouseholdInvitations,
    rendezvous: Arc<RendezvousProvider>,
    area_changes: AreaChanges,
    device_log_changes: DeviceLogChanges,
    family_key_rotation: FamilyKeyRotation,
}

impl InvitedDevice {
    pub const fn new(
        session: Session,
        open_household_invitations: OpenHouseholdInvitations,
        rendezvous: Arc<RendezvousProvider>,
        area_changes: AreaChanges,
        device_log_changes: DeviceLogChanges,
        family_key_rotation: FamilyKeyRotation,
    ) -> Self {
        Self {
            session,
            open_household_invitations,
            rendezvous,
            area_changes,
            device_log_changes,
            family_key_rotation,
        }
    }

    /// Saves the new device, sends the approval and ends the invitation. Only
    /// another device of the same person gets `private_area`, as it was when
    /// the number was checked: it may be locked again by now.
    ///
    /// # Panics
    /// If the household is not open.
    pub fn add(
        &self,
        waiting: &WaitingJoin,
        private_area: Option<KeyedArea>,
    ) -> Result<(), LogProblem> {
        // The device log first: it decides whether this device may do that.
        let request = &waiting.request;
        let addition = LogEntryFactory::create_addition(
            &request.device_name,
            request.public_keys,
            Ownership::from(&waiting.purpose),
            request.consent,
        );
        self.device_log_changes.write(vec![addition])?;
        if let Some(member) = MemberFactory::create(waiting) {
            let mut area = self.session.read_open_household().into_family_area();
            area.document = HouseholdDocumentMapper::write_member(area.document, &member);
            self.area_changes.commit(area)?;
        }
        let known = self.session.read_known_devices();
        let device_id = LogIdentifiers::device_id(&request.public_keys.endpoint);
        let device = HouseholdDevices::find_active(&known.access, device_id)
            .ok_or(LogProblem::Unavailable)?;
        // Read again: the new person must find itself in the family area.
        let open = self.session.read_open_household();
        let open = open.with_private_area(private_area);
        let approval = JoinApprovalEnvelope::seal(open, device, &known);
        self.rendezvous
            .send_join_approval(waiting.invitation_id, &approval);
        self.open_household_invitations
            .close_invitation(waiting.invitation_id);
        // The next key is for the new device, too, and all others hear of it.
        self.family_key_rotation.run();
        Ok(())
    }
}
