//! What the pairing pages can do.

use std::{fmt, path::Path, sync::Arc};

use mentalibra_core::{household::JoinRequest, household_document_mapper::HouseholdDocumentMapper};
use mentalibra_store::{
    area_store::AreaStore, household_file_provider::HouseholdFileProvider, keys::JoinApproval,
    save_error::SaveError, secret_provider::SecretProvider,
};
use mentalibra_sync::rendezvous_provider::{Reception, RendezvousProvider, RequestListener};
use serde::Serialize;

use crate::{
    area_changes::AreaChanges,
    clock_provider::ClockProvider,
    dialog::{DeviceSummary, JoinRequestSummary, ShareableHouseholdInvitation},
    household_devices::HouseholdDevices,
    household_invitation_codec::HouseholdInvitationCodec,
    household_invitation_rules::{HouseholdInvitationPurpose, HouseholdInvitationRules},
    household_invitations::HouseholdInvitations,
    join_approval_envelope::JoinApprovalEnvelope,
    join_rules::JoinRules,
    open_household_invitations::OpenHouseholdInvitations,
    pending_join_approval::PendingJoinApproval,
    session::Session,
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

/// Called from another thread when the network brings something.
#[derive(Clone)]
pub struct PairingListeners {
    /// A device wants to join. Somebody has to decide.
    pub on_join_request: Arc<dyn Fn(JoinRequestSummary) + Send + Sync>,
    /// The other device has decided about this one.
    pub on_join_answer: Arc<dyn Fn(JoinApproval) + Send + Sync>,
}

impl fmt::Debug for PairingListeners {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PairingListeners")
    }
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
    session: Session,
    listeners: PairingListeners,
}

impl PairingInteractors {
    /// Works on the household in `folder` that is open in `session`.
    pub fn new(
        folder: &Path,
        session: Session,
        rendezvous: RendezvousProvider,
        listeners: PairingListeners,
    ) -> Self {
        let rendezvous = Arc::new(rendezvous);
        let open_household_invitations = OpenHouseholdInvitations::default();
        let areas = AreaStore::new(HouseholdFileProvider::new(folder));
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
            area_changes: AreaChanges::new(session.clone(), areas),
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

    /// Invites another device of the member who uses this one.
    ///
    /// # Panics
    /// If the household is not open.
    pub fn invite_own_device(&self) -> ShareableHouseholdInvitation {
        self.invite(HouseholdInvitationRules::plan_own_device())
    }

    /// Invites somebody who is not in the household yet.
    ///
    /// # Panics
    /// If the household is not open.
    pub fn invite_person(&self, name: &str) -> ShareableHouseholdInvitation {
        self.invite(HouseholdInvitationRules::plan_new_person(name))
    }

    /// Asks the inviting device to let this one in. Takes up to half a minute
    /// if that device cannot be found.
    pub fn join_with_code(&self, invitation_code: &str, device_name: &str) -> JoinOutcome {
        let Ok(secret) = HouseholdInvitationCodec::decode_invitation_code(invitation_code) else {
            return JoinOutcome::InvalidCode;
        };
        let device_secrets = SecretProvider::draw_device_secrets();
        let device = JoinRules::compose_join_request(device_secrets, device_name);
        self.pending_join_approval
            .hold_joining_device(device.clone());
        let on_answer = self.listeners.on_join_answer.clone();
        match self
            .rendezvous
            .send_join_request(&secret, &device, move |answer| on_answer(answer))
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
    Some(JoinRules::summarize_join_request(&waiting))
}

#[cfg(test)]
mod tests {
    use std::{
        sync::mpsc::{self, Receiver},
        time::Duration,
    };

    use mentalibra_core::{
        area_codec::AreaCodec,
        household::{DevicePublicKeys, Household, Timestamp},
    };
    use mentalibra_store::{
        encryptor::Encryptor,
        key_wrapper::KeyWrapper,
        keys::{DeviceSecrets, SealedJoinApproval},
    };
    use mentalibra_sync::rendezvous_provider::test_data::loopback_devices;

    use super::*;
    use crate::{
        household_invitation_rules::Expired,
        qr_code::QrCode,
        setup_interactors::test_data::{PIN, TestDevice, draft},
    };

    /// The pairing page of one device with everything the network brought.
    struct TestPage {
        page: PairingInteractors,
        requests: Receiver<JoinRequestSummary>,
        answers: Receiver<JoinApproval>,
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
            let page =
                PairingInteractors::new(device.folder.path(), session, rendezvous, listeners);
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

    /// Opens the approval the way the new device will.
    fn opened_household(approval: &SealedJoinApproval, secrets: &DeviceSecrets) -> Household {
        let documents: Vec<_> = approval
            .keys
            .iter()
            .zip(&approval.areas)
            .map(|(wrapped, area)| {
                let key = KeyWrapper::unwrap_with_device(wrapped, &secrets.sealing).unwrap();
                AreaCodec::decode_area(&Encryptor::decrypt_area(&key, area).unwrap()).unwrap()
            })
            .collect();
        HouseholdDocumentMapper::read_household(&documents)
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

        let JoinApproval::Approved(approval) = next(&guest.answers) else {
            panic!("rejected");
        };
        assert_eq!(approval.areas.len(), 2);
        let device = guest
            .page
            .pending_join_approval
            .read_joining_device()
            .unwrap();
        let household = opened_household(&approval, &device.device_secrets);
        let found = HouseholdDevices::find(&household, &device.request.public_keys.endpoint);
        assert_eq!(found.unwrap().device_id, approval.device_id);
        assert_eq!(found.unwrap().member_id, approval.member_id);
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
    fn confirmed_person_becomes_a_member_and_gets_only_the_family_area() {
        let (host, guest) = pages();
        let code = host.page.invite_person("Robin").invitation_code;
        // Not needed for somebody new.
        host.page.session.forget_private_area();
        guest.page.join_with_code(&code, "Robin phone");
        let asked = next(&host.requests);
        assert_eq!(asked.person_name.as_deref(), Some("Robin"));
        host.page.confirm_join(asked.request_id).unwrap();

        let JoinApproval::Approved(approval) = next(&guest.answers) else {
            panic!("rejected");
        };
        let family = host.page.session.read_open_household().keyring.family_key;
        assert_eq!(approval.areas.len(), 1);
        assert_eq!(approval.areas[0].area_id, family.area_id);
        let household = host.saved_household();
        let robin = household.members.iter().find(|m| m.name == "Robin");
        assert_eq!(robin.unwrap().member_id, approval.member_id);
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
        assert!(matches!(next(&guest.answers), JoinApproval::Approved(_)));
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
        assert!(matches!(next(&guest.answers), JoinApproval::Rejected));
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
        assert!(matches!(next(&guest.answers), JoinApproval::Rejected));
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
            open.remember_invitation(HouseholdInvitationRules::create_invitation(
                HouseholdInvitationRules::plan_own_device(),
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
        assert!(matches!(next(&guest.answers), JoinApproval::Rejected));
        guest.page.join_with_code(&second, "Laptop");
        next(&host.requests);
    }
}
