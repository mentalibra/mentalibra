//! What the pairing pages can do.

use std::{fmt, path::Path, sync::Arc};

use mentalibra_core::{
    household::{AreaDocument, DeviceId, DevicePublicKeys, JoinRequest},
    household_document_mapper::HouseholdDocumentMapper,
};
use mentalibra_store::{
    area_store::AreaStore, household_file_provider::HouseholdFileProvider,
    household_store::HouseholdStore, keyring_protector::KeyringProtector,
    keyring_store::KeyringStore, keys::JoinApproval, keystore_provider::KeystoreProvider,
    save_error::SaveError, secret_provider::SecretProvider,
};
use mentalibra_sync::rendezvous_provider::{Reception, RendezvousProvider, RequestListener};
use serde::Serialize;

use crate::{
    area_changes::AreaChanges,
    clock_provider::ClockProvider,
    dialog::{
        DeviceSummary, HouseholdSummary, InputProblem, JoinRequestSummary,
        ShareableHouseholdInvitation,
    },
    family_key_rotation::{FamilyKeyRotation, RotationProblem},
    household_devices::HouseholdDevices,
    household_invitation_codec::HouseholdInvitationCodec,
    household_invitation_factory::HouseholdInvitationFactory,
    household_invitation_rules::{HouseholdInvitationPurpose, HouseholdInvitationRules},
    household_invitations::HouseholdInvitations,
    join_approval_envelope::JoinApprovalEnvelope,
    join_request_factory::JoinRequestFactory,
    join_rules::JoinRules,
    open_household_invitations::OpenHouseholdInvitations,
    pending_join_approval::{ApprovedDevice, PendingJoinApproval},
    private_area::PrivateArea,
    recovery_code_rules::RecoveryCodeRules,
    session::{OpenHousehold, Session},
    setup_rules::SetupRules,
    sync_notices::SyncNotices,
    sync_queue::SyncQueue,
    waiting_request::WaitingRequest,
};

/// What became of entering an invitation code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum JoinOutcome {
    /// Somebody decides on the other device now.
    RequestSent,
    /// A typing error, or no invitation code at all.
    InvalidCode,
    /// The other device was not found, or the invitation has ended.
    NotReachable,
}

/// What became of confirming a join request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum ConfirmOutcome {
    Confirmed(Vec<DeviceSummary>),
    /// An own device also gets the private area. Open it first, the request
    /// keeps waiting.
    PrivateAreaLocked,
}

/// What the other device decided about this one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum JoinAnswer {
    /// Choose an app PIN to finish.
    Approved(ApprovedJoin),
    /// Turned away, or the connection broke. A new code is needed.
    Rejected,
    /// Nobody of the household called in time (only with the recovery
    /// sheet). Opening the app on one of its devices helps.
    NotReachable,
}

/// The household a device may join, and which approval it came with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApprovedJoin {
    pub household: HouseholdSummary,
    /// The page hands it back with the PIN: only this approval is saved.
    pub approval_id: String,
}

impl ApprovedJoin {
    /// `asked_as` are the keys this device drew for the attempt.
    pub(crate) fn of(approved: &ApprovedDevice, asked_as: &DevicePublicKeys) -> Self {
        Self {
            household: summarize(&approved.documents),
            approval_id: PendingJoinApproval::approval_id(asked_as),
        }
    }
}

/// What became of finishing with an app PIN.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum FinishOutcome {
    Finished(HouseholdSummary),
    Invalid(Vec<InputProblem>),
    /// The page showed another household than the one approved now, or the
    /// approval is gone. Nothing was saved.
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

/// What the device page needs after an attempt to remove another device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum RemoveOutcome {
    Removed(Vec<DeviceSummary>),
    RecoveryCodeRequired,
    WrongRecoveryCode,
}

/// The interactions of the pairing pages.
#[derive(Debug)]
pub struct PairingInteractors {
    household_invitations: HouseholdInvitations,
    open_household_invitations: OpenHouseholdInvitations,
    waiting_request: WaitingRequest,
    pending_join_approval: PendingJoinApproval,
    rendezvous: Arc<RendezvousProvider>,
    area_changes: AreaChanges,
    family_key_rotation: FamilyKeyRotation,
    households: HouseholdStore,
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
        let keyrings = KeyringStore::new(files, KeyringProtector::new(keystore.clone()));
        Self {
            household_invitations: HouseholdInvitations::new(
                session.clone(),
                open_household_invitations.clone(),
                rendezvous.clone(),
            ),
            open_household_invitations,
            waiting_request: WaitingRequest::default(),
            pending_join_approval: PendingJoinApproval::default(),
            rendezvous,
            households: HouseholdStore::new(areas.clone(), keyrings),
            area_changes: AreaChanges::new(
                session.clone(),
                areas,
                sync_queue.clone(),
                notices.clone(),
            ),
            family_key_rotation: FamilyKeyRotation::new(
                folder,
                keystore,
                session.clone(),
                sync_queue,
                notices,
            ),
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
        HouseholdDevices::list(&household, open.keyring.device_id)
    }

    /// Removes a device and rotates the key. A legacy sheet needs its code once.
    pub fn remove_device(
        &self,
        device_id: &str,
        lines: Option<Vec<String>>,
    ) -> Result<RemoveOutcome, RotationProblem> {
        let target = DeviceId::parse(device_id).ok_or(RotationProblem::Unavailable)?;
        let code = match lines {
            Some(lines) => match RecoveryCodeRules::check_lines(&lines) {
                Ok(code) => Some(code),
                Err(_) => return Ok(RemoveOutcome::WrongRecoveryCode),
            },
            None => None,
        };
        match self.family_key_rotation.run(target, code.as_ref()) {
            Ok(()) => Ok(RemoveOutcome::Removed(self.show_devices())),
            Err(RotationProblem::RecoveryCodeRequired) => Ok(RemoveOutcome::RecoveryCodeRequired),
            Err(RotationProblem::WrongRecoveryCode) => Ok(RemoveOutcome::WrongRecoveryCode),
            Err(error) => Err(error),
        }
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

    /// Asks the inviting device to let this one in. Takes up to half a minute
    /// if that device cannot be found.
    pub fn join_with_code(&self, invitation_code: &str, device_name: &str) -> JoinOutcome {
        let Ok(secret) = HouseholdInvitationCodec::decode_invitation_code(invitation_code) else {
            return JoinOutcome::InvalidCode;
        };
        let device_secrets = SecretProvider::draw_device_secrets();
        let device = JoinRequestFactory::create(device_secrets, device_name);
        self.pending_join_approval
            .hold_joining_device(device.clone());
        let pending = self.pending_join_approval.clone();
        let on_join_answer = self.listeners.on_join_answer.clone();
        let asked_as = device.request.public_keys;
        let on_answer = move |approval: JoinApproval| {
            let current = pending.read_joining_device();
            // An answer to an earlier attempt concerns nobody any more.
            if current.is_some_and(|device| device.request.public_keys == asked_as) {
                on_join_answer(receive_join_approval(&pending, &approval, &asked_as));
            }
        };
        match self
            .rendezvous
            .send_join_request(&secret, &device, on_answer)
        {
            Ok(()) => JoinOutcome::RequestSent,
            Err(_) => JoinOutcome::NotReachable,
        }
    }

    /// Lets the waiting device into the household and sends it what it needs.
    /// A request that does not wait any more changes nothing.
    ///
    /// If saving fails, the device hears a rejection.
    ///
    /// # Panics
    /// If the household is not open.
    pub fn confirm_join(&self, request_id: u32) -> Result<ConfirmOutcome, SaveError> {
        let Some(waiting) = self.waiting_request.read(request_id) else {
            return Ok(ConfirmOutcome::Confirmed(self.show_devices()));
        };
        let is_open = self.session.is_private_area_open();
        if JoinRules::check_shared_areas(&waiting, is_open).is_err() {
            return Ok(ConfirmOutcome::PrivateAreaLocked);
        }
        let ids = SecretProvider::draw_joining_ids();
        let open = self.session.read_open_household();
        let (area, device) = HouseholdDevices::add(open, &waiting, &ids);
        if let Err(error) = self.area_changes.commit(area) {
            self.reject_join(request_id);
            return Err(error);
        }
        // Read again: the new device must find itself in the family area.
        let open = self.session.read_open_household();
        let approval = JoinApprovalEnvelope::seal(open, &device, &waiting.purpose);
        self.rendezvous.send_join_approval(&approval);
        self.close_invitation();
        Ok(ConfirmOutcome::Confirmed(self.show_devices()))
    }

    /// Turns the waiting device away. Its invitation is worthless afterwards.
    pub fn reject_join(&self, request_id: u32) {
        if self.waiting_request.read(request_id).is_some() {
            self.rendezvous.send_rejection();
            self.close_invitation();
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
    /// Saves only the approval the page showed, named by `approval_id`: an
    /// answer of an earlier attempt may have reached the page late.
    pub fn finish_joining(&self, pin: &str, approval_id: &str) -> Result<FinishOutcome, SaveError> {
        if let Err(problem) = SetupRules::check_pin(pin) {
            return Ok(FinishOutcome::Invalid(vec![problem]));
        }
        let Some(approved) = self.pending_join_approval.read_approval_of(approval_id) else {
            return Ok(FinishOutcome::Outdated);
        };
        let names = self.pending_join_approval.read_chosen_names();
        let (keys, mut documents) = PrivateArea::complete(approved, ClockProvider::read_clock());
        if let Some(names) = names {
            documents = PrivateArea::give_chosen_names(documents, &keys, &names);
        }
        let keyring = self
            .households
            .persist_household(pin, &keys, documents.clone())?;
        let summary = summarize(&documents);
        self.session.open_session(OpenHousehold {
            keyring,
            area_keys: vec![keys.family_key, keys.personal_key],
            documents,
        });
        self.pending_join_approval.discard();
        Ok(FinishOutcome::Finished(summary))
    }

    fn invite(&self, purpose: HouseholdInvitationPurpose) -> ShareableHouseholdInvitation {
        // A request for an earlier invitation ends with it.
        self.waiting_request.clear();
        self.household_invitations
            .create(purpose, self.request_listener())
    }

    fn close_invitation(&self) {
        self.open_household_invitations.close_invitation();
        self.waiting_request.clear();
    }

    /// Does not use `self`, as requests arrive on another thread while an
    /// interaction may be running.
    fn request_listener(&self) -> RequestListener {
        let open_invitations = self.open_household_invitations.clone();
        let waiting_request = self.waiting_request.clone();
        let on_join_request = self.listeners.on_join_request.clone();
        Arc::new(move |request| {
            match receive_join_request(&open_invitations, &waiting_request, request) {
                Some(summary) => {
                    on_join_request(summary);
                    Reception::Held
                }
                None => Reception::Refused,
            }
        })
    }
}

/// Keeps the request for the page to ask about, or refuses it with `None`.
fn receive_join_request(
    open_invitations: &OpenHouseholdInvitations,
    waiting_request: &WaitingRequest,
    request: JoinRequest,
) -> Option<JoinRequestSummary> {
    let invitation = open_invitations.read_open_invitation()?;
    let now = ClockProvider::read_clock();
    let valid = HouseholdInvitationRules::check_invitation(&invitation, now).ok()?;
    let waiting = waiting_request.hold(request, valid.purpose.clone()).ok()?;
    Some(JoinRequestSummary::from(&waiting))
}

/// Keeps an approval until the app PIN is chosen. One that cannot be opened
/// counts as a rejection: either way a new code is needed.
fn receive_join_approval(
    pending: &PendingJoinApproval,
    approval: &JoinApproval,
    asked_as: &DevicePublicKeys,
) -> JoinAnswer {
    let (JoinApproval::Approved(sealed), Some(device)) = (approval, pending.read_joining_device())
    else {
        return JoinAnswer::Rejected;
    };
    let Ok(approved) = JoinApprovalEnvelope::open(sealed, device.device_secrets) else {
        return JoinAnswer::Rejected;
    };
    let answer = ApprovedJoin::of(&approved, asked_as);
    if pending.hold_approval_for(asked_as, approved) {
        JoinAnswer::Approved(answer)
    } else {
        // A new attempt or a cancel came in between.
        JoinAnswer::Rejected
    }
}

pub(crate) fn summarize(documents: &[AreaDocument]) -> HouseholdSummary {
    HouseholdSummary::from(&HouseholdDocumentMapper::read_household(documents))
}

#[cfg(test)]
mod tests {
    use std::{
        sync::mpsc::{self, Receiver},
        time::Duration,
    };

    use mentalibra_core::household::{DevicePublicKeys, Household, RecoveryCode, Timestamp};
    use mentalibra_store::keys::SealedJoinApproval;
    use mentalibra_sync::rendezvous_provider::test_data::loopback_devices;

    use super::*;
    use crate::{
        household_invitation_rules::Expired,
        pending_join_approval::ApprovedDevice,
        qr_code::QrCode,
        setup_interactors::test_data::{PIN, TestDevice, draft},
    };

    /// The pairing page of one device with everything the network brought.
    struct TestPage {
        page: PairingInteractors,
        requests: Receiver<JoinRequestSummary>,
        answers: Receiver<JoinAnswer>,
        device: TestDevice,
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

    fn join_request() -> JoinRequest {
        JoinRequest {
            device_name: "Laptop".into(),
            public_keys: DevicePublicKeys {
                endpoint: [1; 32],
                sealing: [2; 32],
            },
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
        for (name, purpose) in [
            (None, HouseholdInvitationPurpose::OwnDevice),
            (Some(" Robin "), person),
        ] {
            let shown = invite(name);
            let remembered = page
                .open_household_invitations
                .read_open_invitation()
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
                        .read_open_invitation()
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
        assert_eq!(outcome, JoinOutcome::RequestSent);
        let asked = next(&host.requests);
        assert_eq!(asked.device_name, "Laptop");
        assert_eq!(asked.person_name, None);

        let outcome = host.page.confirm_join(asked.request_id).unwrap();
        let ConfirmOutcome::Confirmed(shown) = outcome else {
            panic!("{outcome:?}");
        };
        assert_eq!(shown.len(), 2);
        assert!(shown.iter().all(|d| d.member_name == draft().member_name));

        let approved = guest.approved();
        assert!(approved.personal_key.is_some());
        let household = HouseholdDocumentMapper::read_household(&approved.documents);
        let endpoint = approved.device_secrets.public_keys().endpoint;
        let found = HouseholdDevices::find(&household, &endpoint).unwrap();
        assert_eq!(found.device_id, approved.device_id);
        assert_eq!(found.member_id, approved.member_id);
        assert_eq!(host.saved_household(), household);

        let again = guest.page.join_with_code(&code, "Tablet");
        assert_eq!(again, JoinOutcome::NotReachable, "the invitation is used");
        assert_eq!(
            host.page.confirm_join(asked.request_id).unwrap(),
            ConfirmOutcome::Confirmed(shown),
            "a second tap changes nothing"
        );
    }

    #[test]
    fn removing_another_members_device_keeps_the_member_and_saves_who_removed_it() {
        let (host, guest) = pages();
        let code = host.page.invite_person("Robin").invitation_code;
        assert_eq!(
            guest.page.join_with_code(&code, "Laptop"),
            JoinOutcome::RequestSent
        );
        let asked = next(&host.requests);
        host.page.confirm_join(asked.request_id).unwrap();
        let guest = guest.approved();
        let this = host.page.session.read_open_household().keyring.device_id;
        assert!(host.page.remove_device(&this.to_string(), None).is_err());
        assert!(host.page.remove_device("invalid", None).is_err());

        let RemoveOutcome::Removed(shown) = host
            .page
            .remove_device(&guest.device_id.to_string(), None)
            .unwrap()
        else {
            panic!("device should be removed");
        };
        let saved = host.saved_household();
        assert_eq!(shown.len(), 1);
        assert!(shown[0].is_this_device);
        assert_eq!(saved.members.len(), 2);
        let removed = saved
            .devices
            .iter()
            .find(|d| d.device_id == guest.device_id)
            .unwrap();
        let removal = removed.removal.unwrap();
        let owner = saved.devices.iter().find(|d| d.device_id == this).unwrap();
        assert_eq!(removal.removed_by, owner.member_id);
        assert!(removal.removed_at.unix_millis > 0);
        assert!(
            host.page
                .remove_device(&guest.device_id.to_string(), None)
                .is_err()
        );
    }

    #[test]
    fn legacy_sheet_requires_its_five_lines_only_for_the_first_removal() {
        use crate::key_rotation_rules::KeyRotationRules;
        use mentalibra_store::key_wrapper::KeyWrapper;

        let (host, guest) = pages();
        let join = |guest: &TestPage| {
            let code = host.page.invite_person("Robin").invitation_code;
            guest.page.join_with_code(&code, "Laptop");
            host.page
                .confirm_join(next(&host.requests).request_id)
                .unwrap();
            guest.approved().device_id
        };
        let open = host.page.session.read_open_household();
        let code = crate::recovery_code_factory::RecoveryCodeFactory::create(
            &SecretProvider::draw_recovery_digits(),
        );
        let mut legacy = KeyWrapper::wrap_with_recovery_code(
            &code,
            &open.keyring.family_key,
            ClockProvider::read_clock(),
        );
        legacy.sealing_public_key = None;
        let mut area = open.into_family_area();
        area.document = HouseholdDocumentMapper::write_recovery_wrap(area.document, &legacy);
        host.page.area_changes.commit(area).unwrap();

        let id = join(&guest).to_string();
        assert_eq!(
            host.page.remove_device(&id, None).unwrap(),
            RemoveOutcome::RecoveryCodeRequired
        );
        assert_eq!(
            host.page
                .remove_device(&id, Some(vec!["0123".into()]))
                .unwrap(),
            RemoveOutcome::WrongRecoveryCode
        );
        let other_code = crate::recovery_code_factory::RecoveryCodeFactory::create(
            &SecretProvider::draw_recovery_digits(),
        );
        let lines =
            |code: &RecoveryCode| code.lines.iter().map(|line| line.digits.clone()).collect();
        assert_eq!(
            host.page
                .remove_device(&id, Some(lines(&other_code)))
                .unwrap(),
            RemoveOutcome::WrongRecoveryCode
        );
        assert_eq!(host.page.show_devices().len(), 2);

        assert!(matches!(
            host.page.remove_device(&id, Some(lines(&code))),
            Ok(RemoveOutcome::Removed(_))
        ));
        let assert_sheet = || {
            let area = host.page.session.read_open_household().into_family_area();
            let household =
                HouseholdDocumentMapper::read_household(std::slice::from_ref(&area.document));
            let mut sheet = household.recovery.clone().unwrap();
            let updates = HouseholdDocumentMapper::read_family_key_updates(&area.document);
            let (sheet_id, wrapped) = KeyRotationRules::select(
                &updates,
                &household,
                host.page.session.read_locked_keyring().family_key.version,
            )
            .unwrap()
            .recovery
            .clone()
            .unwrap();
            assert_eq!(sheet_id, sheet.sheet_id);
            sheet.rotated_key = Some(wrapped);
            assert_eq!(sheet.sheet_id, legacy.sheet_id);
            assert!(sheet.sealing_public_key.is_some());
            let opened = KeyWrapper::unwrap_with_recovery_code(&code, &sheet).unwrap();
            assert_eq!(opened.version, area.key.version);
            assert_eq!(opened.secret.expose(), area.key.secret.expose());
            opened.version
        };
        let first = assert_sheet();
        let second = join(&guest).to_string();
        assert!(matches!(
            host.page.remove_device(&second, None),
            Ok(RemoveOutcome::Removed(_))
        ));
        assert_eq!(assert_sheet(), first + 1);
    }

    #[test]
    fn a_failed_removal_can_be_retried() {
        let (host, guest) = pages();
        let code = host.page.invite_person("Robin").invitation_code;
        guest.page.join_with_code(&code, "Laptop");
        host.page
            .confirm_join(next(&host.requests).request_id)
            .unwrap();
        let id = guest.approved().device_id.to_string();

        let areas = host.device.folder.path().join("areas");
        let backup = host.device.folder.path().join("saved-areas");
        std::fs::rename(&areas, &backup).unwrap();
        std::fs::write(&areas, b"in the way").unwrap();
        assert!(matches!(
            host.page.remove_device(&id, None),
            Err(RotationProblem::Save(_))
        ));
        assert_eq!(host.page.show_devices().len(), 2);
        let keyring = host.page.session.read_locked_keyring();
        assert!(keyring.pending_family_key.is_none(), "no key was drawn yet");

        std::fs::remove_file(&areas).unwrap();
        std::fs::rename(&backup, &areas).unwrap();
        assert!(
            matches!(host.page.remove_device(&id, None), Ok(RemoveOutcome::Removed(devices)) if devices.len() == 1)
        );
        assert!(
            host.page
                .session
                .read_locked_keyring()
                .pending_family_key
                .is_none()
        );
    }

    #[test]
    fn confirmed_person_becomes_a_member_and_gets_only_the_family_area() {
        let (host, guest) = pages();
        let code = host.page.invite_person("Robin").invitation_code;
        // Not needed for somebody new.
        host.page.session.forget_private_area();
        guest.page.join_with_code(&code, "Robin phone");
        let asked = next(&host.requests);
        assert_eq!(asked.person_name.as_deref(), Some("Robin"));
        host.page.confirm_join(asked.request_id).unwrap();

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
    fn own_device_waits_until_the_private_area_is_open() {
        let (host, guest) = pages();
        let code = host.page.invite_own_device().invitation_code;
        guest.page.join_with_code(&code, "Laptop");
        let asked = next(&host.requests);
        host.page.session.forget_private_area();
        assert_eq!(
            host.page.confirm_join(asked.request_id).unwrap(),
            ConfirmOutcome::PrivateAreaLocked
        );
        assert_eq!(host.page.show_devices().len(), 1);

        host.device
            .private_interactors(&host.page.session)
            .open_private_area(PIN)
            .unwrap();
        host.page.confirm_join(asked.request_id).unwrap();
        assert_eq!(host.page.show_devices().len(), 2);
        assert!(matches!(next(&guest.answers), JoinAnswer::Approved(_)));
    }

    #[test]
    fn rejected_device_leaves_no_trace_and_the_code_is_worthless() {
        let (host, guest) = pages();
        let code = host.page.invite_person("Robin").invitation_code;
        guest.page.join_with_code(&code, "Robin phone");
        let asked = next(&host.requests);
        host.page.reject_join(asked.request_id + 1);
        assert!(guest.answers.try_recv().is_err(), "another request");

        host.page.reject_join(asked.request_id);
        assert!(matches!(next(&guest.answers), JoinAnswer::Rejected));
        assert_eq!(host.saved_household().devices.len(), 1);
        assert_eq!(host.saved_household().members.len(), 1);
        let again = guest.page.join_with_code(&code, "Robin phone");
        assert_eq!(again, JoinOutcome::NotReachable);
    }

    #[test]
    fn device_that_cannot_be_saved_is_turned_away() {
        let (host, guest) = pages();
        let code = host.page.invite_own_device().invitation_code;
        guest.page.join_with_code(&code, "Laptop");
        let asked = next(&host.requests);
        let areas = host.device.folder.path().join("areas");
        std::fs::remove_dir_all(&areas).unwrap();
        std::fs::write(&areas, b"in the way").unwrap();
        assert!(host.page.confirm_join(asked.request_id).is_err());
        assert!(matches!(next(&guest.answers), JoinAnswer::Rejected));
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

    #[test]
    fn request_needs_a_valid_invitation_and_nobody_waiting() {
        let open = OpenHouseholdInvitations::default();
        let waiting = WaitingRequest::default();
        let receive = || receive_join_request(&open, &waiting, join_request());
        let invite = |created_at| {
            open.remember_invitation(HouseholdInvitationFactory::create(
                HouseholdInvitationFactory::create_for_own_device(),
                SecretProvider::draw_invitation_secret(),
                created_at,
            ));
        };
        assert_eq!(receive(), None, "no invitation");
        invite(Timestamp { unix_millis: 0 });
        assert_eq!(receive(), None, "expired");
        invite(ClockProvider::read_clock());
        assert!(receive().is_some());
        assert_eq!(receive(), None, "one waits already");
    }

    #[test]
    fn new_invitation_forgets_a_waiting_request() {
        let (host, guest) = pages();
        let first = host.page.invite_own_device().invitation_code;
        guest.page.join_with_code(&first, "Laptop");
        next(&host.requests);

        let second = host.page.invite_own_device().invitation_code;
        assert!(matches!(next(&guest.answers), JoinAnswer::Rejected));
        guest.page.join_with_code(&second, "Laptop");
        next(&host.requests);
    }

    /// Invites, joins and confirms. The new device only lacks its PIN.
    fn approved_pages(person: Option<&str>) -> (TestPage, TestPage) {
        let (host, guest) = pages();
        let invitation = match person {
            Some(name) => host.page.invite_person(name),
            None => host.page.invite_own_device(),
        };
        guest
            .page
            .join_with_code(&invitation.invitation_code, "Laptop");
        host.page
            .confirm_join(next(&host.requests).request_id)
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
        assert!(!guest.page.session.is_open());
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
        let JoinAnswer::Approved(approved) = next(&guest.answers) else {
            panic!("rejected");
        };
        guest
            .page
            .finish_joining(PIN, &approved.approval_id)
            .unwrap();
        let household = guest.saved_household();
        let robin = household.members.iter().find(|m| m.name == "Robin");
        let private = household
            .areas
            .iter()
            .find(|area| area.member_id == robin.unwrap().member_id)
            .expect("the family area knows the new private area");
        let open = guest.page.session.read_open_household();
        assert_eq!(open.documents.len(), 2);
        assert_eq!(open.keyring.personal_key_wrapped.area_id, private.area_id);
        let host_keyring = host.page.session.read_open_household().keyring;
        assert_ne!(
            host_keyring.personal_key_wrapped.area_id, private.area_id,
            "nobody else's"
        );
    }

    #[test]
    fn altered_or_foreign_approval_counts_as_a_rejection() {
        let (host, _) = pages();
        let secrets = SecretProvider::draw_device_secrets();
        let joining = JoinRequestFactory::create(secrets, "Laptop");
        let asked_as = joining.request.public_keys;
        let waiting = WaitingRequest::default()
            .hold(
                joining.request.clone(),
                HouseholdInvitationPurpose::OwnDevice,
            )
            .unwrap();
        let open = || host.page.session.read_open_household();
        let ids = SecretProvider::draw_joining_ids();
        let (_, device) = HouseholdDevices::add(open(), &waiting, &ids);
        let JoinApproval::Approved(sealed) =
            JoinApprovalEnvelope::seal(open(), &device, &waiting.purpose)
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
        pending.hold_joining_device(joining);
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
        ] {
            assert!(!receive(&altered), "{what}");
        }
        pending.hold_joining_device(JoinRequestFactory::create(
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
        guest.page.join_with_code(&first, "Laptop");
        next(&host.requests);
        // Typing a new code starts over, then the first invitation ends.
        guest
            .page
            .pending_join_approval
            .hold_joining_device(JoinRequestFactory::create(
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
        guest.page.join_with_code(&second, "Laptop");
        host.page.reject_join(next(&host.requests).request_id);
        assert_eq!(next(&guest.answers), JoinAnswer::Rejected);
    }
}
