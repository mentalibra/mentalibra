//! Lets in a device that was invited, once its number was checked.

use std::sync::Arc;

use mentalibra_core::{
    device_log::Ownership,
    household::{Member, MemberId},
    household_document_mapper::HouseholdDocumentMapper,
    log_identifiers::LogIdentifiers,
};
use mentalibra_store::keys::KeyedArea;
use mentalibra_sync::rendezvous_provider::{NotReachable, RendezvousProvider};

use crate::{
    area_changes::AreaChanges,
    device_log_changes::{DeviceLogChanges, LogProblem},
    family_key_rotation::FamilyKeyRotation,
    household_devices::HouseholdDevices,
    household_invitation_rules::HouseholdInvitationPurpose,
    join_approval_envelope::JoinApprovalEnvelope,
    log_entry_factory::LogEntryFactory,
    member_factory::MemberFactory,
    member_handover::MemberHandover,
    open_household_invitations::{OpenHouseholdInvitations, WaitingJoin},
    session::Session,
};

/// Whether a device that was let in knows of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Welcome {
    Heard,
    Unheard,
}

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

    /// Saves the new device, sends the approval and ends the invitation. Says
    /// whether the device heard it: it belongs to the household anyway. Only
    /// another device of the same person gets `private_area`, as it was when
    /// the number was checked: it may be locked again by now.
    ///
    /// # Panics
    /// If the household is not open.
    pub fn add(
        &self,
        waiting: &WaitingJoin,
        private_area: Option<KeyedArea>,
    ) -> Result<Welcome, LogProblem> {
        let request = &waiting.request;
        let addition = LogEntryFactory::create_addition(
            &request.device_name,
            request.public_keys,
            Ownership::from(&waiting.purpose),
            request.consent,
        );
        self.device_log_changes.check(&addition)?;
        let member = MemberFactory::create(waiting);
        // The device last: once it is in the log it belongs to the household,
        // and nothing after that may fail and turn it away.
        let saved = member
            .as_ref()
            .map_or(Ok(()), |member| self.save_member(member))
            .and_then(|()| self.device_log_changes.write(vec![addition]));
        if let Err(problem) = saved {
            if let Some(member) = member {
                self.take_member_back(member.member_id);
            }
            return Err(problem);
        }
        let known = self.session.read_known_devices();
        let device_id = LogIdentifiers::device_id(&request.public_keys.endpoint);
        let device = HouseholdDevices::find_active(&known.access, device_id)
            .ok_or(LogProblem::Unavailable)?;
        if let (HouseholdInvitationPurpose::FormerMember(former), Some(member)) =
            (&waiting.purpose, &member)
        {
            self.hand_over(former.member_id, member.member_id);
        }
        // Read again: the new person must find itself in the family area.
        let open = self.session.read_open_household();
        let open = open.with_private_area(private_area);
        let approval = JoinApprovalEnvelope::seal(open, device, &known);
        let sent = self
            .rendezvous
            .send_join_approval(waiting.invitation_id, &approval);
        self.open_household_invitations
            .close_invitation(waiting.invitation_id);
        // The next key is for the new device, too, and all others hear of it.
        self.family_key_rotation.run();
        Ok(match sent {
            Ok(()) => Welcome::Heard,
            Err(NotReachable) => Welcome::Unheard,
        })
    }

    /// Does not ask for a sync yet: the others hear of the person once the
    /// device is in the log.
    fn save_member(&self, member: &Member) -> Result<(), LogProblem> {
        let is_saved = self.area_changes.save_quietly(|open| {
            let mut area = open.into_family_area();
            area.document = HouseholdDocumentMapper::write_member(area.document, member);
            Some(vec![area])
        })?;
        is_saved.then_some(()).ok_or(LogProblem::Unavailable)
    }

    /// The device belongs to the household anyway. If this fails, somebody can
    /// merge both on the household page.
    fn hand_over(&self, former: MemberId, member_id: MemberId) {
        let access = self.session.read_known_devices().access;
        let saved = self
            .area_changes
            .save_quietly(|open| MemberHandover::merge(open, &access, former, member_id));
        if let Err(error) = saved {
            tracing::warn!("the former person is not merged yet: {error}");
        }
    }

    /// A person without a device would only be a name too many. If this cannot
    /// be saved now, it is saved with the next change.
    fn take_member_back(&self, member_id: MemberId) {
        let mut area = self.session.read_open_household().into_family_area();
        area.document = HouseholdDocumentMapper::remove_member(area.document, member_id);
        if let Err(error) = self.area_changes.commit(area) {
            tracing::warn!("the person is not taken back on the disk yet: {error}");
        }
    }
}
