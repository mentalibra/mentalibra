//! What the recovery sheet page can do.

use std::{
    fmt,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use mentalibra_core::{
    device_log::{JoinOffer, LogChange, Ownership},
    household::{DevicePublicKeys, SheetId, TestLine},
    household_document_mapper::HouseholdDocumentMapper,
};
use mentalibra_store::{
    area_store::AreaStore, device_log_store::DeviceLogStore,
    household_file_provider::HouseholdFileProvider, key_wrapper::KeyWrapper,
    keyring_protector::KeyringProtector, keys::JoinApproval, keystore_provider::KeystoreProvider,
    message_signer::MessageSigner, save_error::SaveError, secret_provider::SecretProvider,
};
use mentalibra_sync::rendezvous_provider::{RendezvousProvider, Verdict};
use serde::Serialize;

use crate::{
    area_changes::AreaChanges,
    clock_provider::ClockProvider,
    device_log_changes::{DeviceLogChanges, LogProblem},
    dialog::{DeviceSummary, RecoverySheet},
    family_key_rotation::FamilyKeyRotation,
    household_devices::HouseholdDevices,
    join_approval_envelope::JoinApprovalEnvelope,
    join_request_factory::JoinRequestFactory,
    join_rules::JoinRules,
    pairing_interactors::{ApprovedJoin, JoinAnswer},
    pending_join_approval::{ChosenNames, PendingJoinApproval},
    pending_sheet::{Mismatch, PendingSheet},
    recovered_device::{Admission, RecoveredDevice},
    recovery_approval_rules::RecoveryApprovalRules,
    recovery_code_factory::RecoveryCodeFactory,
    recovery_code_rules::{RecoveryCodeRules, Typo},
    recovery_sheet_rules::RecoverySheetRules,
    session::Session,
    sheet_layout::SheetLayout,
    sync_notices::SyncNotices,
    sync_queue::SyncQueue,
};

pub use mentalibra_core::household::{RESTORED_DEVICE_NAME, RESTORED_PERSON_NAME};

/// What became of typing a line of the sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum VerifyOutcome {
    /// The sheet is valid from now on and replaces an older one.
    Verified,
    /// The line with this number was not copied correctly.
    Typo(u8),
    /// The line belongs to another sheet.
    Mismatch,
    /// This device may not replace the sheet now.
    Unavailable,
}

/// What became of typing the code of a sheet on a new device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum RestoreOutcome {
    /// The answer comes later as a [`JoinAnswer`] with the same identifier.
    Waiting(String),
    /// These lines were not copied correctly. Nothing was sent.
    Typos(Vec<u8>),
    /// Another device waits with the same code, or there is no network.
    NotReachable,
}

/// The interactions of the recovery sheet page, and of recovering with it.
pub struct RecoveryInteractors {
    session: Session,
    rotation: FamilyKeyRotation,
    device_log_changes: DeviceLogChanges,
    area_changes: AreaChanges,
    pending: PendingSheet,
    rendezvous: RendezvousProvider,
    pending_join_approval: PendingJoinApproval,
    recovered_device: RecoveredDevice,
    on_join_answer: Arc<dyn Fn(JoinAnswer) + Send + Sync>,
    calling: AtomicBool,
}

impl fmt::Debug for RecoveryInteractors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RecoveryInteractors")
    }
}

impl RecoveryInteractors {
    /// Works on the household in `folder` once `session` is open. A device
    /// that recovers shares `pending_join_approval` with the pairing page and
    /// hears its answer through `on_join_answer`.
    #[expect(clippy::too_many_arguments, reason = "it puts its parts together")]
    pub fn new(
        folder: &Path,
        keystore: KeystoreProvider,
        session: Session,
        sync_queue: SyncQueue,
        notices: SyncNotices,
        rendezvous: RendezvousProvider,
        pending_join_approval: PendingJoinApproval,
        on_join_answer: Arc<dyn Fn(JoinAnswer) + Send + Sync>,
    ) -> Self {
        let files = HouseholdFileProvider::new(folder);
        let protector = KeyringProtector::new(keystore.clone());
        let device_log = DeviceLogStore::new(files.clone(), protector);
        Self {
            rotation: FamilyKeyRotation::new(
                folder,
                keystore.clone(),
                session.clone(),
                sync_queue.clone(),
                notices.clone(),
            ),
            device_log_changes: DeviceLogChanges::new(session.clone(), device_log),
            area_changes: AreaChanges::new(
                session.clone(),
                AreaStore::new(files),
                sync_queue.clone(),
                notices.clone(),
            ),
            recovered_device: RecoveredDevice::new(
                folder,
                keystore,
                session.clone(),
                sync_queue,
                notices,
            ),
            session,
            pending: PendingSheet::default(),
            rendezvous,
            pending_join_approval,
            on_join_answer,
            calling: AtomicBool::new(false),
        }
    }

    /// Whether "Today" suggests a new recovery sheet.
    pub fn advise_new_sheet(&self) -> bool {
        RecoverySheetRules::is_new_sheet_advised(&self.session.read_known_devices().access)
    }

    /// On a new device: waits until a device of the household calls the
    /// address of the sheet, for up to 20 minutes. Returns at once.
    pub fn restore_family_area(
        &self,
        lines: &[String],
        person_name: &str,
        device_name: &str,
    ) -> RestoreOutcome {
        let code = match RecoveryCodeRules::check_lines(lines) {
            Ok(code) => code,
            Err(typos) => return RestoreOutcome::Typos(typos),
        };
        let proof_key = KeyWrapper::derive_proof_key(&code);
        // Whoever knows the address of the sheet may hear the request, so it
        // carries neutral names. The chosen ones follow once the device joined.
        let device = JoinRequestFactory::create_device(
            SecretProvider::draw_device_secrets(),
            RESTORED_DEVICE_NAME,
        );
        let asked_as = device.public_keys;
        let names = ChosenNames {
            person_name: person_name.trim().to_owned(),
            device_name: device_name.trim().to_owned(),
        };
        self.pending_join_approval
            .hold_recovering_device(device.clone(), code, names);
        let (pending, on_join_answer) = (
            self.pending_join_approval.clone(),
            self.on_join_answer.clone(),
        );
        let on_approval = Arc::new(move |approval: JoinApproval| {
            match receive_recovery_approval(&pending, &approval, &asked_as) {
                Some(answer) => {
                    on_join_answer(answer);
                    Verdict::Accepted
                }
                None => Verdict::Foreign,
            }
        });
        let (pending, on_join_answer) = (
            self.pending_join_approval.clone(),
            self.on_join_answer.clone(),
        );
        let on_give_up = move || {
            if pending.discard_for(&asked_as) {
                on_join_answer(JoinAnswer::NotReachable(PendingJoinApproval::approval_id(
                    &asked_as,
                )));
            }
        };
        let waiting = self.rendezvous.wait_for_household(
            &proof_key,
            &device,
            RESTORED_PERSON_NAME,
            ClockProvider::read_clock(),
            on_approval,
            on_give_up,
        );
        match waiting {
            Ok(()) => RestoreOutcome::Waiting(PendingJoinApproval::approval_id(&asked_as)),
            Err(_) => {
                self.pending_join_approval.discard();
                RestoreOutcome::NotReachable
            }
        }
    }

    /// Stops waiting and forgets the keys and the code.
    pub fn cancel_restoring(&self) {
        self.rendezvous.stop_waiting();
        self.pending_join_approval.discard();
    }

    /// On a device of the household, after every sync and also while the app
    /// is locked: lets in a device that waits under the address of the valid
    /// sheet. Calls for up to 5 seconds, and never twice at once. The device
    /// that joined, once the answer arrived.
    pub fn approve_by_recovery_sheet(&self) -> Option<DeviceSummary> {
        if self.calling.swap(true, Ordering::SeqCst) {
            return None;
        }
        let approved = self.call_and_admit();
        self.calling.store(false, Ordering::SeqCst);
        approved
    }

    fn call_and_admit(&self) -> Option<DeviceSummary> {
        let open = self.session.read_syncable_household()?;
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        let known = self.session.read_known_devices();
        let this_device = open.keyring.device_id;
        HouseholdDevices::find_active(&known.access, this_device)?;
        // Only the sheet of the device log lets anybody in.
        let sheet = known.access.valid_sheet?.sheet;
        let proof_public_key = sheet.proof_public_key;
        let offer = JoinOffer {
            household_anchor: known.log.household_anchor,
            added_by: open.keyring.device_secrets.public_keys().endpoint,
            ownership: Ownership::WithSheet(sheet.sheet_id),
        };
        let call = self.rendezvous.call_recovering_device(
            &proof_public_key,
            &household.relay_urls,
            offer,
        )?;
        let checked = JoinRules::check_recovery_request(
            &call.request,
            &call.caller_endpoint,
            &proof_public_key,
            &offer,
        );
        if checked.is_err() {
            call.answer(&JoinApproval::Rejected);
            return None;
        }
        let Admission::Admitted(area, device) = self
            .recovered_device
            .admit(&call.request, &proof_public_key)
        else {
            call.answer(&JoinApproval::Rejected);
            return None;
        };
        let approval =
            JoinApprovalEnvelope::seal_family(&area, &device, &self.session.read_known_devices());
        let is_answered = call.answer(&approval);
        // The next key is for the new device, too, and all others hear of it.
        self.rotation.run();
        if !is_answered {
            return None;
        }
        let household =
            HouseholdDocumentMapper::read_household(std::slice::from_ref(&area.document));
        let access = self.session.read_known_devices().access;
        HouseholdDevices::list(&access, &household, this_device)
            .into_iter()
            .find(|summary| summary.device_id == device.device_id.to_string())
    }

    /// Draws a new sheet. Saves nothing: the sheet counts once a line of it
    /// was typed.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn create_recovery_sheet(&mut self) -> RecoverySheet {
        let digits = SecretProvider::draw_recovery_digits();
        let code = RecoveryCodeFactory::create(digits.as_slice());
        let now = ClockProvider::read_clock();
        let open = self.session.read_open_household();
        let sheet = KeyWrapper::create_sheet(&code);
        self.pending.hold_pending_sheet(code.clone(), sheet);
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        SheetLayout::compose(&household, &code, &sheet, now)
    }

    /// Lets a backup be told from one of an invented household.
    fn save_seal(&self, sheet_id: SheetId) -> Result<(), SaveError> {
        let anchor = self.session.read_known_devices().log.household_anchor;
        let Some(seal) = self.pending.seal_household(anchor) else {
            return Ok(());
        };
        let secrets = self.session.read_locked_keyring().device_secrets;
        let seal = MessageSigner::sign_seal(seal, anchor, sheet_id, &secrets.endpoint);
        let mut area = self.session.read_open_household().into_family_area();
        area.document = HouseholdDocumentMapper::write_sheet_seal(area.document, sheet_id, &seal);
        self.area_changes.commit(area)
    }

    /// Makes the new sheet valid if the line was copied from it.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn verify_test_line(&mut self, line: &TestLine) -> Result<VerifyOutcome, SaveError> {
        let line = match RecoveryCodeRules::check_line(line) {
            Ok(line) => line,
            Err(Typo { line_number }) => return Ok(VerifyOutcome::Typo(line_number)),
        };
        let sheet = match self.pending.compare_with_pending_sheet(&line) {
            Ok(sheet) => sheet,
            Err(Mismatch) => return Ok(VerifyOutcome::Mismatch),
        };
        // First, because a sheet without its seal opens no backup.
        self.save_seal(sheet.sheet_id)?;
        let change = LogChange::SheetReplaced(sheet);
        match self.device_log_changes.write(vec![change]) {
            Ok(()) => {}
            Err(LogProblem::Unavailable) => return Ok(VerifyOutcome::Unavailable),
            Err(LogProblem::Save(error)) => return Err(error),
        }
        // The sheet opens the household once a key was wrapped for it.
        self.rotation.run();
        self.pending.discard_pending_sheet();
        Ok(VerifyOutcome::Verified)
    }
}

/// Keeps an approval that passes the checks of the recovered device. `None`
/// lets the device wait for the next caller.
fn receive_recovery_approval(
    pending: &PendingJoinApproval,
    approval: &JoinApproval,
    asked_as: &DevicePublicKeys,
) -> Option<JoinAnswer> {
    let JoinApproval::Approved(sealed) = approval else {
        return None;
    };
    let device = pending.read_joining_device()?;
    let code = pending.read_recovery_code()?;
    let approved = JoinApprovalEnvelope::open(sealed, device.device_secrets).ok()?;
    if !RecoveryApprovalRules::check_approval(&approved, asked_as, &code) {
        return None;
    }
    let answer = ApprovedJoin::from((&approved, asked_as));
    pending
        .hold_approval_for(asked_as, approved)
        .then_some(JoinAnswer::Approved(answer))
}

/// The interactions on real files, with every object dropped in between.
#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, fs, path::PathBuf};

    use mentalibra_core::household::{CodeLine, RecoveryCode};
    use mentalibra_store::{keys::AreaKey, message_signer::MessageSigner};

    use super::*;
    use crate::{
        session::{KnownDevices, Session},
        setup_interactors::{UnlockOutcome, test_data::*},
    };

    fn recovery(device: &TestDevice, session: &Session) -> RecoveryInteractors {
        RecoveryInteractors::new(
            device.folder.path(),
            device.keystore.clone(),
            session.clone(),
            unheard_queue(),
            SyncNotices::default(),
            RendezvousProvider::new(),
            PendingJoinApproval::default(),
            Arc::new(|_| {}),
        )
    }

    /// A founded household and its open session.
    fn founded() -> (TestDevice, Session) {
        let device = TestDevice::new();
        let session = Session::default();
        device
            .launch_app(&session)
            .create_household(&draft(), PIN)
            .unwrap();
        (device, session)
    }

    fn unlock(device: &TestDevice) -> (UnlockOutcome, Session) {
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.start();
        (app.unlock_app(PIN).unwrap(), session)
    }

    fn test_line(line: &CodeLine) -> TestLine {
        TestLine {
            line_number: line.line_number,
            digits: line.digits.clone(),
        }
    }

    /// The family key that somebody with the sheet gets.
    fn open_with_sheet(session: &Session, sheet: RecoverySheet) -> Option<AreaKey> {
        let family = session.read_open_household().into_family_area();
        let valid = session.read_known_devices().access.valid_sheet?.sheet;
        let code = RecoveryCode { lines: sheet.lines };
        HouseholdDocumentMapper::read_family_key_updates(&family.document)
            .iter()
            .filter_map(|signed| MessageSigner::verify_key_update(signed).ok())
            .filter_map(|verified| verified.update.recovery)
            .filter(|(sheet_id, _)| *sheet_id == valid.sheet_id)
            .find_map(|(_, key)| KeyWrapper::unwrap_with_recovery_code(&code, &valid, &key).ok())
    }

    fn files(device: &TestDevice) -> BTreeMap<PathBuf, Vec<u8>> {
        let folder = device.folder.path();
        [folder.to_path_buf(), folder.join("areas")]
            .iter()
            .flat_map(|folder| fs::read_dir(folder).unwrap())
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_file())
            .map(|path| (path.clone(), fs::read(path).unwrap()))
            .collect()
    }

    #[test]
    fn creating_a_sheet_writes_nothing() {
        let (device, session) = founded();
        let before = files(&device);
        assert_eq!(before.len(), 6);
        let sheet = recovery(&device, &session).create_recovery_sheet();
        assert_eq!(sheet.household_name, draft().household_name);
        assert_eq!(sheet.lines.len(), 5);
        assert_eq!(files(&device), before);
        assert!(matches!(unlock(&device).0, UnlockOutcome::SheetMissing(_)));
    }

    #[test]
    fn verified_sheet_finishes_the_setup_and_opens_the_family_key() {
        let (device, session) = founded();
        let mut page = recovery(&device, &session);
        let sheet = page.create_recovery_sheet();
        assert_eq!(
            page.verify_test_line(&test_line(&sheet.lines[2])).unwrap(),
            VerifyOutcome::Verified
        );

        let (outcome, session) = unlock(&device);
        assert_eq!(outcome, UnlockOutcome::Ready(summary()));
        let open = session.read_open_household();
        let valid = session.read_known_devices().access.valid_sheet.unwrap();
        assert_eq!(valid.sheet.sheet_id.to_string(), sheet.sheet_id);
        assert_eq!(valid.created_by, open.keyring.device_id);
        let family_key = &open.keyring.family_key;
        let key = open_with_sheet(&session, sheet).unwrap();
        assert_eq!(key.secret.expose(), family_key.secret.expose());
    }

    #[test]
    fn wrong_lines_change_nothing_and_can_be_corrected() {
        let (device, session) = founded();
        let mut page = recovery(&device, &session);
        let old = page.create_recovery_sheet();
        let sheet = page.create_recovery_sheet();
        let before = files(&device);

        let mut typo = test_line(&sheet.lines[3]);
        typo.digits.pop();
        assert_eq!(
            page.verify_test_line(&typo).unwrap(),
            VerifyOutcome::Typo(4)
        );
        assert_eq!(
            page.verify_test_line(&test_line(&old.lines[0])).unwrap(),
            VerifyOutcome::Mismatch
        );
        assert_eq!(files(&device), before);
        assert_eq!(
            page.verify_test_line(&test_line(&sheet.lines[0])).unwrap(),
            VerifyOutcome::Verified
        );
    }

    #[test]
    fn confirmed_code_is_forgotten() {
        let (device, session) = founded();
        let mut page = recovery(&device, &session);
        let line = test_line(&page.create_recovery_sheet().lines[0]);
        page.verify_test_line(&line).unwrap();
        assert_eq!(
            page.verify_test_line(&line).unwrap(),
            VerifyOutcome::Mismatch
        );
    }

    #[test]
    fn line_can_be_typed_again_if_saving_fails() {
        let (device, session) = founded();
        let mut page = recovery(&device, &session);
        let line = test_line(&page.create_recovery_sheet().lines[0]);
        let file = device.folder.path().join("devices");
        let moved = device.folder.path().join("moved");
        fs::rename(&file, &moved).unwrap();
        fs::create_dir(&file).unwrap();
        assert!(page.verify_test_line(&line).is_err());

        fs::remove_dir(&file).unwrap();
        fs::rename(&moved, &file).unwrap();
        assert_eq!(
            page.verify_test_line(&line).unwrap(),
            VerifyOutcome::Verified
        );
        assert_eq!(unlock(&device).0, UnlockOutcome::Ready(summary()));
    }

    fn known_after_a_restart(device: &TestDevice) -> KnownDevices {
        let session = Session::default();
        device.launch_app(&session).start();
        session.read_known_devices()
    }

    #[test]
    fn a_sheet_without_its_seal_does_not_count() {
        let (device, session) = founded();
        let mut page = recovery(&device, &session);
        let line = test_line(&page.create_recovery_sheet().lines[0]);
        let areas = device.folder.path().join("areas");
        let moved = device.folder.path().join("moved");
        fs::rename(&areas, &moved).unwrap();
        fs::write(&areas, b"in the way").unwrap();
        assert!(page.verify_test_line(&line).is_err());
        fs::remove_file(&areas).unwrap();
        fs::rename(&moved, &areas).unwrap();
        let known = known_after_a_restart(&device);
        assert!(known.access.valid_sheet.is_none());

        let outcome = page.verify_test_line(&line).unwrap();
        assert_eq!(outcome, VerifyOutcome::Verified);
        let known = known_after_a_restart(&device);
        assert!(known.access.valid_sheet.is_some());
    }

    #[test]
    fn a_sheet_gets_its_key_later_if_the_keyring_cannot_be_saved() {
        let (device, session) = founded();
        let mut page = recovery(&device, &session);
        let sheet = page.create_recovery_sheet();
        let in_the_way = device.folder.path().join("keyring.new");
        fs::create_dir(&in_the_way).unwrap();
        page.verify_test_line(&test_line(&sheet.lines[0])).unwrap();
        fs::remove_dir(&in_the_way).unwrap();
        assert!(open_with_sheet(&session, sheet.clone()).is_none());

        page.rotation.catch_up();
        assert!(open_with_sheet(&session, sheet).is_some());
    }

    #[test]
    fn newer_sheet_replaces_the_older_one() {
        let (device, session) = founded();
        let mut page = recovery(&device, &session);
        let mut confirm = || {
            let sheet = page.create_recovery_sheet();
            page.verify_test_line(&test_line(&sheet.lines[0])).unwrap();
            sheet.sheet_id
        };
        let (_, newer) = (confirm(), confirm());
        let access = unlock(&device).1.read_known_devices().access;
        let valid = access.valid_sheet.unwrap().sheet;
        assert_eq!(valid.sheet_id.to_string(), newer);
    }

    #[test]
    fn a_suspended_device_does_not_replace_the_sheet() {
        let (device, session) = founded();
        let mut page = recovery(&device, &session);
        let line = test_line(&page.create_recovery_sheet().lines[0]);
        suspend(&session);
        let outcome = page.verify_test_line(&line).unwrap();
        assert_eq!(outcome, VerifyOutcome::Unavailable);
        assert!(matches!(unlock(&device).0, UnlockOutcome::SheetMissing(_)));
    }

    mod restoring {
        use std::{
            sync::mpsc::{self, Receiver},
            time::Duration,
        };

        use mentalibra_store::keys::SealedJoinApproval;
        use mentalibra_sync::rendezvous_provider::test_data::{
            loopback_device_beside, loopback_devices,
        };

        use super::*;
        use crate::{
            pairing_interactors::{FinishOutcome, PairingInteractors, PairingListeners},
            setup_interactors::StartOutcome,
        };

        /// A device of the household, locked, with a confirmed sheet.
        struct Household {
            /// Keeps the folder.
            _device: TestDevice,
            session: Session,
            page: RecoveryInteractors,
            lines: Vec<String>,
            /// A device outside the household on the same network.
            stranger: RendezvousProvider,
        }

        /// A new device that only knows the code.
        struct NewDevice {
            device: TestDevice,
            page: RecoveryInteractors,
            pairing: PairingInteractors,
            session: Session,
            answers: Receiver<JoinAnswer>,
        }

        fn devices() -> (Household, NewDevice) {
            devices_with(true)
        }

        /// With `locked`, the household device restarted and nobody typed
        /// its PIN. Otherwise its private area stays open.
        fn devices_with(locked: bool) -> (Household, NewDevice) {
            let (household_network, new_network) = loopback_devices();
            let (device, session) = founded();
            let mut sheets = recovery(&device, &session);
            let sheet = sheets.create_recovery_sheet();
            sheets
                .verify_test_line(&test_line(&sheet.lines[0]))
                .unwrap();
            let lines = sheet.lines.iter().map(|line| line.digits.clone()).collect();
            let session = if locked {
                let session = Session::default();
                assert_eq!(device.launch_app(&session).start(), StartOutcome::Locked);
                session
            } else {
                assert!(session.is_private_area_open());
                session
            };
            let stranger = loopback_device_beside(&household_network);
            let page = RecoveryInteractors::new(
                device.folder.path(),
                device.keystore.clone(),
                session.clone(),
                unheard_queue(),
                SyncNotices::default(),
                household_network,
                PendingJoinApproval::default(),
                Arc::new(|_| {}),
            );
            let household = Household {
                _device: device,
                session,
                page,
                lines,
                stranger,
            };

            (household, new_device(new_network))
        }

        fn new_device(network: RendezvousProvider) -> NewDevice {
            let device = TestDevice::new();
            let session = Session::default();
            let (sender, answers) = mpsc::channel();
            let on_join_answer: Arc<dyn Fn(JoinAnswer) + Send + Sync> =
                Arc::new(move |answer| sender.send(answer).unwrap());
            let listeners = PairingListeners {
                on_join_request: Arc::new(|_| {}),
                on_join_answer: on_join_answer.clone(),
            };
            let pairing =
                device.pairing_interactors(&session, RendezvousProvider::new(), listeners);
            let page = RecoveryInteractors::new(
                device.folder.path(),
                device.keystore.clone(),
                session.clone(),
                unheard_queue(),
                SyncNotices::default(),
                network,
                pairing.pending_join_approval(),
                on_join_answer,
            );
            NewDevice {
                device,
                page,
                pairing,
                session,
                answers,
            }
        }

        fn next<T>(receiver: &Receiver<T>) -> T {
            receiver.recv_timeout(Duration::from_secs(5)).unwrap()
        }

        fn count_devices(session: &Session) -> usize {
            session.read_known_devices().access.devices.len()
        }

        fn household_of(session: &Session) -> mentalibra_core::household::Household {
            let open = session.read_syncable_household().unwrap();
            HouseholdDocumentMapper::read_household(&open.documents)
        }

        #[test]
        fn a_new_sheet_is_advised_only_without_a_valid_one() {
            let (device, session) = founded();
            assert!(recovery(&device, &session).advise_new_sheet());
            let (household, _new) = devices_with(false);
            assert!(!household.page.advise_new_sheet());
            assert!(format!("{:?}", household.page).starts_with("RecoveryInteractors"));
        }

        #[test]
        fn today_tells_once_that_a_device_joined_with_the_sheet() {
            use crate::recovery_notice_interactors::RecoveryNoticeInteractors;

            let (household, new) = devices_with(false);
            let notices = || {
                RecoveryNoticeInteractors::new(
                    household._device.folder.path(),
                    household._device.keystore.clone(),
                    household.session.clone(),
                )
            };
            let first = notices().show_recovery_notices().unwrap();
            assert!(
                first.sheet_joins.is_empty() && !first.sheet_replaced,
                "the first look only takes note"
            );
            new.page
                .restore_family_area(&household.lines, "Robin", "Tablet");
            assert!(household.page.approve_by_recovery_sheet().is_some());

            let shown = notices().show_recovery_notices().unwrap();
            assert_eq!(shown.sheet_joins.len(), 1);
            assert_eq!(notices().show_recovery_notices().unwrap(), shown);
            let ids: Vec<String> = shown
                .sheet_joins
                .iter()
                .map(|device| device.device_id.clone())
                .collect();
            notices()
                .dismiss_recovery_notices(&ids, &[], shown.sheet_id.as_deref())
                .unwrap();
            assert!(
                notices()
                    .show_recovery_notices()
                    .unwrap()
                    .sheet_joins
                    .is_empty()
            );
            assert!(
                !fs::read(household._device.folder.path().join("notices"))
                    .unwrap()
                    .windows(6)
                    .any(|window| window == b"Tablet")
            );
        }

        #[test]
        fn a_new_device_joins_a_locked_household_with_the_code_alone() {
            let (household, new) = devices();
            let outcome = new
                .page
                .restore_family_area(&household.lines, "Robin", "Tablet");
            let device = new.pairing.pending_join_approval().read_joining_device();
            let attempt = PendingJoinApproval::approval_id(&device.unwrap().public_keys);
            assert_eq!(outcome, RestoreOutcome::Waiting(attempt));
            let joined = household.page.approve_by_recovery_sheet().expect("let in");
            // Whoever listens at the address of the sheet hears no names.
            assert_eq!(joined.device_name, RESTORED_DEVICE_NAME);
            assert_eq!(joined.member_name, RESTORED_PERSON_NAME);
            let JoinAnswer::Approved(approved) = next(&new.answers) else {
                panic!("not approved");
            };
            let mut names = approved.household.member_names.clone();
            names.sort();
            assert_eq!(names, ["Alex", RESTORED_PERSON_NAME]);

            let finished = new
                .pairing
                .finish_joining(PIN, &approved.approval_id)
                .unwrap();
            assert!(matches!(finished, FinishOutcome::Finished(_)));
            let open = new.session.read_open_household();
            let family = HouseholdDocumentMapper::read_household(&open.documents);
            let robin = family
                .members
                .iter()
                .find(|member| member.name == "Robin")
                .unwrap();
            // Its own new private area, nobody else's.
            let own_area = family
                .areas
                .iter()
                .find(|area| area.area_id == open.keyring.personal_key_wrapped.area_id)
                .unwrap();
            assert_eq!(own_area.member_id, robin.member_id);
            let access = new.session.read_known_devices().access;
            let listed = HouseholdDevices::list(&access, &family, open.keyring.device_id);
            let tablet = listed.iter().find(|device| device.is_this_device).unwrap();
            assert_eq!(tablet.device_name, "Tablet");
            assert_eq!(tablet.member_id, robin.member_id.to_string());
            assert!(
                new.pairing
                    .pending_join_approval()
                    .read_chosen_names()
                    .is_none()
            );
            drop(new.device);
        }

        #[test]
        fn an_open_private_area_of_a_person_with_the_same_name_never_arrives() {
            let (household, new) = devices_with(false);
            new.page
                .restore_family_area(&household.lines, "Alex", "Tablet");
            assert!(household.page.approve_by_recovery_sheet().is_some());
            assert!(matches!(next(&new.answers), JoinAnswer::Approved(_)));
            let approved = new.pairing.pending_join_approval().read_approval().unwrap();
            assert_eq!(approved.documents.len(), 1);
            let members = household_of(&household.session).members;
            assert_eq!(members.len(), 2, "a new person, even with the same name");
        }

        #[test]
        fn nobody_calls_the_address_of_a_replaced_sheet() {
            let (household, new) = devices_with(false);
            let mut sheets = recovery(&household._device, &household.session);
            let sheet = sheets.create_recovery_sheet();
            sheets
                .verify_test_line(&test_line(&sheet.lines[0]))
                .unwrap();
            new.page
                .restore_family_area(&household.lines, "Robin", "Tablet");
            assert!(household.page.approve_by_recovery_sheet().is_none());
            assert!(!matches!(
                new.answers.try_recv(),
                Ok(JoinAnswer::Approved(_))
            ));
            assert_eq!(count_devices(&household.session), 1);
        }

        #[test]
        fn the_same_sheet_still_works_after_the_key_was_rotated() {
            let (household, first) = devices_with(false);
            first
                .page
                .restore_family_area(&household.lines, "Robin", "Tablet");
            let joined = household.page.approve_by_recovery_sheet().unwrap();
            assert!(matches!(next(&first.answers), JoinAnswer::Approved(_)));
            let pairing = household._device.pairing_interactors(
                &household.session,
                RendezvousProvider::new(),
                PairingListeners {
                    on_join_request: Arc::new(|_| {}),
                    on_join_answer: Arc::new(|_| {}),
                },
            );
            let before = household.session.read_open_household().keyring.family_key;
            pairing.remove_devices(&[joined.device_id]).unwrap();
            let after = household.session.read_open_household().keyring.family_key;
            assert_ne!(before.version, after.version, "rotated");

            let second = new_device(household.stranger);
            second
                .page
                .restore_family_area(&household.lines, "Sam", "Laptop");
            assert!(household.page.approve_by_recovery_sheet().is_some());
            assert!(matches!(next(&second.answers), JoinAnswer::Approved(_)));
            let approved = second
                .pairing
                .pending_join_approval()
                .read_approval()
                .unwrap();
            assert_eq!(approved.family_key.version, after.version);
        }

        #[test]
        fn typos_are_named_and_nothing_is_sent() {
            let (household, new) = devices();
            let mut lines = household.lines.clone();
            lines.swap(0, 1);
            assert_eq!(
                new.page.restore_family_area(&lines, "Robin", "Tablet"),
                RestoreOutcome::Typos(vec![1, 2])
            );
            assert!(household.page.approve_by_recovery_sheet().is_none());
        }

        #[test]
        fn nobody_is_called_without_a_sheet() {
            let (household_network, _) = loopback_devices();
            let (device, session) = founded();
            let page = RecoveryInteractors::new(
                device.folder.path(),
                device.keystore.clone(),
                session,
                unheard_queue(),
                SyncNotices::default(),
                household_network,
                PendingJoinApproval::default(),
                Arc::new(|_| {}),
            );
            assert!(page.approve_by_recovery_sheet().is_none());
        }

        #[test]
        fn a_foreign_answer_leaves_the_new_device_waiting() {
            let (household, new) = devices();
            new.page
                .restore_family_area(&household.lines, "Robin", "Tablet");
            let access = household.session.read_known_devices().access;
            let sheet = access.valid_sheet.unwrap().sheet;
            let call = household
                .stranger
                .call_recovering_device(
                    &sheet.proof_public_key,
                    &[],
                    sheet_offer(&household.session),
                )
                .unwrap();
            assert!(!call.answer(&JoinApproval::Approved(SealedJoinApproval {
                keys: Vec::new(),
                areas: Vec::new(),
                device_log: Vec::new(),
                decisions: Vec::new(),
            })));
            assert!(
                new.answers
                    .recv_timeout(Duration::from_millis(300))
                    .is_err()
            );
            assert!(household.page.approve_by_recovery_sheet().is_some());
            assert!(matches!(next(&new.answers), JoinAnswer::Approved(_)));
        }

        #[test]
        fn a_cancelled_attempt_answers_nobody() {
            let (household, new) = devices();
            new.page
                .restore_family_area(&household.lines, "Robin", "Tablet");
            new.page.cancel_restoring();
            std::thread::sleep(Duration::from_millis(1_200));
            assert!(household.page.approve_by_recovery_sheet().is_none());
            assert!(new.answers.try_recv().is_err());
            assert_eq!(count_devices(&household.session), 1);
        }

        #[test]
        fn nobody_calling_in_time_is_reported() {
            let (household, new) = devices();
            new.page
                .restore_family_area(&household.lines, "Robin", "Tablet");
            assert!(matches!(next(&new.answers), JoinAnswer::NotReachable(_)));
            assert!(
                new.pairing
                    .pending_join_approval()
                    .read_joining_device()
                    .is_none()
            );
        }

        #[test]
        fn a_recovered_device_is_in_the_device_log_of_both() {
            let (household, new) = devices();
            new.page
                .restore_family_area(&household.lines, "Robin", "Tablet");
            assert!(household.page.approve_by_recovery_sheet().is_some());
            assert!(matches!(next(&new.answers), JoinAnswer::Approved(_)));
            let known = household.session.read_known_devices();
            assert_eq!(known.access.devices.len(), 2);
            let keyring = household.session.read_locked_keyring();
            assert_eq!(keyring.family_key.version, 3, "a key for both");
            let pending = new.pairing.pending_join_approval();
            assert_eq!(pending.read_approval().unwrap().known_devices, known);
        }

        #[test]
        fn a_sheet_that_is_not_in_the_device_log_lets_nobody_in() {
            let (household, new) = devices();
            let known = household.session.read_known_devices();
            let logged = known.access.valid_sheet.unwrap();
            let mut other_proof = logged;
            other_proof.sheet.proof_public_key = [1; 32];
            new.page
                .restore_family_area(&household.lines, "Robin", "Tablet");
            for sheet in [None, Some(other_proof)] {
                let mut altered = known.clone();
                altered.access.valid_sheet = sheet;
                household.session.install_known_devices(altered);
                assert!(household.page.approve_by_recovery_sheet().is_none());
            }
            let heard = new.answers.try_recv();
            assert!(
                matches!(heard, Err(_) | Ok(JoinAnswer::NotReachable(_))),
                "nobody even called"
            );
            assert_eq!(count_devices(&household.session), 1);
        }
    }
}
