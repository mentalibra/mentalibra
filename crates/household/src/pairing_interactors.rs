//! What the pairing pages can do.

use std::{fmt, path::Path, sync::Arc};

use mentalibra_core::{
    device_log::{EntryId, RemovalDecisions},
    household::{AreaDocument, DeviceId, DevicePublicKeys, JoinRequest, MemberId},
    household_document_mapper::HouseholdDocumentMapper,
    log_identifiers::LogIdentifiers,
    number_comparison::{ComparisonNonce, NoncePair, NumberComparison},
};
use mentalibra_store::{
    area_store::AreaStore, device_log_store::DeviceLogStore,
    household_file_provider::HouseholdFileProvider, household_store::HouseholdStore,
    keyring_protector::KeyringProtector, keyring_store::KeyringStore, keys::JoinApproval,
    keystore_provider::KeystoreProvider, save_error::SaveError, secret_provider::SecretProvider,
};
use mentalibra_sync::rendezvous_provider::{Reception, RendezvousProvider, RequestProblem};
use serde::Serialize;

use crate::{
    area_changes::AreaChanges,
    background_area::BackgroundArea,
    clock_provider::ClockProvider,
    device_log_changes::{DeviceLogChanges, LogProblem},
    dialog::{
        DeviceSummary, DisputedRemovalSummary, HouseholdSummary, InputProblem, JoinRequestSummary,
        RemovalDecision, ShareableHouseholdInvitation,
    },
    family_key_rotation::FamilyKeyRotation,
    household_devices::HouseholdDevices,
    household_invitation_codec::HouseholdInvitationCodec,
    household_invitation_factory::HouseholdInvitationFactory,
    household_invitation_rules::{HouseholdInvitationPurpose, HouseholdInvitationRules},
    household_invitations::{HouseholdInvitations, InvitationListener},
    invited_device::{InvitedDevice, Welcome},
    join_approval_envelope::JoinApprovalEnvelope,
    join_request_factory::JoinRequestFactory,
    join_rules::{JoinRules, JoiningAs},
    log_entry_factory::LogEntryFactory,
    member_succession_rules::MemberSuccessionRules,
    open_household_invitations::{NoneLeft, OpenHouseholdInvitations, TakeProblem, WaitingJoin},
    pending_join_approval::{Outdated, PendingJoinApproval},
    private_area::PrivateArea,
    session::{OpenHousehold, Session},
    setup_rules::SetupRules,
    sync_notices::SyncNotices,
    sync_queue::SyncQueue,
};

/// What became of entering an invitation code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum JoinOutcome {
    /// The other device was found. Nothing is sent before somebody agrees.
    Offered(JoiningAs),
    /// A typing error, or no invitation code at all.
    InvalidCode,
    /// The other device was not found, or the invitation has ended.
    NotReachable,
}

/// What became of agreeing to an offer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum AgreeOutcome {
    /// Somebody has to type this number on the other device now.
    Number(ShownNumber),
    /// Another device was faster, or the invitation has ended. A new code is
    /// needed.
    TurnedAway,
    /// The other device did not keep to the rules. A new code is needed.
    Untrusted,
    /// The invitation has ended, or the connection broke.
    NotReachable,
}

/// The number of an attempt to join.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShownNumber {
    pub digits: String,
    /// The answer to this attempt carries the same.
    pub approval_id: String,
}

/// What became of confirming a join request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum ConfirmOutcome {
    Confirmed(AddedDevice),
    /// The device belongs to the household, but the answer did not reach it.
    /// If it does not show the household, somebody has to remove it here.
    Unheard(AddedDevice),
    /// The other device shows another number. Says how many tries are left.
    WrongNumber(u8),
    /// The device was turned away. A new code is needed.
    TooManyTries,
    /// An own device also gets the private area. Open it first, the request
    /// keeps waiting.
    PrivateAreaLocked,
    /// This device may not let anybody in now, or the invitation is too old.
    /// The other device was turned away.
    Unavailable,
    /// This request does not wait any more: it was decided already, or a new
    /// invitation replaced it. Nothing was changed.
    Outdated,
}

/// The device that was let in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AddedDevice {
    pub device_id: String,
    /// All devices of the household by now.
    pub devices: Vec<DeviceSummary>,
}

/// What the other device decided about this one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum JoinAnswer {
    /// Accept it and choose an app PIN to finish.
    Approved(ApprovedJoin),
    /// Turned away, or the connection broke. A new code is needed. Says which
    /// attempt, like [`ApprovedJoin::approval_id`].
    Rejected(String),
    /// Nobody of the household called in time (only with the recovery
    /// sheet). Opening the app on one of its devices helps. Says which
    /// attempt, too.
    NotReachable(String),
}

/// The household a device may join, and which approval it came with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApprovedJoin {
    pub household: HouseholdSummary,
    /// The page hands it back with the PIN: only this approval is saved.
    pub approval_id: String,
}

/// What became of accepting an approval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum AcceptOutcome {
    /// Choose an app PIN to finish.
    Accepted,
    /// The approval is gone, or the page showed an earlier one.
    Outdated,
}

/// What became of finishing with an app PIN.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum FinishOutcome {
    Finished(HouseholdSummary),
    Invalid(Vec<InputProblem>),
    /// The page showed another household than the one approved now, nobody
    /// accepted it, or the approval is gone. Nothing was saved.
    Outdated,
}

/// Called from another thread when the network brings something.
#[derive(Clone)]
pub struct PairingListeners {
    /// A device wants to join. Somebody has to decide.
    pub on_join_request: Arc<dyn Fn(JoinRequestSummary) + Send + Sync>,
    /// The other device has decided about this one.
    pub on_join_answer: Arc<dyn Fn(JoinAnswer) + Send + Sync>,
}

impl fmt::Debug for PairingListeners {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PairingListeners")
    }
}

/// What became of removing devices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum RemoveOutcome {
    Removed(Vec<DeviceSummary>),
    /// One of them is this device or already gone, or this device was removed
    /// itself. Nothing was changed.
    Unavailable,
}

/// What became of inviting somebody who lost every device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum InviteFormerOutcome {
    Invited(ShareableHouseholdInvitation),
    /// The person has a device, or is not in the household any more.
    Unavailable,
}

/// The interactions of the pairing pages.
#[derive(Debug)]
pub struct PairingInteractors {
    household_invitations: HouseholdInvitations,
    open_household_invitations: OpenHouseholdInvitations,
    pending_join_approval: PendingJoinApproval,
    rendezvous: Arc<RendezvousProvider>,
    invited_device: InvitedDevice,
    device_log_changes: DeviceLogChanges,
    family_key_rotation: FamilyKeyRotation,
    households: HouseholdStore,
    background_area: BackgroundArea,
    session: Session,
    listeners: PairingListeners,
}

impl PairingInteractors {
    /// Works on the household in `folder` that is open in `session`.
    pub fn new(
        folder: &Path,
        keystore: KeystoreProvider,
        session: Session,
        rendezvous: RendezvousProvider,
        sync_queue: SyncQueue,
        notices: SyncNotices,
        listeners: PairingListeners,
    ) -> Self {
        let rendezvous = Arc::new(rendezvous);
        let open_household_invitations = OpenHouseholdInvitations::default();
        let files = HouseholdFileProvider::new(folder);
        let areas = AreaStore::new(files.clone());
        let protector = KeyringProtector::new(keystore.clone());
        let device_log = DeviceLogStore::new(files.clone(), protector.clone());
        let keyrings = KeyringStore::new(files, protector);
        let device_log_changes = DeviceLogChanges::new(session.clone(), device_log.clone());
        let family_key_rotation = FamilyKeyRotation::new(
            folder,
            keystore,
            session.clone(),
            sync_queue.clone(),
            notices.clone(),
        );
        Self {
            household_invitations: HouseholdInvitations::new(
                session.clone(),
                open_household_invitations.clone(),
                rendezvous.clone(),
            ),
            invited_device: InvitedDevice::new(
                session.clone(),
                open_household_invitations.clone(),
                rendezvous.clone(),
                AreaChanges::new(session.clone(), areas.clone(), sync_queue, notices),
                device_log_changes.clone(),
                family_key_rotation.clone(),
            ),
            open_household_invitations,
            pending_join_approval: PendingJoinApproval::default(),
            rendezvous,
            background_area: BackgroundArea::new(keyrings.clone(), areas.clone(), session.clone()),
            households: HouseholdStore::new(areas, device_log, keyrings),
            device_log_changes,
            family_key_rotation,
            session,
            listeners,
        }
    }

    /// Every device of the household and whose it is.
    ///
    /// # Panics
    /// If the household is not open.
    pub fn show_devices(&self) -> Vec<DeviceSummary> {
        let open = self.session.read_open_household();
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        let access = self.session.read_known_devices().access;
        HouseholdDevices::list(&access, &household, open.keyring.device_id)
    }

    /// Removes the devices, all or none, and changes the key. The removal
    /// counts at once, even if the key cannot be changed right now.
    ///
    /// # Panics
    /// If the household is not open.
    pub fn remove_devices(&self, device_ids: &[String]) -> Result<RemoveOutcome, SaveError> {
        let targets: Option<Vec<DeviceId>> =
            device_ids.iter().map(|id| DeviceId::parse(id)).collect();
        let Some(targets) = targets.filter(|targets| !targets.is_empty()) else {
            return Ok(RemoveOutcome::Unavailable);
        };
        let removal = LogEntryFactory::create_removal(&targets);
        match self.device_log_changes.write(removal) {
            Ok(()) => {}
            Err(LogProblem::Unavailable) => return Ok(RemoveOutcome::Unavailable),
            Err(LogProblem::Save(error)) => return Err(error),
        }
        self.family_key_rotation.run();
        Ok(RemoveOutcome::Removed(self.show_devices()))
    }

    /// Every removal that contradicts another one, with the answer given on
    /// this device or taken over when it joined.
    ///
    /// # Panics
    /// If the household is not open.
    pub fn show_disputed_removals(&self) -> Vec<DisputedRemovalSummary> {
        let open = self.session.read_open_household();
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        let access = self.session.read_known_devices().access;
        HouseholdDevices::list_disputed(&access, &household, open.keyring.device_id)
    }

    /// Takes the answers of the person, for this device only. Afterwards it
    /// syncs with the devices that belong to the household again. Unknown
    /// identifiers are skipped.
    ///
    /// # Panics
    /// If the household is not open.
    pub fn decide_removals(
        &self,
        decisions: &[RemovalDecision],
    ) -> Result<Vec<DisputedRemovalSummary>, SaveError> {
        let decisions = decisions
            .iter()
            .filter_map(|answer| Some((EntryId::parse(&answer.entry_id)?, answer.counts)))
            .collect();
        self.device_log_changes
            .save_decisions(&RemovalDecisions { decisions })?;
        self.family_key_rotation.run();
        Ok(self.show_disputed_removals())
    }

    /// Invites another device of the member who uses this one.
    ///
    /// # Panics
    /// If the household is not open.
    pub fn invite_own_device(&self) -> ShareableHouseholdInvitation {
        self.invite(HouseholdInvitationFactory::create_for_own_device())
    }

    /// Invites somebody who is not in the household yet.
    ///
    /// # Panics
    /// If the household is not open.
    pub fn invite_person(&self, name: &str) -> ShareableHouseholdInvitation {
        self.invite(HouseholdInvitationFactory::create_for_person(name))
    }

    /// Invites somebody who lost every device. Once their new one is let in,
    /// everything that was theirs belongs to them again.
    ///
    /// # Panics
    /// If the household is not open.
    pub fn invite_former_member(&self, member_id: &str) -> InviteFormerOutcome {
        let household =
            HouseholdDocumentMapper::read_household(&self.session.read_open_household().documents);
        let access = self.session.read_known_devices().access;
        let former = MemberId::parse(member_id)
            .and_then(|id| MemberSuccessionRules::find_absent(&household, &access, id));
        former.map_or(InviteFormerOutcome::Unavailable, |former| {
            let purpose = HouseholdInvitationFactory::create_for_former_member(former);
            InviteFormerOutcome::Invited(self.invite(purpose))
        })
    }

    /// Looks for the inviting device and shows what it offers. Takes up to
    /// half a minute if that device cannot be found.
    pub fn join_with_code(&self, invitation_code: &str, device_name: &str) -> JoinOutcome {
        let Ok(secret) = HouseholdInvitationCodec::decode_invitation_code(invitation_code) else {
            return JoinOutcome::InvalidCode;
        };
        let device_secrets = SecretProvider::draw_device_secrets();
        let device = JoinRequestFactory::create_device(device_secrets, device_name);
        self.pending_join_approval
            .hold_joining_device(device.clone());
        let called = self
            .rendezvous
            .call_inviting_device(&secret, &device.device_secrets);
        let Ok(call) = called else {
            return JoinOutcome::NotReachable;
        };
        let Ok(joining_as) = JoinRules::check_offer(&call.offer) else {
            return JoinOutcome::NotReachable;
        };
        self.pending_join_approval.hold_call(call);
        JoinOutcome::Offered(joining_as)
    }

    /// Agrees to the offer shown last and asks the inviting device to let
    /// this one in.
    pub fn agree_to_offer(&self) -> AgreeOutcome {
        let call = self.pending_join_approval.take_call();
        let device = self.pending_join_approval.read_joining_device();
        let (Some(call), Some(device)) = (call, device) else {
            return AgreeOutcome::NotReachable;
        };
        let request = JoinRequestFactory::create(&device, &call.offer);
        let pending = self.pending_join_approval.clone();
        let on_join_answer = self.listeners.on_join_answer.clone();
        let asked_as = device.public_keys;
        let on_answer = move |approval: JoinApproval| {
            let current = pending.read_joining_device();
            // An answer to an earlier attempt concerns nobody any more.
            if current.is_none_or(|device| device.public_keys != asked_as) {
                return false;
            }
            let answer = receive_join_approval(&pending, &approval, &asked_as);
            let is_taken = matches!(
                (&approval, &answer),
                (JoinApproval::Rejected, _) | (_, JoinAnswer::Approved(_))
            );
            on_join_answer(answer);
            is_taken
        };
        let nonce = SecretProvider::draw_comparison_nonce();
        let (offer, commitment) = (call.offer, call.commitment);
        let held = match call.send_request(&request, nonce) {
            Ok(held) => held,
            Err(RequestProblem::TurnedAway) => return AgreeOutcome::TurnedAway,
            Err(RequestProblem::NotReachable) => return AgreeOutcome::NotReachable,
        };
        let nonces = NoncePair {
            inviting: held.inviting_nonce,
            joining: nonce,
        };
        if NumberComparison::check_commitment(&offer, &commitment, &nonces.inviting).is_err() {
            self.pending_join_approval.discard_for(&asked_as);
            return AgreeOutcome::Untrusted;
        }
        self.pending_join_approval
            .hold_connection_for(&asked_as, held.await_answer(on_answer));
        AgreeOutcome::Number(ShownNumber {
            digits: NumberComparison::calculate(&offer, &request, &nonces).digits,
            approval_id: PendingJoinApproval::approval_id(&asked_as),
        })
    }

    /// Lets the waiting device into the household and sends it what it needs,
    /// if somebody typed the number it shows. A request that does not wait any
    /// more changes nothing. Once the invitation is too old, neither a number
    /// nor the PIN is asked for.
    ///
    /// If saving fails, the device hears a rejection.
    ///
    /// # Panics
    /// If the household is not open.
    pub fn confirm_join(
        &self,
        request_id: u32,
        typed_number: &str,
    ) -> Result<ConfirmOutcome, SaveError> {
        let now = ClockProvider::read_clock();
        let invitations = &self.open_household_invitations;
        let waiting = match invitations.check_request(request_id, now) {
            Ok(waiting) => waiting,
            Err(problem) => return Ok(self.end_request(problem)),
        };
        let private_area = self.session.read_open_household().into_private_area();
        if JoinRules::check_shared_areas(&waiting, private_area.is_some()).is_err() {
            return Ok(ConfirmOutcome::PrivateAreaLocked);
        }
        if NumberComparison::check_typed_number(&waiting.number, typed_number).is_err() {
            return Ok(match invitations.count_wrong_number(request_id) {
                Ok(tries_left) => ConfirmOutcome::WrongNumber(tries_left),
                Err(NoneLeft) => {
                    self.turn_away(waiting.invitation_id);
                    ConfirmOutcome::TooManyTries
                }
            });
        }
        let waiting = match invitations.take_request(request_id, ClockProvider::read_clock()) {
            Ok(waiting) => waiting,
            Err(problem) => return Ok(self.end_request(problem)),
        };
        // Before anything is saved: the device may have given up.
        if self.rendezvous.begin_answer(waiting.invitation_id).is_err() {
            self.turn_away(waiting.invitation_id);
            return Ok(ConfirmOutcome::Outdated);
        }
        match self.invited_device.add(&waiting, private_area) {
            Ok(Welcome::Heard) => Ok(ConfirmOutcome::Confirmed(self.show_added(&waiting))),
            Ok(Welcome::Unheard) => Ok(ConfirmOutcome::Unheard(self.show_added(&waiting))),
            Err(problem) => {
                self.turn_away(waiting.invitation_id);
                match problem {
                    LogProblem::Unavailable => Ok(ConfirmOutcome::Unavailable),
                    LogProblem::Save(error) => Err(error),
                }
            }
        }
    }

    /// Turns the waiting device away. Its invitation is worthless afterwards.
    pub fn reject_join(&self, request_id: u32) {
        if let Some(waiting) = self.open_household_invitations.read_request(request_id) {
            self.turn_away(waiting.invitation_id);
        }
    }

    /// Breaks the attempt to join off. The other device hears nothing of it
    /// until it decides.
    pub fn cancel_joining(&self) {
        self.pending_join_approval.discard();
    }

    /// Notes that the other device shows this one as let in. Without that,
    /// nothing is saved: anybody can approve a device that asks them.
    pub fn accept_join_approval(&self, approval_id: &str) -> AcceptOutcome {
        match self.pending_join_approval.accept(approval_id) {
            Ok(()) => AcceptOutcome::Accepted,
            Err(Outdated) => AcceptOutcome::Outdated,
        }
    }

    /// Shares the joining device with the recovery page, so that a device
    /// recovered with the sheet finishes like an invited one.
    pub fn pending_join_approval(&self) -> PendingJoinApproval {
        self.pending_join_approval.clone()
    }

    /// Saves the household on this device and opens it. Slow on purpose, like
    /// every use of the PIN.
    ///
    /// Saves only the approval the page showed and the person accepted, named
    /// by `approval_id`: an answer of an earlier attempt may have reached the
    /// page late.
    pub fn finish_joining(&self, pin: &str, approval_id: &str) -> Result<FinishOutcome, SaveError> {
        if let Err(problem) = SetupRules::check_pin(pin) {
            return Ok(FinishOutcome::Invalid(vec![problem]));
        }
        let Some(approved) = self.pending_join_approval.read_approval_of(approval_id) else {
            return Ok(FinishOutcome::Outdated);
        };
        let names = self.pending_join_approval.read_chosen_names();
        let known_devices = approved.known_devices.clone();
        let (keys, mut documents) = PrivateArea::complete(approved, ClockProvider::read_clock());
        if let Some(names) = names {
            documents = PrivateArea::give_chosen_names(documents, &keys, &names);
        }
        let keyring = self.households.persist_household(
            pin,
            &keys,
            documents.clone(),
            &known_devices.log,
            &known_devices.decisions,
        )?;
        self.session.install_known_devices(known_devices);
        let summary = summarize(&documents);
        let saving = self.session.wait_for_saving();
        self.session.open_session(OpenHousehold {
            keyring,
            area_keys: vec![keys.family_key, keys.personal_key.clone()],
            documents,
        });
        self.background_area.prepare(&keys.personal_key);
        drop(saving);
        self.pending_join_approval.discard();
        Ok(FinishOutcome::Finished(summary))
    }

    fn invite(&self, purpose: HouseholdInvitationPurpose) -> ShareableHouseholdInvitation {
        self.household_invitations
            .create(purpose, self.invitation_listener())
    }

    fn show_added(&self, waiting: &WaitingJoin) -> AddedDevice {
        let endpoint_key = &waiting.request.public_keys.endpoint;
        AddedDevice {
            device_id: LogIdentifiers::device_id(endpoint_key).to_string(),
            devices: self.show_devices(),
        }
    }

    fn end_request(&self, problem: TakeProblem) -> ConfirmOutcome {
        match problem {
            TakeProblem::Expired { invitation_id } => {
                self.turn_away(invitation_id);
                ConfirmOutcome::Unavailable
            }
            TakeProblem::NotWaiting => ConfirmOutcome::Outdated,
        }
    }

    fn turn_away(&self, invitation_id: u64) {
        self.rendezvous.send_rejection(invitation_id);
        self.open_household_invitations
            .close_invitation(invitation_id);
    }

    /// Does not use `self`, as requests arrive on another thread while an
    /// interaction may be running.
    fn invitation_listener(&self) -> InvitationListener {
        let open_invitations = self.open_household_invitations.clone();
        let on_join_request = self.listeners.on_join_request.clone();
        Box::new(move |invitation_id, request, nonce| {
            match receive_join_request(&open_invitations, invitation_id, request, nonce) {
                Some((summary, own_nonce)) => {
                    on_join_request(summary);
                    Reception::Held(own_nonce)
                }
                None => Reception::Refused,
            }
        })
    }
}

/// Keeps the request for the page to ask about and returns the share of this
/// device, or refuses the request with `None`. The share is handed out only
/// after the invitation belongs to this one request.
fn receive_join_request(
    open_invitations: &OpenHouseholdInvitations,
    invitation_id: u64,
    request: JoinRequest,
    nonce: ComparisonNonce,
) -> Option<(JoinRequestSummary, ComparisonNonce)> {
    let invitation = open_invitations.read_open_invitation(invitation_id)?;
    let now = ClockProvider::read_clock();
    let valid = HouseholdInvitationRules::check_invitation(&invitation, now).ok()?;
    JoinRules::check_join_request(&request, &valid.offer).ok()?;
    let nonces = NoncePair {
        inviting: valid.nonce,
        joining: nonce,
    };
    let number = NumberComparison::calculate(&valid.offer, &request, &nonces);
    let waiting = open_invitations
        .hold_request(invitation_id, request, number)
        .ok()?;
    Some((JoinRequestSummary::from(&waiting), valid.nonce))
}

/// Keeps an approval until the app PIN is chosen. One that cannot be opened
/// counts as a rejection: either way a new code is needed.
fn receive_join_approval(
    pending: &PendingJoinApproval,
    approval: &JoinApproval,
    asked_as: &DevicePublicKeys,
) -> JoinAnswer {
    let rejected = || JoinAnswer::Rejected(PendingJoinApproval::approval_id(asked_as));
    let (JoinApproval::Approved(sealed), Some(device)) = (approval, pending.read_joining_device())
    else {
        return rejected();
    };
    let Ok(approved) = JoinApprovalEnvelope::open(sealed, device.device_secrets) else {
        return rejected();
    };
    let offer = pending.read_offer();
    if !offer.is_some_and(|offer| JoinRules::check_approval(&approved, &offer).is_ok()) {
        return rejected();
    }
    let answer = ApprovedJoin::from((&approved, asked_as));
    if pending.hold_approval_for(asked_as, approved) {
        JoinAnswer::Approved(answer)
    } else {
        // A new attempt or a cancel came in between.
        rejected()
    }
}

pub(crate) fn summarize(documents: &[AreaDocument]) -> HouseholdSummary {
    HouseholdSummary::from(&HouseholdDocumentMapper::read_household(documents))
}

#[cfg(test)]
mod tests {
    use std::{
        cell::RefCell,
        sync::{
            OnceLock,
            mpsc::{self, Receiver},
        },
        time::Duration,
    };

    use mentalibra_core::{
        device_log::{JoinOffer, LogChange, Ownership},
        device_log_codec::DeviceLogCodec,
        household::{Household, SheetId, Timestamp},
        log_identifiers::LogIdentifiers,
        number_comparison::{ComparisonNumber, NonceCommitment},
    };
    use mentalibra_store::{key_wrapper::KeyWrapper, keys::SealedJoinApproval};
    use mentalibra_sync::rendezvous_provider::test_data::{
        loopback_device_beside, loopback_devices,
    };

    use super::*;
    use crate::{
        household_invitation_rules::Expired, open_household_invitations::WaitingJoin,
        pending_join_approval::ApprovedDevice, qr_code::QrCode,
        recovery_code_factory::RecoveryCodeFactory, setup_interactors::test_data::*,
    };

    /// The pairing page of one device with everything the network brought.
    struct TestPage {
        page: PairingInteractors,
        requests: Receiver<JoinRequestSummary>,
        answers: Receiver<JoinAnswer>,
        device: TestDevice,
        /// The number shown last.
        number: RefCell<String>,
    }

    impl TestPage {
        fn new(rendezvous: RendezvousProvider) -> Self {
            let device = TestDevice::new();
            let (request_sender, requests) = mpsc::channel();
            let (answer_sender, answers) = mpsc::channel();
            let listeners = PairingListeners {
                on_join_request: Arc::new(move |request| request_sender.send(request).unwrap()),
                on_join_answer: Arc::new(move |answer| answer_sender.send(answer).unwrap()),
            };
            let session = Session::default();
            let page = device.pairing_interactors(&session, rendezvous, listeners);
            Self {
                page,
                requests,
                answers,
                device,
                number: RefCell::default(),
            }
        }

        fn with_household(rendezvous: RendezvousProvider) -> Self {
            let test = Self::new(rendezvous);
            test.device
                .launch_app(&test.page.session)
                .create_household(&draft(), PIN)
                .unwrap();
            test
        }

        /// Enters a code and agrees to whatever is offered.
        fn ask(&self, code: &str, device_name: &str) -> Option<AgreeOutcome> {
            match self.page.join_with_code(code, device_name) {
                JoinOutcome::Offered(_) => Some(self.agree()),
                _ => None,
            }
        }

        fn agree(&self) -> AgreeOutcome {
            let outcome = self.page.agree_to_offer();
            if let AgreeOutcome::Number(number) = &outcome {
                self.number.replace(number.digits.clone());
            }
            outcome
        }

        fn number(&self) -> String {
            self.number.borrow().clone()
        }

        /// Accepts the next approval and chooses the PIN.
        fn finish(&self) -> HouseholdSummary {
            let JoinAnswer::Approved(approved) = next(&self.answers) else {
                panic!("rejected");
            };
            let id = &approved.approval_id;
            assert_eq!(self.page.accept_join_approval(id), AcceptOutcome::Accepted);
            let outcome = self.page.finish_joining(PIN, id).unwrap();
            let FinishOutcome::Finished(shown) = outcome else {
                panic!("{outcome:?}");
            };
            shown
        }

        fn open_members(&self) -> usize {
            let documents = self.page.session.read_open_household().documents;
            HouseholdDocumentMapper::read_household(&documents)
                .members
                .len()
        }

        /// The household as it lies on disk.
        fn saved_household(&self) -> Household {
            let session = Session::default();
            let mut app = self.device.launch_app(&session);
            app.start();
            app.unlock_app(PIN).unwrap();
            HouseholdDocumentMapper::read_household(&session.read_open_household().documents)
        }
    }

    fn pages() -> (TestPage, TestPage) {
        let (host, guest) = loopback_devices();
        (TestPage::with_household(host), TestPage::new(guest))
    }

    fn next<T>(receiver: &Receiver<T>) -> T {
        receiver.recv_timeout(Duration::from_secs(5)).unwrap()
    }

    impl TestPage {
        /// What the new device holds after its approval.
        fn approved(&self) -> ApprovedDevice {
            assert!(matches!(next(&self.answers), JoinAnswer::Approved(_)));
            self.page.pending_join_approval.read_approval().unwrap()
        }
    }

    /// A device that agrees to an offer of a made-up household.
    fn join_request() -> JoinRequest {
        let device =
            JoinRequestFactory::create_device(SecretProvider::draw_device_secrets(), "Laptop");
        JoinRequestFactory::create(&device, &made_up_offer())
    }

    fn made_up_offer() -> JoinOffer {
        JoinOffer {
            household_anchor: EntryId([1; 32]),
            added_by: [2; 32],
            ownership: Ownership::OwnDevice,
        }
    }

    #[test]
    fn debug_output_names_the_type() {
        let listeners = PairingListeners {
            on_join_request: Arc::new(drop),
            on_join_answer: Arc::new(drop),
        };
        assert_eq!(format!("{listeners:?}"), "PairingListeners");
    }

    #[test]
    fn founded_household_shows_its_one_device_as_this_one() {
        let (host, _) = pages();
        let shown = host.page.show_devices();
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].device_name, draft().device_name);
        assert_eq!(shown[0].member_name, draft().member_name);
        assert!(shown[0].is_this_device);
    }

    #[test]
    fn shown_code_opens_the_remembered_invitation() {
        let (host, _) = pages();
        let page = &host.page;
        let person = HouseholdInvitationPurpose::NewPerson {
            name: "Robin".into(),
        };
        let invite = |name: Option<&str>| match name {
            Some(name) => page.invite_person(name),
            None => page.invite_own_device(),
        };
        for (invitation_id, name, purpose) in [
            (1, None, HouseholdInvitationPurpose::OwnDevice),
            (2, Some(" Robin "), person),
        ] {
            let shown = invite(name);
            let remembered = page
                .open_household_invitations
                .read_open_invitation(invitation_id)
                .unwrap();
            assert_eq!(remembered.purpose, purpose);
            let typed = HouseholdInvitationCodec::decode_invitation_code(&shown.invitation_code);
            assert_eq!(typed, Ok(remembered.secret));
            assert_eq!(shown.qr_image, QrCode::render(&shown.invitation_code));
            assert_eq!(shown.expires_at, remembered.expires_at);
            assert_eq!(
                HouseholdInvitationRules::check_invitation(
                    &page
                        .open_household_invitations
                        .read_open_invitation(invitation_id)
                        .unwrap(),
                    shown.expires_at
                ),
                Err(Expired)
            );
        }
    }

    #[test]
    fn confirmed_own_device_gets_both_areas_and_is_saved() {
        let (host, guest) = pages();
        let code = host.page.invite_own_device().invitation_code;
        let outcome = guest.page.join_with_code(&code, " Laptop ");
        assert_eq!(outcome, JoinOutcome::Offered(JoiningAs::OwnDevice));
        assert!(
            host.requests
                .recv_timeout(Duration::from_millis(300))
                .is_err()
        );
        assert!(matches!(guest.agree(), AgreeOutcome::Number(_)));
        let again = guest.page.agree_to_offer();
        assert_eq!(
            again,
            AgreeOutcome::NotReachable,
            "an offer is answered once"
        );
        let asked = next(&host.requests);
        assert_eq!(asked.device_name, "Laptop");
        assert_eq!(asked.person_name, None);

        let outcome = host
            .page
            .confirm_join(asked.request_id, &guest.number())
            .unwrap();
        let ConfirmOutcome::Confirmed(added) = outcome else {
            panic!("{outcome:?}");
        };
        let shown = added.devices;
        assert_eq!(shown.len(), 2);
        assert!(shown.iter().all(|d| d.member_name == draft().member_name));

        let approved = guest.approved();
        assert!(approved.personal_key.is_some());
        let household = HouseholdDocumentMapper::read_household(&approved.documents);
        let endpoint = approved.device_secrets.public_keys().endpoint;
        assert_eq!(approved.device_id, LogIdentifiers::device_id(&endpoint));
        assert_eq!(added.device_id, approved.device_id.to_string());
        let access = &approved.known_devices.access;
        let found = HouseholdDevices::find_active(access, approved.device_id).unwrap();
        assert_eq!(found.member_id, approved.member_id);
        assert_eq!(host.saved_household(), household);

        let again = guest.page.join_with_code(&code, "Tablet");
        assert_eq!(again, JoinOutcome::NotReachable, "the invitation is used");
        assert_eq!(
            host.page
                .confirm_join(asked.request_id, &guest.number())
                .unwrap(),
            ConfirmOutcome::Outdated,
            "a second tap changes nothing"
        );
    }

    /// Another person's device joins. Its identifier as the page knows it.
    fn join_as_robin(host: &TestPage, guest: &TestPage) -> String {
        let code = host.page.invite_person("Robin").invitation_code;
        assert!(matches!(
            guest.ask(&code, "Laptop"),
            Some(AgreeOutcome::Number(_))
        ));
        let asked = next(&host.requests);
        host.page
            .confirm_join(asked.request_id, &guest.number())
            .unwrap();
        guest.approved().device_id.to_string()
    }

    #[test]
    fn the_person_decides_about_a_disputed_removal() {
        let (host, _) = pages();
        assert_eq!(host.page.show_disputed_removals(), []);
        let phone = host.page.session.read_locked_keyring().device_secrets;
        let [tablet, laptop] = [(); 2].map(|()| SecretProvider::draw_device_secrets());
        let log = host.page.session.read_known_devices().log;
        let log = add_to_log(&log, &phone, &tablet, Ownership::NewPerson);
        let log = add_to_log(&log, &phone, &laptop, Ownership::NewPerson);
        for (author, target) in [(&tablet, &laptop), (&laptop, &tablet)] {
            let log = remove_from_log(&log, author, &[id_of(target)]);
            let entries = log.entries.into_values().map(|entry| entry.signed);
            host.page
                .device_log_changes
                .receive(entries.collect())
                .unwrap();
        }
        let shown = host.page.show_disputed_removals();
        assert_eq!(shown.len(), 2);
        assert!(shown.iter().all(|removal| removal.counts.is_none()));
        assert_eq!(key_version(&host), 1, "nobody knows for whom");

        // Only the removal by the tablet counts.
        let is_right = |removal: &DisputedRemovalSummary| {
            removal.removed_by.device_id == id_of(&tablet).to_string()
        };
        let mut answers: Vec<RemovalDecision> = shown
            .iter()
            .map(|removal| RemovalDecision {
                entry_id: removal.entry_id.clone(),
                counts: is_right(removal),
            })
            .collect();
        answers.push(RemovalDecision {
            entry_id: "unknown".into(),
            counts: true,
        });
        let decided = host.page.decide_removals(&answers).unwrap();
        assert_eq!(decided, host.page.show_disputed_removals());
        for removal in &decided {
            assert_eq!(removal.counts, Some(is_right(removal)));
        }
        let left: Vec<String> = host
            .page
            .show_devices()
            .into_iter()
            .map(|device| device.device_id)
            .collect();
        assert_eq!(left.len(), 2);
        assert!(!left.contains(&id_of(&laptop).to_string()));
        assert_eq!(key_version(&host), 5);
    }

    #[test]
    fn a_household_with_a_sheet_gets_a_new_key_with_every_device() {
        let (host, guest) = pages();
        let digits = SecretProvider::draw_recovery_digits();
        let sheet = KeyWrapper::create_sheet(&RecoveryCodeFactory::create(&digits));
        let change = LogChange::SheetReplaced(sheet);
        host.page.device_log_changes.write(vec![change]).unwrap();
        host.page.family_key_rotation.run();
        assert_eq!(key_version(&host), 2);
        join_as_robin(&host, &guest);
        assert_eq!(key_version(&host), 3);
    }

    fn remove(host: &TestPage, device_ids: &[&str]) -> Result<RemoveOutcome, SaveError> {
        let device_ids: Vec<String> = device_ids.iter().map(ToString::to_string).collect();
        host.page.remove_devices(&device_ids)
    }

    fn key_version(host: &TestPage) -> u32 {
        host.page.session.read_locked_keyring().family_key.version
    }

    #[test]
    fn removed_devices_leave_the_list_and_their_person_stays() {
        let (host, guest) = pages();
        let first = join_as_robin(&host, &guest);
        let second = join_as_robin(&host, &guest);
        let third = join_as_robin(&host, &guest);
        assert_eq!(key_version(&host), 1);
        let outcome = remove(&host, &[&first, &third]).unwrap();
        let RemoveOutcome::Removed(shown) = outcome else {
            panic!("{outcome:?}");
        };
        assert_eq!(key_version(&host), 5, "one new key for both");
        let left: Vec<&str> = shown.iter().map(|d| d.device_id.as_str()).collect();
        assert_eq!(left.len(), 2);
        assert!(left.contains(&second.as_str()));
        assert_eq!(host.saved_household().members.len(), 4);
        let session = Session::default();
        host.device.launch_app(&session).start();
        assert_eq!(
            session.read_known_devices(),
            host.page.session.read_known_devices(),
            "saved"
        );
    }

    #[test]
    fn impossible_removals_change_nothing() {
        let (host, guest) = pages();
        let robin = join_as_robin(&host, &guest);
        let gone = join_as_robin(&host, &guest);
        remove(&host, &[&gone]).unwrap();
        let this = host.page.session.read_locked_keyring().device_id;
        let this = this.to_string();
        let before = host.page.session.read_known_devices();
        for bad in [
            vec![],
            vec!["invalid"],
            vec![robin.as_str(), "invalid"],
            vec![robin.as_str(), &this],
            vec![robin.as_str(), &gone],
        ] {
            assert_eq!(remove(&host, &bad).unwrap(), RemoveOutcome::Unavailable);
        }
        assert_eq!(host.page.session.read_known_devices(), before);
        assert_eq!(key_version(&host), 4);
    }

    #[test]
    fn a_removal_that_was_not_saved_can_be_retried() {
        let (host, guest) = pages();
        let robin = join_as_robin(&host, &guest);
        let file = host.device.folder.path().join("devices");
        let saved = std::fs::read(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert!(remove(&host, &[&robin]).is_err());
        assert_eq!(host.page.show_devices().len(), 2);
        assert_eq!(key_version(&host), 1);

        std::fs::remove_dir(&file).unwrap();
        std::fs::write(&file, saved).unwrap();
        let outcome = remove(&host, &[&robin]).unwrap();
        assert!(matches!(outcome, RemoveOutcome::Removed(shown) if shown.len() == 1));
    }

    #[test]
    fn a_removal_counts_even_if_the_family_area_cannot_be_saved() {
        let (host, guest) = pages();
        let robin = join_as_robin(&host, &guest);
        let areas = host.device.folder.path().join("areas");
        let backup = host.device.folder.path().join("saved-areas");
        std::fs::rename(&areas, &backup).unwrap();
        std::fs::write(&areas, b"in the way").unwrap();
        let outcome = remove(&host, &[&robin]).unwrap();
        assert!(matches!(outcome, RemoveOutcome::Removed(shown) if shown.len() == 1));
        assert_eq!(key_version(&host), 1);

        std::fs::remove_file(&areas).unwrap();
        std::fs::rename(&backup, &areas).unwrap();
        host.page.family_key_rotation.catch_up();
        assert_eq!(key_version(&host), 3);
    }

    #[test]
    fn confirmed_person_becomes_a_member_and_gets_only_the_family_area() {
        let (host, guest) = pages();
        let code = host.page.invite_person("Robin").invitation_code;
        // Not needed for somebody new.
        host.page.session.forget_private_area();
        guest.ask(&code, "Robin phone");
        let asked = next(&host.requests);
        assert_eq!(asked.person_name.as_deref(), Some("Robin"));
        host.page
            .confirm_join(asked.request_id, &guest.number())
            .unwrap();

        let approved = guest.approved();
        let family = host.page.session.read_open_household().keyring.family_key;
        assert!(approved.personal_key.is_none());
        assert_eq!(approved.documents.len(), 1);
        assert_eq!(approved.documents[0].area_id, family.area_id);
        let household = host.saved_household();
        let robin = household.members.iter().find(|m| m.name == "Robin");
        assert_eq!(robin.unwrap().member_id, approved.member_id);
        assert_eq!(household.members.len(), 2);
    }

    #[test]
    fn whoever_lost_every_device_comes_back_as_the_same_person() {
        let (host, guest) = pages();
        let lost = join_as_robin(&host, &guest);
        let household = host.saved_household();
        let robin = household.members.iter().find(|m| m.name == "Robin");
        let former = robin.unwrap().member_id;
        let mut members = household.members.iter();
        let me = members.find(|m| m.name != "Robin").unwrap();
        let me = me.member_id.to_string();
        let invite = |member_id: &str| host.page.invite_former_member(member_id);
        for member_id in ["invalid", me.as_str(), &former.to_string()] {
            assert_eq!(invite(member_id), InviteFormerOutcome::Unavailable);
        }

        remove(&host, &[&lost]).unwrap();
        let InviteFormerOutcome::Invited(invitation) = invite(&former.to_string()) else {
            panic!("not invited");
        };
        guest.ask(&invitation.invitation_code, "New phone");
        let asked = next(&host.requests);
        assert_eq!(asked.person_name.as_deref(), Some("Robin"));
        host.page
            .confirm_join(asked.request_id, &guest.number())
            .unwrap();

        let approved = guest.approved();
        assert!(approved.personal_key.is_none(), "nobody has it any more");
        let new = approved.member_id;
        assert_ne!(new, former);
        for household in [
            host.saved_household(),
            HouseholdDocumentMapper::read_household(&approved.documents),
        ] {
            let members = household.members.iter();
            let robins: Vec<_> = members.filter(|m| m.name == "Robin").collect();
            assert_eq!(robins.len(), 1);
            assert_eq!(robins[0].member_id, new);
            assert_eq!(household.members.len(), 2);
        }
    }

    #[test]
    fn own_device_waits_until_the_private_area_is_open() {
        let (host, guest) = pages();
        let code = host.page.invite_own_device().invitation_code;
        guest.ask(&code, "Laptop");
        let asked = next(&host.requests);
        host.page.session.forget_private_area();
        assert_eq!(
            host.page
                .confirm_join(asked.request_id, &guest.number())
                .unwrap(),
            ConfirmOutcome::PrivateAreaLocked
        );
        assert_eq!(host.page.show_devices().len(), 1);

        host.device
            .private_interactors(&host.page.session)
            .open_private_area(PIN)
            .unwrap();
        host.page
            .confirm_join(asked.request_id, &guest.number())
            .unwrap();
        assert_eq!(host.page.show_devices().len(), 2);
        assert!(matches!(next(&guest.answers), JoinAnswer::Approved(_)));
    }

    #[test]
    fn rejected_device_leaves_no_trace_and_the_code_is_worthless() {
        let (host, guest) = pages();
        let code = host.page.invite_person("Robin").invitation_code;
        guest.ask(&code, "Robin phone");
        let asked = next(&host.requests);
        host.page.reject_join(asked.request_id + 1);
        assert!(guest.answers.try_recv().is_err(), "another request");

        host.page.reject_join(asked.request_id);
        assert!(matches!(next(&guest.answers), JoinAnswer::Rejected(_)));
        assert_eq!(host.page.show_devices().len(), 1);
        assert_eq!(host.saved_household().members.len(), 1);
        let again = guest.page.join_with_code(&code, "Robin phone");
        assert_eq!(again, JoinOutcome::NotReachable);
    }

    #[test]
    fn a_person_that_cannot_be_saved_is_turned_away() {
        let (host, guest) = pages();
        let code = host.page.invite_person("Robin").invitation_code;
        guest.ask(&code, "Laptop");
        let asked = next(&host.requests);
        let areas = host.device.folder.path().join("areas");
        std::fs::remove_dir_all(&areas).unwrap();
        std::fs::write(&areas, b"in the way").unwrap();
        assert!(
            host.page
                .confirm_join(asked.request_id, &guest.number())
                .is_err()
        );
        assert!(matches!(next(&guest.answers), JoinAnswer::Rejected(_)));
        // Turned away for good: not even its key is known.
        assert_eq!(host.page.show_devices().len(), 1);
        assert_eq!(host.open_members(), 1);
        let restarted = Session::default();
        host.device.launch_app(&restarted).start();
        assert_eq!(restarted.read_known_devices().access.devices.len(), 1);
    }

    #[test]
    fn mistyped_code_is_noticed_without_the_network() {
        let (_, guest) = pages();
        let outcome = guest.page.join_with_code("not a code", "Laptop");
        assert_eq!(outcome, JoinOutcome::InvalidCode);
        assert!(
            guest
                .page
                .pending_join_approval
                .read_joining_device()
                .is_none()
        );
    }

    /// Remembers an invitation with the made-up offer.
    fn invite(open: &OpenHouseholdInvitations, created_at: Timestamp) -> u64 {
        open.remember_invitation(HouseholdInvitationFactory::create(
            HouseholdInvitationFactory::create_for_own_device(),
            made_up_offer().household_anchor,
            made_up_offer().added_by,
            SecretProvider::draw_invitation_secret(),
            SecretProvider::draw_comparison_nonce(),
            created_at,
        ))
    }

    fn receive(
        open: &OpenHouseholdInvitations,
        invitation_id: u64,
        request: JoinRequest,
    ) -> Option<ComparisonNonce> {
        let nonce = SecretProvider::draw_comparison_nonce();
        receive_join_request(open, invitation_id, request, nonce).map(|(_, nonce)| nonce)
    }

    #[test]
    fn request_needs_a_valid_invitation_that_is_not_taken() {
        let open = OpenHouseholdInvitations::default();
        assert_eq!(receive(&open, 1, join_request()), None, "no invitation");
        let expired = invite(&open, Timestamp { unix_millis: 0 });
        assert_eq!(receive(&open, expired, join_request()), None);
        let valid = invite(&open, ClockProvider::read_clock());
        assert_eq!(receive(&open, expired, join_request()), None, "too late");
        let own_nonce = open.read_open_invitation(valid).unwrap().nonce;
        assert_eq!(receive(&open, valid, join_request()), Some(own_nonce));
        assert_eq!(receive(&open, valid, join_request()), None, "taken");
    }

    #[test]
    fn new_invitation_forgets_a_waiting_request() {
        let (host, guest) = pages();
        let first = host.page.invite_own_device().invitation_code;
        guest.ask(&first, "Laptop");
        next(&host.requests);

        let second = host.page.invite_own_device().invitation_code;
        assert!(matches!(next(&guest.answers), JoinAnswer::Rejected(_)));
        guest.ask(&second, "Laptop");
        next(&host.requests);
    }

    /// Invites, joins and confirms. The new device only lacks its PIN.
    fn approved_pages(person: Option<&str>) -> (TestPage, TestPage) {
        let (host, guest) = pages();
        let invitation = match person {
            Some(name) => host.page.invite_person(name),
            None => host.page.invite_own_device(),
        };
        guest.ask(&invitation.invitation_code, "Laptop");
        host.page
            .confirm_join(next(&host.requests).request_id, &guest.number())
            .unwrap();
        (host, guest)
    }

    #[test]
    fn own_device_has_the_whole_household_after_a_restart() {
        let (host, guest) = approved_pages(None);
        let JoinAnswer::Approved(approved) = next(&guest.answers) else {
            panic!("rejected");
        };
        let shown = approved.household.clone();
        assert_eq!(shown.member_names, [draft().member_name]);

        let short = guest
            .page
            .finish_joining("12345", &approved.approval_id)
            .unwrap();
        assert_eq!(
            short,
            FinishOutcome::Invalid(vec![InputProblem::PinTooShort])
        );
        assert_eq!(
            guest
                .page
                .finish_joining(PIN, "an earlier approval")
                .unwrap(),
            FinishOutcome::Outdated,
            "an answer of another attempt saves nothing"
        );
        let id = &approved.approval_id;
        assert_eq!(
            guest.page.finish_joining(PIN, id).unwrap(),
            FinishOutcome::Outdated,
            "nobody accepted it"
        );
        assert!(!guest.page.session.is_open());
        assert_eq!(
            guest.page.accept_join_approval("an earlier approval"),
            AcceptOutcome::Outdated
        );
        assert_eq!(guest.page.accept_join_approval(id), AcceptOutcome::Accepted);
        let outcome = guest
            .page
            .finish_joining(PIN, &approved.approval_id)
            .unwrap();
        assert_eq!(outcome, FinishOutcome::Finished(shown));
        assert!(guest.page.session.is_private_area_open());
        assert!(guest.page.pending_join_approval.read_approval().is_none());
        let this = |page: &PairingInteractors| {
            let devices = page.show_devices();
            devices.into_iter().find(|device| device.is_this_device)
        };
        assert_eq!(this(&guest.page).unwrap().device_name, "Laptop");

        assert_eq!(guest.saved_household(), host.saved_household());
        let private = |test: &TestPage| {
            let keyring = test.page.session.read_open_household().keyring;
            keyring.personal_key_wrapped.area_id
        };
        assert_eq!(private(&guest), private(&host));
    }

    #[test]
    fn new_person_gets_a_private_area_of_their_own() {
        let (host, guest) = approved_pages(Some("Robin"));
        guest.finish();
        let household = guest.saved_household();
        let robin = household.members.iter().find(|m| m.name == "Robin");
        let private = household
            .areas
            .iter()
            .find(|area| area.member_id == robin.unwrap().member_id)
            .expect("the family area knows the new private area");
        let open = guest.page.session.read_open_household();
        assert_eq!(open.documents.len(), 3);
        assert_eq!(open.keyring.personal_key_wrapped.area_id, private.area_id);
        let host_keyring = host.page.session.read_open_household().keyring;
        assert_ne!(
            host_keyring.personal_key_wrapped.area_id, private.area_id,
            "nobody else's"
        );
        let background =
            |keyring: mentalibra_store::keys::Keyring| keyring.background.unwrap().area_key;
        let (mine, others) = (background(open.keyring), background(host_keyring));
        assert_ne!(mine.area_id, others.area_id);
        assert_ne!(mine.secret.expose(), others.secret.expose());
    }

    #[test]
    fn altered_or_foreign_approval_counts_as_a_rejection() {
        let (host, _) = pages();
        let secrets = SecretProvider::draw_device_secrets();
        let joining = JoinRequestFactory::create_device(secrets, "Laptop");
        let asked_as = joining.public_keys;
        let session = &host.page.session;
        let request = JoinRequestFactory::create(&joining, &offer(session, Ownership::OwnDevice));
        let open = || host.page.session.read_open_household();
        let before = session.read_known_devices();
        let addition = LogEntryFactory::create_addition(
            &request.device_name,
            request.public_keys,
            Ownership::OwnDevice,
            request.consent,
        );
        host.page.device_log_changes.write(vec![addition]).unwrap();
        let known = session.read_known_devices();
        let device_id = LogIdentifiers::device_id(&asked_as.endpoint);
        let device = HouseholdDevices::find_active(&known.access, device_id).unwrap();
        let JoinApproval::Approved(sealed) = JoinApprovalEnvelope::seal(open(), device, &known)
        else {
            panic!("rejected");
        };

        let pending = PendingJoinApproval::default();
        let receive = |sealed: &SealedJoinApproval| {
            let approval = JoinApproval::Approved(sealed.clone());
            matches!(
                receive_join_approval(&pending, &approval, &asked_as),
                JoinAnswer::Approved(_)
            )
        };
        assert!(!receive(&sealed), "nobody asked");
        pending.hold_joining_device(joining.clone());
        assert!(!receive(&sealed), "nobody agreed to an offer");
        for other in [
            made_up_offer(),
            offer(session, Ownership::NewPerson),
            JoinOffer {
                added_by: [9; 32],
                ..offer(session, Ownership::OwnDevice)
            },
            JoinOffer {
                household_anchor: EntryId([9; 32]),
                ..offer(session, Ownership::OwnDevice)
            },
        ] {
            pending.hold_offer(other);
            assert!(!receive(&sealed), "another offer: {other:?}");
        }
        pending.hold_offer(offer(session, Ownership::OwnDevice));
        assert!(receive(&sealed));

        let altered = |change: fn(&mut SealedJoinApproval)| {
            let mut altered = sealed.clone();
            change(&mut altered);
            altered
        };
        for (what, altered) in [
            ("area", altered(|s| s.areas[0].ciphertext[0] ^= 1)),
            ("key", altered(|s| s.keys[0].ciphertext[0] ^= 1)),
            ("missing key", altered(|s| drop(s.keys.remove(0)))),
            ("extra key", altered(|s| s.keys.push(s.keys[1].clone()))),
            ("no family area", altered(|s| drop(s.areas.remove(0)))),
            ("nothing", altered(|s| s.areas.clear())),
            (
                "log entry",
                altered(|s| *s.device_log.last_mut().unwrap() ^= 1),
            ),
            ("no log", altered(|s| s.device_log.clear())),
            ("decisions", altered(|s| s.decisions.clear())),
        ] {
            assert!(!receive(&altered), "{what}");
        }
        let mut without_this_device = sealed.clone();
        without_this_device.device_log = DeviceLogCodec::encode_log(&before.log);
        assert!(!receive(&without_this_device), "not in the log");
        pending.hold_joining_device(JoinRequestFactory::create_device(
            SecretProvider::draw_device_secrets(),
            "Tablet",
        ));
        assert!(!receive(&sealed), "another device");
        assert!(pending.read_approval().is_none());
    }

    #[test]
    fn answer_to_an_earlier_attempt_is_ignored() {
        let (host, guest) = pages();
        let first = host.page.invite_own_device().invitation_code;
        guest.ask(&first, "Laptop");
        next(&host.requests);
        // Typing a new code starts over, then the first invitation ends.
        guest
            .page
            .pending_join_approval
            .hold_joining_device(JoinRequestFactory::create_device(
                SecretProvider::draw_device_secrets(),
                "Laptop",
            ));
        let second = host.page.invite_own_device().invitation_code;
        assert!(
            guest
                .answers
                .recv_timeout(Duration::from_millis(500))
                .is_err()
        );
        guest.ask(&second, "Laptop");
        host.page.reject_join(next(&host.requests).request_id);
        assert!(matches!(next(&guest.answers), JoinAnswer::Rejected(_)));
    }

    #[test]
    fn a_new_device_starts_with_the_device_log_of_the_other() {
        for person in [None, Some("Robin")] {
            let (host, guest) = approved_pages(person);
            guest.finish();
            let known = guest.page.session.read_known_devices();
            assert_eq!(known, host.page.session.read_known_devices());
            assert_eq!(known.access.devices.len(), 2);
            let members: std::collections::BTreeSet<_> = known
                .access
                .devices
                .iter()
                .map(|device| device.member_id)
                .collect();
            assert_eq!(members.len(), if person.is_some() { 2 } else { 1 });

            let restarted = Session::default();
            guest.device.launch_app(&restarted).start();
            assert_eq!(restarted.read_known_devices(), known);
        }
    }

    #[test]
    fn a_suspended_device_lets_nobody_in() {
        let (host, guest) = pages();
        let code = host.page.invite_person("Robin").invitation_code;
        guest.ask(&code, "Laptop");
        let asked = next(&host.requests);
        suspend(&host.page.session);
        assert_eq!(
            host.page
                .confirm_join(asked.request_id, &guest.number())
                .unwrap(),
            ConfirmOutcome::Unavailable
        );
        assert!(matches!(next(&guest.answers), JoinAnswer::Rejected(_)));
        assert_eq!(host.page.show_devices().len(), 1);
    }

    #[test]
    fn a_device_that_cannot_be_logged_is_turned_away() {
        let (host, guest) = pages();
        let code = host.page.invite_person("Robin").invitation_code;
        guest.ask(&code, "Laptop");
        let asked = next(&host.requests);
        let file = host.device.folder.path().join("devices");
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert!(
            host.page
                .confirm_join(asked.request_id, &guest.number())
                .is_err()
        );
        assert!(matches!(next(&guest.answers), JoinAnswer::Rejected(_)));
        assert_eq!(host.page.show_devices().len(), 1);
        assert_eq!(host.open_members(), 1, "no person without a device");
    }

    /// The log was replaced, but its folder cannot be read to make that safe.
    /// Whoever counts after a restart must not hear a rejection.
    #[cfg(unix)]
    #[test]
    fn a_device_that_was_logged_despite_an_error_is_let_in() {
        use std::{fs, os::unix::fs::PermissionsExt};

        let (host, guest) = pages();
        let code = host.page.invite_person("Robin").invitation_code;
        guest.ask(&code, "Laptop");
        let asked = next(&host.requests);
        let folder = host.device.folder.path();
        let readable = fs::metadata(folder).unwrap().permissions();
        fs::set_permissions(folder, fs::Permissions::from_mode(0o300)).unwrap();
        let outcome = host.page.confirm_join(asked.request_id, &guest.number());
        fs::set_permissions(folder, readable).unwrap();
        assert!(matches!(outcome, Ok(ConfirmOutcome::Confirmed(_))));
        let device_id = guest.approved().device_id;

        let restarted = Session::default();
        host.device.launch_app(&restarted).start();
        let access = restarted.read_known_devices().access;
        assert!(HouseholdDevices::find_active(&access, device_id).is_some());
        assert_eq!(host.saved_household().members.len(), 2);
    }

    #[test]
    fn a_request_without_consent_is_refused() {
        let open = OpenHouseholdInvitations::default();
        let id = invite(&open, ClockProvider::read_clock());
        let mut request = join_request();
        request.consent[0] ^= 1;
        assert_eq!(receive(&open, id, request), None);
        assert!(receive(&open, id, join_request()).is_some(), "still free");
    }

    #[test]
    fn an_offer_by_the_sheet_is_no_invitation() {
        let (host, guest) = loopback_devices();
        let guest = TestPage::new(guest);
        let secret = SecretProvider::draw_invitation_secret();
        let mut offer = made_up_offer();
        offer.ownership = Ownership::WithSheet(SheetId::from_bytes([4; 16]));
        let nonce = SecretProvider::draw_comparison_nonce();
        host.open_rendezvous(
            1,
            &secret,
            &[],
            offer,
            NumberComparison::commit(&offer, &nonce),
            Arc::new(move |_, _| Reception::Held(nonce)),
        );
        let code = HouseholdInvitationCodec::encode_invitation_code(&secret);
        let outcome = guest.page.join_with_code(&code, "Laptop");
        assert_eq!(outcome, JoinOutcome::NotReachable);
        assert_eq!(guest.page.agree_to_offer(), AgreeOutcome::NotReachable);
    }

    #[test]
    fn only_the_shown_number_lets_a_device_in() {
        let (host, guest) = pages();
        let code = host.page.invite_own_device().invitation_code;
        guest.ask(&code, "Laptop");
        let id = next(&host.requests).request_id;
        let number = guest.number();
        assert_eq!(number.len(), 6);
        let wrong = if number == "000000" { "1" } else { "000000" };
        let confirm = |typed: &str| host.page.confirm_join(id, typed).unwrap();
        assert_eq!(confirm(wrong), ConfirmOutcome::WrongNumber(2));

        // A locked private area does not cost a try.
        host.page.session.forget_private_area();
        assert_eq!(confirm(wrong), ConfirmOutcome::PrivateAreaLocked);
        host.device
            .private_interactors(&host.page.session)
            .open_private_area(PIN)
            .unwrap();
        assert_eq!(confirm(""), ConfirmOutcome::WrongNumber(1));
        assert_eq!(host.page.show_devices().len(), 1);
        let grouped = format!("{} {}", &number[..3], &number[3..]);
        assert!(
            matches!(confirm(&grouped), ConfirmOutcome::Confirmed(added) if added.devices.len() == 2)
        );
        guest.finish();
    }

    #[test]
    fn the_third_wrong_number_turns_the_device_away() {
        let (host, guest) = pages();
        let code = host.page.invite_person("Robin").invitation_code;
        guest.ask(&code, "Laptop");
        let id = next(&host.requests).request_id;
        let confirm = |typed: &str| host.page.confirm_join(id, typed).unwrap();
        confirm("wrong");
        confirm("wrong");
        assert_eq!(confirm("wrong"), ConfirmOutcome::TooManyTries);
        assert!(matches!(next(&guest.answers), JoinAnswer::Rejected(_)));
        let late = confirm(&guest.number());
        assert_eq!(late, ConfirmOutcome::Outdated, "nobody was let in");
        assert_eq!(host.page.show_devices().len(), 1);
        let again = guest.page.join_with_code(&code, "Laptop");
        assert_eq!(again, JoinOutcome::NotReachable);
    }

    /// Somebody who saw the code is faster than the new device.
    #[test]
    fn a_faster_stranger_does_not_get_in() {
        let (host, stranger) = loopback_devices();
        let laptop = loopback_device_beside(&host);
        let host = TestPage::with_household(host);
        let (stranger, laptop) = (TestPage::new(stranger), TestPage::new(laptop));
        let code = host.page.invite_own_device().invitation_code;
        stranger.ask(&code, "Laptop");
        assert_eq!(laptop.ask(&code, "Laptop"), Some(AgreeOutcome::TurnedAway));
        let id = next(&host.requests).request_id;
        assert_eq!(laptop.number(), "", "there is nothing to type");
        let outcome = host.page.confirm_join(id, &laptop.number()).unwrap();
        assert_eq!(outcome, ConfirmOutcome::WrongNumber(2));
        host.page.reject_join(id);
        assert!(matches!(next(&stranger.answers), JoinAnswer::Rejected(_)));
        assert_eq!(host.page.show_devices().len(), 1);
    }

    /// Somebody who saw the code stands between both devices and passes the
    /// offer on.
    #[test]
    fn a_device_in_between_makes_the_numbers_differ() {
        let (host, inner) = loopback_devices();
        // Another network, where the new device can only find the stranger.
        let (outer, laptop) = loopback_devices();
        let (host, laptop) = (TestPage::with_household(host), TestPage::new(laptop));
        let code = host.page.invite_own_device().invitation_code;
        let secret = HouseholdInvitationCodec::decode_invitation_code(&code).unwrap();
        let own =
            JoinRequestFactory::create_device(SecretProvider::draw_device_secrets(), "Laptop");
        let call = inner
            .call_inviting_device(&secret, &own.device_secrets)
            .unwrap();
        let offer = call.offer;
        let nonce = SecretProvider::draw_comparison_nonce();
        outer.open_rendezvous(
            1,
            &secret,
            &[],
            offer,
            NumberComparison::commit(&offer, &nonce),
            Arc::new(move |_, _| Reception::Held(nonce)),
        );
        laptop.ask(&code, "Laptop");
        let request = JoinRequestFactory::create(&own, &offer);
        let held = call.send_request(&request, nonce).unwrap();
        let _hang_up = held.await_answer(|_| true);
        let id = next(&host.requests).request_id;
        let outcome = host.page.confirm_join(id, &laptop.number()).unwrap();
        assert_eq!(outcome, ConfirmOutcome::WrongNumber(2));
        assert_eq!(host.page.show_devices().len(), 1);
    }

    #[test]
    fn a_household_that_breaks_its_commitment_is_not_listened_to() {
        let (host, guest) = loopback_devices();
        let guest = TestPage::new(guest);
        let secret = SecretProvider::draw_invitation_secret();
        let nonce = SecretProvider::draw_comparison_nonce();
        host.open_rendezvous(
            1,
            &secret,
            &[],
            made_up_offer(),
            NonceCommitment([3; 32]),
            Arc::new(move |_, _| Reception::Held(nonce)),
        );
        let code = HouseholdInvitationCodec::encode_invitation_code(&secret);
        assert_eq!(guest.ask(&code, "Laptop"), Some(AgreeOutcome::Untrusted));
        host.send_rejection(1);
        let heard = guest.answers.recv_timeout(Duration::from_millis(300));
        assert!(heard.is_err());
        let pending = &guest.page.pending_join_approval;
        assert!(pending.read_joining_device().is_none());
    }

    /// It lets the device in rightfully, but shows another share than the one
    /// it committed to.
    #[test]
    fn an_approval_does_not_make_up_for_a_broken_commitment() {
        let (host, guest) = pages();
        let anchor = host.page.session.read_known_devices().log.household_anchor;
        let keyring = host.page.session.read_open_household().keyring;
        let offer = JoinOffer {
            household_anchor: anchor,
            added_by: keyring.device_secrets.public_keys().endpoint,
            ownership: Ownership::NewPerson,
        };
        let secret = SecretProvider::draw_invitation_secret();
        let nonce = SecretProvider::draw_comparison_nonce();
        let (sender, requests) = mpsc::channel();
        host.page.rendezvous.open_rendezvous(
            1,
            &secret,
            &[],
            offer,
            NonceCommitment([3; 32]),
            Arc::new(move |request, _| {
                sender.send(request).unwrap();
                Reception::Held(nonce)
            }),
        );
        let code = HouseholdInvitationCodec::encode_invitation_code(&secret);
        let page = &host.page;
        std::thread::scope(|scope| {
            scope.spawn(move || {
                let waiting = WaitingJoin {
                    request_id: 1,
                    invitation_id: 1,
                    request: next(&requests),
                    purpose: HouseholdInvitationFactory::create_for_person("Robin"),
                    number: ComparisonNumber {
                        digits: "012345".into(),
                    },
                    tries_left: 1,
                    expires_at: Timestamp { unix_millis: 0 },
                };
                page.invited_device.add(&waiting, None).unwrap();
            });
            assert_eq!(guest.ask(&code, "Laptop"), Some(AgreeOutcome::Untrusted));
        });
        assert_eq!(host.page.show_devices().len(), 2, "it was a real approval");
        assert!(guest.answers.try_recv().is_err());
        assert!(guest.page.pending_join_approval.read_approval().is_none());
    }

    #[test]
    fn an_approval_of_an_earlier_attempt_is_ignored() {
        let (host, guest) = pages();
        let code = host.page.invite_own_device().invitation_code;
        guest.ask(&code, "Laptop");
        let id = next(&host.requests).request_id;
        let number = guest.number();
        let device =
            JoinRequestFactory::create_device(SecretProvider::draw_device_secrets(), "Laptop");
        let pending = &guest.page.pending_join_approval;
        pending.hold_joining_device(device);
        // The new attempt hung up on the earlier one.
        let outcome = host.page.confirm_join(id, &number).unwrap();
        assert!(!matches!(outcome, ConfirmOutcome::Confirmed(_)));
        let heard = guest.answers.recv_timeout(Duration::from_millis(300));
        assert!(heard.is_err());
        assert!(pending.read_approval().is_none());
    }

    #[test]
    fn a_cancelled_attempt_saves_nothing() {
        let (host, guest) = approved_pages(None);
        let JoinAnswer::Approved(approved) = next(&guest.answers) else {
            panic!("rejected");
        };
        guest.page.cancel_joining();
        let id = &approved.approval_id;
        assert_eq!(guest.page.accept_join_approval(id), AcceptOutcome::Outdated);
        let outcome = guest.page.finish_joining(PIN, id).unwrap();
        assert_eq!(outcome, FinishOutcome::Outdated);
        assert!(!guest.page.session.is_open());
        assert_eq!(host.page.show_devices().len(), 2, "until it is removed");
    }

    #[test]
    fn whoever_cancels_while_waiting_hears_no_answer() {
        let (host, guest) = pages();
        let code = host.page.invite_own_device().invitation_code;
        guest.ask(&code, "Laptop");
        let id = next(&host.requests).request_id;
        guest.page.cancel_joining();
        host.page.reject_join(id);
        let heard = guest.answers.recv_timeout(Duration::from_millis(300));
        assert!(heard.is_err());
    }

    #[test]
    fn an_expired_invitation_lets_nobody_in() {
        let (host, guest) = pages();
        let code = host.page.invite_own_device().invitation_code;
        guest.ask(&code, "Laptop");
        let id = next(&host.requests).request_id;
        host.page.open_household_invitations.expire();
        // Neither a number nor the PIN helps any more.
        host.page.session.forget_private_area();
        let outcome = host.page.confirm_join(id, "wrong").unwrap();
        assert_eq!(outcome, ConfirmOutcome::Unavailable);
        assert!(matches!(next(&guest.answers), JoinAnswer::Rejected(_)));
        assert_eq!(host.page.show_devices().len(), 1);
    }

    /// Confirms with the right number while something else saves, and runs
    /// `meanwhile` once nothing can call the answer back any more.
    fn confirm_with(host: &TestPage, guest: &TestPage, meanwhile: impl FnOnce()) -> ConfirmOutcome {
        let id = next(&host.requests).request_id;
        let number = guest.number();
        let page = &host.page;
        let saving = page.session.wait_for_saving();
        std::thread::scope(|scope| {
            let confirming = scope.spawn(|| page.confirm_join(id, &number).unwrap());
            std::thread::sleep(Duration::from_millis(500));
            assert!(!confirming.is_finished());
            meanwhile();
            drop(saving);
            confirming.join().unwrap()
        })
    }

    #[test]
    fn a_private_area_may_lock_itself_while_a_device_is_confirmed() {
        let (host, guest) = pages();
        let code = host.page.invite_own_device().invitation_code;
        guest.ask(&code, "Laptop");
        let outcome = confirm_with(&host, &guest, || host.page.session.forget_private_area());
        assert!(matches!(outcome, ConfirmOutcome::Confirmed(_)));
        assert!(guest.approved().personal_key.is_some());
    }

    #[test]
    fn a_device_that_gives_up_meanwhile_is_in_but_unheard() {
        let (host, guest) = pages();
        let code = host.page.invite_own_device().invitation_code;
        guest.ask(&code, "Laptop");
        let outcome = confirm_with(&host, &guest, || {
            guest.page.cancel_joining();
            std::thread::sleep(Duration::from_millis(500));
        });
        let ConfirmOutcome::Unheard(added) = outcome else {
            panic!("{outcome:?}");
        };
        assert_eq!(added.devices, host.page.show_devices());
        assert_eq!(host.page.show_devices().len(), 2);
    }

    /// The approval arrives, but the device cannot use it.
    #[test]
    fn a_device_that_does_not_take_the_approval_is_in_but_unheard() {
        let (host, guest) = pages();
        let code = host.page.invite_own_device().invitation_code;
        guest.ask(&code, "Laptop");
        let pending = guest.page.pending_join_approval();
        let outcome = confirm_with(&host, &guest, || pending.hold_offer(made_up_offer()));
        assert!(matches!(outcome, ConfirmOutcome::Unheard(_)), "{outcome:?}");
        assert!(matches!(next(&guest.answers), JoinAnswer::Rejected(_)));
    }

    #[test]
    fn a_device_that_gave_up_before_is_not_let_in() {
        let (host, guest) = pages();
        let code = host.page.invite_person("Robin").invitation_code;
        guest.ask(&code, "Laptop");
        let id = next(&host.requests).request_id;
        guest.page.cancel_joining();
        std::thread::sleep(Duration::from_millis(500));
        let outcome = host.page.confirm_join(id, &guest.number()).unwrap();
        assert_eq!(outcome, ConfirmOutcome::Outdated);
        assert_eq!(host.page.show_devices().len(), 1);
        assert_eq!(host.open_members(), 1);
        let again = guest.page.join_with_code(&code, "Laptop");
        assert_eq!(again, JoinOutcome::NotReachable, "the invitation is used");
    }

    /// Somebody taps "no" while the answer is on its way to the page.
    #[test]
    fn an_approval_cancelled_while_it_is_announced_saves_nothing() {
        let (host, guest) = loopback_devices();
        let host = TestPage::with_household(host);
        let device = TestDevice::new();
        let page: Arc<OnceLock<PairingInteractors>> = Arc::default();
        let (sender, answers) = mpsc::channel();
        let announced = page.clone();
        let listeners = PairingListeners {
            on_join_request: Arc::new(drop),
            on_join_answer: Arc::new(move |answer| {
                announced.get().unwrap().cancel_joining();
                sender.send(answer).unwrap();
            }),
        };
        let session = Session::default();
        page.set(device.pairing_interactors(&session, guest, listeners))
            .unwrap();
        let page = page.get().unwrap();
        let code = host.page.invite_person("Robin").invitation_code;
        page.join_with_code(&code, "Laptop");
        let AgreeOutcome::Number(number) = page.agree_to_offer() else {
            panic!("no number");
        };
        let id = next(&host.requests).request_id;
        host.page.confirm_join(id, &number.digits).unwrap();
        let JoinAnswer::Approved(approved) = next(&answers) else {
            panic!("rejected");
        };
        let id = &approved.approval_id;
        assert_eq!(page.accept_join_approval(id), AcceptOutcome::Outdated);
        assert_eq!(
            page.finish_joining(PIN, id).unwrap(),
            FinishOutcome::Outdated
        );
        assert!(!device.folder.path().join("keyring").exists());
    }

    /// The private area locks itself between the check and the approval.
    #[test]
    fn an_own_device_gets_the_private_area_as_it_was_checked() {
        let (host, guest) = pages();
        let code = host.page.invite_own_device().invitation_code;
        guest.ask(&code, "Laptop");
        let id = next(&host.requests).request_id;
        let invitations = &host.page.open_household_invitations;
        let now = ClockProvider::read_clock();
        let waiting = invitations.take_request(id, now).unwrap();
        let private_area = host.page.session.read_open_household().into_private_area();
        let area_id = private_area.as_ref().unwrap().key.area_id;
        host.page.session.forget_private_area();
        assert!(
            host.page
                .session
                .read_open_household()
                .into_private_area()
                .is_none()
        );
        host.page
            .invited_device
            .add(&waiting, private_area)
            .unwrap();
        let approved = guest.approved();
        assert_eq!(approved.personal_key.unwrap().area_id, area_id);
        assert_eq!(approved.documents.len(), 2);
    }
}
