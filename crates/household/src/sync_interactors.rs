//! What the app does to keep the devices of a household in sync.

use std::{
    fmt,
    path::Path,
    sync::{Arc, Weak},
};

use mentalibra_core::{
    device_log::DeviceState, household_document_mapper::HouseholdDocumentMapper,
};
use mentalibra_store::{
    area_store::AreaStore, device_log_store::DeviceLogStore,
    household_file_provider::HouseholdFileProvider, keyring_protector::KeyringProtector,
    keystore_provider::KeystoreProvider,
};
use mentalibra_sync::sync_peer_provider::{SyncConnection, SyncPeerProvider};
use tracing::{debug, warn};

use crate::{
    area_changes::AreaChanges,
    device_log_changes::DeviceLogChanges,
    device_notice_rules::DeviceNoticeRules,
    device_sync::DeviceSync,
    dialog::{HouseholdSummary, SyncNoticeSummary},
    family_key_rotation::FamilyKeyRotation,
    partner_sync::PartnerSync,
    session::Session,
    sync_notices::SyncNotices,
    sync_queue::{SyncQueue, SyncTrigger},
    sync_rules::SyncRules,
    wake_signals::WakeSignals,
};

/// Called from another thread after another device has synced with this one.
pub type SyncListener = Arc<dyn Fn(HouseholdSummary) + Send + Sync>;

/// The interactions that run in the background, without a page of their own.
pub struct SyncInteractors {
    session: Session,
    peers: Arc<SyncPeerProvider>,
    device_sync: Arc<DeviceSync>,
    device_log_changes: DeviceLogChanges,
    rotation: FamilyKeyRotation,
    notices: SyncNotices,
    sync_queue: SyncQueue,
    wake_signals: WakeSignals,
    on_synced: SyncListener,
}

impl fmt::Debug for SyncInteractors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SyncInteractors")
    }
}

impl SyncInteractors {
    /// Works on the household in `folder` that is open in `session`.
    pub fn new(
        folder: &Path,
        keystore: KeystoreProvider,
        session: Session,
        peers: SyncPeerProvider,
        sync_queue: SyncQueue,
        notices: SyncNotices,
        on_synced: SyncListener,
    ) -> Self {
        let files = HouseholdFileProvider::new(folder);
        let areas = AreaStore::new(files.clone());
        let device_log = DeviceLogStore::new(files, KeyringProtector::new(keystore.clone()));
        let peers = Arc::new(peers);
        let rotation = FamilyKeyRotation::new(
            folder,
            keystore,
            session.clone(),
            sync_queue.clone(),
            notices.clone(),
        );
        let area_changes =
            AreaChanges::new(session.clone(), areas, sync_queue.clone(), notices.clone());
        let device_log_changes = DeviceLogChanges::new(session.clone(), device_log);
        end_connections_of_others(&session, &peers);
        follow_private_area(&session, &peers, &sync_queue);
        Self {
            device_sync: Arc::new(DeviceSync::new(
                session.clone(),
                peers.clone(),
                area_changes,
                device_log_changes.clone(),
                rotation.clone(),
                notices.clone(),
            )),
            device_log_changes,
            rotation,
            notices,
            session,
            peers,
            sync_queue,
            wake_signals: WakeSignals::default(),
            on_synced,
        }
    }

    /// Lets the other devices of the household reach this one. Does nothing
    /// without a household.
    pub fn start_answering(&self) {
        let Some(open) = self.session.read_syncable_household() else {
            return;
        };
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        let session = self.session.clone();
        // Not a strong one: the connections must not keep themselves alive.
        let device_sync = Arc::downgrade(&self.device_sync);
        let on_synced = self.on_synced.clone();
        let sync_queue = self.sync_queue.clone();
        self.peers.listen(
            &open.keyring.device_secrets.endpoint,
            &household.relay_urls,
            Arc::new(move |connection| {
                if let Some(summary) = answer_sync(&session, &device_sync, connection) {
                    on_synced(summary);
                }
            }),
            Arc::new(move || sync_queue.add(SyncTrigger::NetworkAvailable)),
        );
    }

    /// Android tells only the app that the network has changed. If that brings
    /// a new way to reach this device, a sync follows.
    pub fn check_network(&self) {
        self.peers.check_network();
    }

    /// Syncs with every other device that can be reached, one by one. Only
    /// the family area while the app is locked; `None` without a household.
    ///
    /// Before that, a change of the device log or the family key that was
    /// interrupted is finished. The app also starts a sync after unlocking.
    pub fn sync_changes(&self, trigger: SyncTrigger) -> Option<HouseholdSummary> {
        debug!("sync: {trigger:?}");
        self.session.read_syncable_household()?;
        if let Err(error) = self.device_log_changes.receive(Vec::new()) {
            warn!("the device log is still not saved: {error}");
        }
        self.rotation.catch_up();
        // The private area may have been closed until now.
        self.device_sync.hand_over_members();
        self.partner_sync().run();
        summarize(&self.session)
    }

    /// For whoever has to sync in the middle of something else.
    pub fn partner_sync(&self) -> PartnerSync {
        PartnerSync::new(
            self.session.clone(),
            self.device_sync.clone(),
            self.sync_queue.clone(),
            self.wake_signals.clone(),
        )
    }

    /// Which phones still have to be woken.
    pub fn wake_signals(&self) -> WakeSignals {
        self.wake_signals.clone()
    }

    /// What keeps the devices from staying in sync right now.
    pub fn list_notices(&self) -> Vec<SyncNoticeSummary> {
        let Some(open) = self.session.read_syncable_household() else {
            return Vec::new();
        };
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        let known = self.session.read_known_devices();
        let mut notices = DeviceNoticeRules::find_notices(&known, open.keyring.device_id);
        notices.extend(self.notices.list());
        notices
            .into_iter()
            .map(|notice| SyncNoticeSummary::from((notice, &known.access, &household)))
            .collect()
    }
}

/// Returns `None` if a stranger was refused. Dropping the connection ends it
/// before anything was sent.
fn answer_sync(
    session: &Session,
    device_sync: &Weak<DeviceSync>,
    connection: SyncConnection,
) -> Option<HouseholdSummary> {
    session.read_syncable_household()?;
    device_sync.upgrade()?.answer(connection)?;
    summarize(session)
}

/// Whoever is not active any more loses the connection at once, also in the
/// middle of a sync.
fn end_connections_of_others(session: &Session, peers: &Arc<SyncPeerProvider>) {
    // Not a strong one: the session must not keep the connections alive.
    let peers = Arc::downgrade(peers);
    session.listen_for_access(Arc::new(move |access| {
        let Some(peers) = peers.upgrade() else {
            return;
        };
        let devices = access.devices.iter();
        for device in devices.filter(|device| device.state != DeviceState::Active) {
            peers.disconnect(&device.public_keys.endpoint);
        }
    }));
}

/// Once the private area is closed, no sync sends anything of it any more:
/// every connection to another device of the same person ends, also in the
/// middle of an exchange. Another sync brings what may still be exchanged. Opening
/// it brings the rest.
fn follow_private_area(session: &Session, peers: &Arc<SyncPeerProvider>, sync_queue: &SyncQueue) {
    // Not a strong one: the session must not keep the connections alive.
    let peers = Arc::downgrade(peers);
    let sync_queue = sync_queue.clone();
    session.listen_for_private_area(Arc::new(move |session, is_open| {
        let Some(peers) = peers.upgrade() else {
            return;
        };
        if is_open || end_own_connections(session, &peers) {
            sync_queue.add(SyncTrigger::OpenAreasChanged);
        }
    }));
}

/// Returns whether there was one.
fn end_own_connections(session: &Session, peers: &SyncPeerProvider) -> bool {
    let this_device = session.read_locked_keyring().device_id;
    let access = session.read_known_devices().access;
    let own = SyncRules::list_own_devices(&access, this_device).into_iter();
    let ended = own.filter(|endpoint| peers.disconnect(endpoint));
    // Every one of them, not only the first.
    ended.count() > 0
}

fn summarize(session: &Session) -> Option<HouseholdSummary> {
    let open = session.read_syncable_household()?;
    let household = HouseholdDocumentMapper::read_household(&open.documents);
    Some(HouseholdSummary::from(&household))
}

/// A device in a household for the tests of whatever syncs.
#[cfg(test)]
pub(crate) mod test_data {
    use std::{
        sync::mpsc::{self, Receiver},
        time::Duration,
    };

    use automerge::{ROOT, ReadDoc, transaction::Transactable};
    use mentalibra_core::{
        device_log::{LogChange, Ownership},
        household::{AreaDocument, AreaId, DeviceId},
        number_comparison::ComparisonNumber,
    };
    use mentalibra_store::{
        keyring_protector::KeyringProtector,
        keyring_store::KeyringStore,
        keys::{JoinApproval, KeyedArea},
        secret_provider::SecretProvider,
    };
    use mentalibra_sync::sync_peer_provider::test_data::try_for_a_while;

    use super::*;
    use crate::{
        background_area::BackgroundArea,
        clock_provider::ClockProvider,
        household_devices::HouseholdDevices,
        household_invitation_rules::HouseholdInvitationPurpose,
        join_approval_envelope::JoinApprovalEnvelope,
        join_request_factory::JoinRequestFactory,
        log_entry_factory::LogEntryFactory,
        member_factory::MemberFactory,
        open_household_invitations::WaitingJoin,
        private_area::PrivateArea,
        session::OpenHousehold,
        setup_interactors::test_data::{PIN, TestDevice, draft, forge_entry, id_of, offer},
        sync_queue::{SyncPauses, SyncRequests},
    };

    /// A device of a household with everything it was told.
    pub(crate) struct TestHome {
        pub(crate) session: Session,
        pub(crate) sync: SyncInteractors,
        pub(crate) synced: Receiver<HouseholdSummary>,
        pub(crate) queue: SyncQueue,
        pub(crate) requests: SyncRequests,
        pub(crate) notices: SyncNotices,
        pub(crate) device: TestDevice,
    }

    impl TestHome {
        pub(crate) fn new(peers: SyncPeerProvider) -> Self {
            let device = TestDevice::new();
            let session = Session::default();
            let (sender, synced) = mpsc::channel();
            let on_synced = Arc::new(move |summary| {
                let _ = sender.send(summary);
            });
            let (queue, requests) = SyncQueue::new(SyncPauses {
                after_change: Duration::ZERO,
                without_trigger: Duration::ZERO,
            });
            let notices = SyncNotices::default();
            let folder = device.folder.path();
            let sync = SyncInteractors::new(
                folder,
                device.keystore.clone(),
                session.clone(),
                peers,
                queue.clone(),
                notices.clone(),
                on_synced,
            );
            Self {
                session,
                sync,
                synced,
                queue,
                requests,
                notices,
                device,
            }
        }

        pub(crate) fn founded(peers: SyncPeerProvider) -> Self {
            let home = Self::new(peers);
            home.device
                .launch_app(&home.session)
                .create_household(&draft(), PIN)
                .unwrap();
            home
        }

        /// A device that joined the household of `self`, without a network.
        pub(crate) fn invite(
            &self,
            peers: SyncPeerProvider,
            purpose: HouseholdInvitationPurpose,
        ) -> Self {
            let secrets = SecretProvider::draw_device_secrets();
            let waiting = WaitingJoin {
                expires_at: mentalibra_core::household::Timestamp { unix_millis: 0 },
                request_id: 1,
                invitation_id: 1,
                number: ComparisonNumber {
                    digits: String::new(),
                },
                tries_left: 1,
                request: JoinRequestFactory::create(
                    &JoinRequestFactory::create_device(secrets.clone(), "Another device"),
                    &offer(&self.session, Ownership::from(&purpose)),
                ),
                purpose,
            };
            let addition = LogEntryFactory::create_addition(
                &waiting.request.device_name,
                waiting.request.public_keys,
                Ownership::from(&waiting.purpose),
                waiting.request.consent,
            );
            self.log_changes().write(vec![addition]).unwrap();
            if let Some(member) = MemberFactory::create(&waiting) {
                let (mut area, _) = self.open_areas();
                area.document = HouseholdDocumentMapper::write_member(area.document, &member);
                self.changes().commit(area).unwrap();
            }
            let open = self.session.read_open_household();
            let known = self.session.read_known_devices();
            let device_id = id_of(&secrets);
            let device = HouseholdDevices::find_active(&known.access, device_id).unwrap();
            let approval = JoinApprovalEnvelope::seal(open, device, &known);
            let JoinApproval::Approved(sealed) = approval else {
                panic!("the device was approved");
            };
            let approved = JoinApprovalEnvelope::open(&sealed, secrets).unwrap();
            let known = approved.known_devices.clone();
            let (keys, documents) = PrivateArea::complete(approved, ClockProvider::read_clock());
            let joined = Self::new(peers);
            let keyring = joined
                .device
                .save_household(&keys, documents.clone(), &known);
            joined.session.install_known_devices(known);
            joined.session.open_session(OpenHousehold {
                keyring,
                area_keys: vec![keys.family_key, keys.personal_key.clone()],
                documents,
            });
            joined.background_area().prepare(&keys.personal_key);
            joined
        }

        pub(crate) fn background_area(&self) -> BackgroundArea {
            let files = HouseholdFileProvider::new(self.device.folder.path());
            let protector = KeyringProtector::new(self.device.keystore.clone());
            let keyrings = KeyringStore::new(files, protector);
            BackgroundArea::new(keyrings, self.areas(), self.session.clone())
        }

        pub(crate) fn log_changes(&self) -> DeviceLogChanges {
            self.device.log_changes(&self.session)
        }

        /// Like the device page.
        pub(crate) fn remove(&self, device_id: DeviceId) {
            self.device.remove_device(&self.session, device_id);
            self.rotation().run();
        }

        /// Whatever a changed app on this device could write.
        pub(crate) fn forge_entry(&self, change: LogChange) {
            let entry = forge_entry(&self.session, change);
            self.log_changes().receive(vec![entry]).unwrap();
        }

        /// What another device passes on about the devices.
        pub(crate) fn hear_from(&self, other: &TestHome) {
            let log = other.session.read_known_devices().log;
            let entries = log.entries.into_values().map(|entry| entry.signed);
            self.log_changes().receive(entries.collect()).unwrap();
        }

        pub(crate) fn changes(&self) -> AreaChanges {
            AreaChanges::new(
                self.session.clone(),
                self.areas(),
                self.queue.clone(),
                self.notices.clone(),
            )
        }

        pub(crate) fn areas(&self) -> AreaStore {
            AreaStore::new(HouseholdFileProvider::new(self.device.folder.path()))
        }

        pub(crate) fn rotation(&self) -> FamilyKeyRotation {
            FamilyKeyRotation::new(
                self.device.folder.path(),
                self.device.keystore.clone(),
                self.session.clone(),
                self.queue.clone(),
                self.notices.clone(),
            )
        }

        pub(crate) fn device_id(&self) -> DeviceId {
            self.session.read_locked_keyring().device_id
        }

        /// The family area and the private one.
        pub(crate) fn open_areas(&self) -> (KeyedArea, KeyedArea) {
            let keyring = self.session.read_locked_keyring();
            (
                self.open_area(keyring.family_key.area_id),
                self.open_area(keyring.personal_key_wrapped.area_id),
            )
        }

        pub(crate) fn open_area(&self, area_id: AreaId) -> KeyedArea {
            let open = self.session.read_syncable_household().unwrap();
            open.into_area(area_id).unwrap()
        }

        /// Also while the app is locked.
        pub(crate) fn note_in_background(&self, note: &str) {
            let keys = self.session.read_locked_keyring().background.unwrap();
            self.note(self.open_area(keys.area_key.area_id), note);
        }

        pub(crate) fn note(&self, mut area: KeyedArea, note: &str) {
            area.document.document.put(ROOT, note, true).unwrap();
            self.changes().commit(area).unwrap();
        }

        pub(crate) fn note_for_family(&self, note: &str) {
            self.note(self.open_areas().0, note);
        }

        pub(crate) fn note_in_private(&self, note: &str) {
            self.note(self.open_areas().1, note);
        }

        /// Whether a note is open here, and whether it lies on the disk.
        pub(crate) fn has_note(&self, note: &str) -> (bool, bool) {
            // Not in the middle of a change of key, like every other reader.
            let _saving = self.session.wait_for_saving();
            let open = self.session.read_open_household();
            let saved = self.areas().load_areas(&open.area_keys).unwrap();
            (contains(&open.documents, note), contains(&saved, note))
        }

        /// Syncs until every partner that is switched on was reached.
        pub(crate) fn sync_until(&self, is_done: impl Fn() -> bool) {
            try_for_a_while(|| {
                self.sync.sync_changes(SyncTrigger::Changed);
                is_done().then_some(())
            })
            .expect("the devices sync");
        }
    }

    pub(crate) fn contains(areas: &[AreaDocument], note: &str) -> bool {
        areas
            .iter()
            .any(|area| area.document.get(ROOT, note).unwrap().is_some())
    }

    pub(crate) const BOTH: (bool, bool) = (true, true);
    pub(crate) const NEITHER: (bool, bool) = (false, false);

    pub(crate) fn robin() -> HouseholdInvitationPurpose {
        HouseholdInvitationPurpose::NewPerson {
            name: "Robin".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeSet,
        sync::mpsc::{self},
        time::Duration,
    };

    use automerge::{ActorId, AutoCommit, ROOT, ReadDoc, transaction::Transactable};
    use mentalibra_core::{
        device_log::{LogChange, Ownership, RemovalDecisions, SignedEntry},
        household::{
            AreaDocument, DeviceId, DevicePublicKeys, FamilyKeyUpdate, MemberId, SignedKeyUpdate,
        },
        log_identifiers::LogIdentifiers,
        reminder::ReminderSources,
        responsibility::{OwnerPart, PartOwner},
        responsibility_draft::ResponsibilityDraft,
        responsibility_factory::ResponsibilityFactory,
        task_draft::{AssignmentScope, TaskDraft, TaskEntry},
        task_factory::TaskFactory,
        task_occurrences::TaskOccurrences,
        visibility::Visibility,
    };
    use mentalibra_store::{
        household_file_provider::HouseholdFileProvider, key_wrapper::KeyWrapper, keys::KeyedArea,
        message_signer::MessageSigner, reminder_store::ReminderStore,
        secret_provider::SecretProvider,
    };
    use mentalibra_sync::sync_peer_provider::{
        ExchangedAreas,
        test_data::{loopback_peers, try_for_a_while},
    };

    use super::{test_data::*, *};
    use crate::sync_rules::SyncRules;
    use crate::{
        clock_provider::ClockProvider,
        device_sync::list_entries,
        dialog::{
            AssignTaskOutcome, AssignmentInput, CreateResponsibilityOutcome, HandOverInput,
            HandOverOutcome, OccurrenceKey, OfferAnswerInput, OfferKind, OfferSummary,
            PartOwnerInput, PartOwnerName, ResponsibilityFilter, ResponsibilityInput,
            ResponsibilityOfferKey, ResponsibilityRow, ShowResponsibilityOutcome, SyncNoticeKind,
            TaskFilter, TaskInput, TaskOfferAnswerInput, TaskOfferKey, TaskOfferSummary,
            TodaySummary,
        },
        family_key_update_factory::FamilyKeyUpdateFactory,
        household_devices::HouseholdDevices,
        household_invitation_rules::HouseholdInvitationPurpose,
        household_persons::HouseholdPersons,
        household_reminders::HouseholdReminders,
        household_responsibilities::{ChangeResponsibilityOutcome, HouseholdResponsibilities},
        household_tasks::{ChangeTaskOutcome, HouseholdTasks},
        key_rotation_rules::KeyRotationRules,
        log_entry_factory::LogEntryFactory,
        private_reminders::PrivateReminders,
        responsibility_interactors::ResponsibilityInteractors,
        restored_household::RestoredHousehold,
        session::OpenHousehold,
        setup_interactors::{
            UnlockOutcome,
            test_data::{PIN, consent_with, draft, offer},
        },
        sync_notices::SyncNotice,
        task_interactors::{CreateTaskOutcome, TaskInteractors},
        today_interactors::TodayInteractors,
    };

    /// The phone confirms a recovery sheet. A new device restores with it
    /// as a person called like the phone's, finishes joining and syncs.
    #[test]
    fn a_device_recovered_with_the_sheet_syncs_only_the_family_area() {
        use mentalibra_core::household::TestLine;
        use mentalibra_sync::rendezvous_provider::test_data::loopback_devices;

        use crate::{
            pairing_interactors::{FinishOutcome, JoinAnswer, PairingListeners},
            pending_join_approval::PendingJoinApproval,
            recovery_interactors::{RecoveryInteractors, RestoreOutcome},
        };

        let mut peers = loopback_peers(2).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let tablet = TestHome::new(peers.next().unwrap());
        let (phone_network, tablet_network) = loopback_devices();
        let mut phone_recovery = RecoveryInteractors::new(
            phone.device.folder.path(),
            phone.device.keystore.clone(),
            phone.session.clone(),
            phone.queue.clone(),
            phone.notices.clone(),
            phone_network,
            PendingJoinApproval::default(),
            Arc::new(|_| {}),
        );
        let sheet = phone_recovery.create_recovery_sheet();
        phone_recovery
            .verify_test_line(&TestLine {
                line_number: sheet.lines[0].line_number,
                digits: sheet.lines[0].digits.clone(),
            })
            .unwrap();
        phone.note_in_private("diary");

        let (sender, answers) = mpsc::channel();
        let on_join_answer: Arc<dyn Fn(JoinAnswer) + Send + Sync> =
            Arc::new(move |answer| sender.send(answer).unwrap());
        let pairing = tablet.device.pairing_interactors(
            &tablet.session,
            mentalibra_sync::rendezvous_provider::RendezvousProvider::new(),
            PairingListeners {
                on_join_request: Arc::new(|_| {}),
                on_join_answer: on_join_answer.clone(),
            },
        );
        let tablet_recovery = RecoveryInteractors::new(
            tablet.device.folder.path(),
            tablet.device.keystore.clone(),
            tablet.session.clone(),
            tablet.queue.clone(),
            tablet.notices.clone(),
            tablet_network,
            pairing.pending_join_approval(),
            on_join_answer,
        );
        let lines: Vec<String> = sheet.lines.iter().map(|line| line.digits.clone()).collect();
        assert!(matches!(
            tablet_recovery.restore_family_area(&lines, "Alex", "Tablet"),
            RestoreOutcome::Waiting(_)
        ));
        assert!(phone_recovery.approve_by_recovery_sheet().is_some());
        let JoinAnswer::Approved(shown) = answers.recv_timeout(Duration::from_secs(5)).unwrap()
        else {
            panic!("not approved");
        };
        assert!(matches!(
            pairing.finish_joining(PIN, &shown.approval_id).unwrap(),
            FinishOutcome::Finished(_)
        ));

        for home in [&phone, &tablet] {
            home.sync.start_answering();
        }
        phone.note_for_family("milk");
        tablet.note_for_family("bread");
        tablet.note_in_private("own");
        phone.sync_until(|| tablet.has_note("milk") == BOTH && phone.has_note("bread") == BOTH);
        assert_eq!(tablet.has_note("diary"), NEITHER);
        assert_eq!(phone.has_note("own"), NEITHER);
        // The chosen names arrived with the sync, not with the request.
        let seen =
            mentalibra_core::household_document_mapper::HouseholdDocumentMapper::read_household(
                &phone.session.read_open_household().documents,
            );
        let access = phone.session.read_known_devices().access;
        let listed = HouseholdDevices::list(&access, &seen, phone.device_id());
        assert!(listed.iter().any(|device| device.device_name == "Tablet"));
        assert!(
            !seen
                .members
                .iter()
                .any(|member| member.name == crate::recovery_interactors::RESTORED_PERSON_NAME)
        );
    }

    #[test]
    fn every_device_gets_what_it_may_see() {
        let mut peers = loopback_peers(3).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let laptop = phone.invite(peers.next().unwrap(), HouseholdInvitationPurpose::OwnDevice);
        let robin = phone.invite(peers.next().unwrap(), robin());
        for home in [&phone, &laptop, &robin] {
            home.sync.start_answering();
        }
        phone.note_for_family("milk");
        phone.note_in_private("diary");
        laptop.note_in_private("letter");
        robin.note_for_family("bread");
        robin.note_in_private("secret");

        phone.sync_until(|| laptop.has_note("diary") == BOTH && robin.has_note("milk") == BOTH);
        assert_eq!(phone.has_note("letter"), BOTH);
        assert_eq!(phone.has_note("bread"), BOTH);
        for note in ["diary", "letter"] {
            assert_eq!(robin.has_note(note), NEITHER);
        }
        for home in [&phone, &laptop] {
            assert_eq!(home.has_note("secret"), NEITHER);
        }

        // The laptop joined before Robin did, and hears about it only now.
        let summary = laptop.synced.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(summary.household_name, draft().household_name);
        let members = laptop
            .sync
            .sync_changes(SyncTrigger::Scheduled)
            .unwrap()
            .member_names;
        assert!(members.contains(&"Robin".to_owned()), "{members:?}");
    }

    #[test]
    fn a_removed_device_can_no_longer_sync_with_either_remaining_device() {
        let mut peers = loopback_peers(3).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let removed = phone.invite(peers.next().unwrap(), HouseholdInvitationPurpose::OwnDevice);
        let laptop = phone.invite(peers.next().unwrap(), robin());
        for home in [&phone, &removed, &laptop] {
            home.sync.start_answering();
        }
        phone.note_for_family("before removal");
        phone.sync_until(|| {
            removed.has_note("before removal") == BOTH && laptop.has_note("before removal") == BOTH
        });
        let removed_ring = removed.session.read_locked_keyring();
        phone.remove(removed_ring.device_id);
        let rotated = phone.session.read_open_household().into_family_area();
        let issued = &read_updates(&rotated.document)[0];
        assert!(
            !issued
                .devices
                .iter()
                .any(|(id, _)| *id == removed_ring.device_id)
        );
        for (_, package) in &issued.devices {
            assert!(
                mentalibra_store::key_wrapper::KeyWrapper::unwrap_with_device(
                    package,
                    &removed_ring.device_secrets.sealing,
                )
                .is_err()
            );
        }
        let mut locked = laptop.device.launch_app(&laptop.session);
        assert!(matches!(
            locked.start(),
            crate::setup_interactors::StartOutcome::Locked
        ));
        phone.note_for_family("after removal");
        phone.sync_until(|| {
            laptop.session.read_locked_keyring().family_key.version == rotated.key.version
        });
        assert!(matches!(
            locked.unlock_app(PIN).unwrap(),
            crate::setup_interactors::UnlockOutcome::SheetMissing(_)
        ));
        phone.sync_until(|| laptop.has_note("after removal") == BOTH);
        assert_eq!(removed.has_note("after removal"), NEITHER);
        let laptop_key = laptop.session.read_locked_keyring().family_key;
        assert_eq!(laptop_key.version, rotated.key.version);
        assert_eq!(laptop_key.secret.expose(), rotated.key.secret.expose());
        assert_eq!(
            laptop.areas().load_area(&removed_ring.family_key).err(),
            Some(mentalibra_core::household::StoreProblem::AreaDamaged(
                laptop_key.area_id
            ))
        );

        removed.note_for_family("from removed device");
        removed.sync.sync_changes(SyncTrigger::Scheduled);
        for home in [&phone, &laptop] {
            assert_eq!(home.has_note("from removed device"), NEITHER);
        }
        laptop.note_for_family("from remaining device");
        laptop.sync_until(|| phone.has_note("from remaining device") == BOTH);
        assert_eq!(removed.has_note("from remaining device"), NEITHER);
    }

    #[test]
    fn a_removed_device_with_the_highest_version_does_not_block_the_others() {
        let mut peers = loopback_peers(3).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let laptop = phone.invite(peers.next().unwrap(), HouseholdInvitationPurpose::OwnDevice);
        let lost = phone.invite(peers.next().unwrap(), robin());
        phone.sync.start_answering();
        laptop.sync.start_answering();
        phone.note_for_family("ready");
        phone.sync_until(|| laptop.has_note("ready") == BOTH);
        let lost_id = lost.session.read_locked_keyring().device_id;
        phone.remove(lost_id);

        // The laptop was offline and still took this from the lost device.
        let (mut area, _) = laptop.open_areas();
        let signed = sign_update(&lost, |update| update.version = u32::MAX);
        area.document =
            HouseholdDocumentMapper::write_family_key_update(area.document, lost_id, &signed);
        laptop.changes().commit(area).unwrap();

        laptop.note_for_family("from the laptop");
        let family_key = |home: &TestHome| home.session.read_locked_keyring().family_key;
        phone.sync_until(|| {
            let (one, two) = (family_key(&phone), family_key(&laptop));
            phone.has_note("from the laptop") == BOTH
                && one.version == 4
                && two.version == 4
                && one.secret.expose() == two.secret.expose()
        });
    }

    #[test]
    fn a_device_that_joins_after_a_removal_agrees_on_the_family_key() {
        let mut peers = loopback_peers(3).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let removed = phone.invite(peers.next().unwrap(), robin());
        phone.remove(removed.device_id());

        let laptop = phone.invite(peers.next().unwrap(), HouseholdInvitationPurpose::OwnDevice);
        phone.sync.start_answering();
        laptop.sync.start_answering();
        phone.note_for_family("from the phone");
        laptop.note_for_family("from the laptop");
        let family_key = |home: &TestHome| home.session.read_locked_keyring().family_key;
        phone.sync_until(|| {
            let (one, two) = (family_key(&phone), family_key(&laptop));
            laptop.has_note("from the phone") == BOTH
                && phone.has_note("from the laptop") == BOTH
                && one.version == two.version
                && one.secret.expose() == two.secret.expose()
        });
        let settled = family_key(&phone).version;
        phone.note_for_family("later");
        phone.sync_until(|| laptop.has_note("later") == BOTH);
        assert_eq!(family_key(&phone).version, settled, "no endless rotation");
        assert_eq!(family_key(&laptop).version, settled, "no endless rotation");
    }

    #[test]
    fn concurrent_removals_converge_without_either_removed_recipient() {
        let mut peers = loopback_peers(4).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let laptop = phone.invite(peers.next().unwrap(), HouseholdInvitationPurpose::OwnDevice);
        let first = phone.invite(peers.next().unwrap(), robin());
        let second = phone.invite(peers.next().unwrap(), robin());
        phone.sync.start_answering();
        laptop.sync.start_answering();
        phone.note_for_family("ready");
        phone.sync_until(|| laptop.has_note("ready") == BOTH);

        let first_id = first.session.read_locked_keyring().device_id;
        let second_id = second.session.read_locked_keyring().device_id;
        phone.remove(first_id);
        laptop.remove(second_id);
        phone.sync_until(|| {
            let one = phone.session.read_locked_keyring().family_key;
            let two = laptop.session.read_locked_keyring().family_key;
            one.version == 6
                && one.version == two.version
                && one.secret.expose() == two.secret.expose()
        });
        let area = phone.session.read_open_household().into_family_area();
        let updates = read_updates(&area.document).into_iter();
        let best: Vec<_> = updates
            .filter(|update| update.version == area.key.version)
            .collect();
        assert!(!best.is_empty());
        for update in best {
            let mut reached: Vec<_> = update.devices.iter().map(|(id, _)| *id).collect();
            reached.sort();
            let mut remaining = [phone.device_id(), laptop.device_id()];
            remaining.sort();
            assert_eq!(reached, remaining);
        }
    }

    #[test]
    fn device_that_is_switched_off_does_not_stop_the_others() {
        let mut peers = loopback_peers(3).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let _off = phone.invite(peers.next().unwrap(), HouseholdInvitationPurpose::OwnDevice);
        let robin = phone.invite(peers.next().unwrap(), robin());
        phone.sync.start_answering();
        robin.sync.start_answering();
        phone.note_for_family("milk");
        phone.sync_until(|| robin.has_note("milk") == BOTH);
    }

    #[test]
    fn debug_output_names_the_type() {
        let home = TestHome::new(loopback_peers(1).remove(0));
        assert_eq!(format!("{:?}", home.sync), "SyncInteractors");
    }

    #[test]
    fn closed_private_area_is_left_out() {
        let mut peers = loopback_peers(2).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let laptop = phone.invite(peers.next().unwrap(), HouseholdInvitationPurpose::OwnDevice);
        phone.sync.start_answering();
        laptop.sync.start_answering();
        phone.note_in_private("diary");
        phone.note_for_family("milk");
        let private = laptop.open_areas().1;
        laptop.session.forget_private_area();
        phone.sync_until(|| laptop.has_note("milk") == BOTH);
        assert!(!laptop.session.is_private_area_open());

        // Closed while the other device was still sending.
        laptop
            .changes()
            .commit_received(private, phone.device_id())
            .unwrap();
        assert!(!laptop.session.is_private_area_open());
    }

    /// The two devices of Alex created their background area on their own.
    #[test]
    fn a_background_area_reaches_the_own_devices_even_while_they_are_locked() {
        let (phone, laptop, robin) = trio();
        phone.note_in_background("account");
        laptop.note_in_background("calendar");
        phone.sync_until(|| {
            laptop.has_note("account") == BOTH && phone.has_note("calendar") == BOTH
        });
        for home in [&phone, &laptop] {
            assert_eq!(home.notices.list(), []);
        }

        // Started again, nobody has typed the PIN yet.
        let mut app = laptop.device.launch_app(&laptop.session);
        app.start();
        let holds = |home: &TestHome, note| {
            let open = home.session.read_syncable_household().unwrap();
            contains(&open.documents, note)
        };
        assert!(holds(&laptop, "account"));
        laptop.note_in_background("while locked");
        phone.note_in_background("progress");
        phone.note_in_private("diary");
        phone.sync_until(|| holds(&laptop, "progress") && holds(&phone, "while locked"));
        assert!(!laptop.session.is_open());
        assert!(!holds(&laptop, "diary"));

        app.unlock_app(PIN).unwrap();
        for note in ["account", "calendar", "while locked", "progress"] {
            assert_eq!(laptop.has_note(note), BOTH, "{note}");
            assert_eq!(robin.has_note(note), NEITHER, "{note}");
        }
    }

    /// Robin has got hold of everything there is to know about the area.
    #[test]
    fn the_keys_of_a_background_area_do_not_open_the_way_to_it() {
        let (phone, laptop, robin) = trio();
        phone.note_in_background("account");
        let exchange = |thief: &TestHome| {
            let endpoint = phone.session.read_locked_keyring().device_secrets;
            let endpoint = endpoint.public_keys().endpoint;
            let peers = &thief.sync.peers;
            let connection = peers.connect(&endpoint).unwrap();
            let log = thief.session.read_known_devices().log;
            peers.exchange_entries(&connection, list_entries(&log));
            let keys = phone.session.read_locked_keyring().background.unwrap();
            let mut stolen = phone.open_area(keys.area_key.area_id);
            stolen.document =
                HouseholdDocumentMapper::write_background_document(keys.area_key.area_id);
            let document = &mut stolen.document.document;
            document.put(ROOT, "trap", true).unwrap();
            let exchanged = peers.exchange_areas(connection, vec![stolen], Arc::new(|| true));
            exchanged.is_ok_and(|exchanged| {
                let changed = exchanged.changed.into_iter();
                let changed: Vec<AreaDocument> = changed.map(|area| area.document).collect();
                contains(&changed, "account")
            })
        };
        assert!(!exchange(&robin));
        assert_eq!(phone.has_note("trap"), NEITHER);

        // The own laptop gets it like this, until it is removed.
        assert!(exchange(&laptop));
        phone.remove(laptop.device_id());
        phone.note_in_background("after removal");
        assert!(!exchange(&laptop));
    }

    /// Locks the phone while the laptop is allowed to go on. Returns what the
    /// laptop still got.
    fn exchange_while_locking(phone: &TestHome, laptop: &TestHome) -> Option<ExchangedAreas> {
        let secrets = phone.session.read_locked_keyring().device_secrets;
        let endpoint = secrets.public_keys().endpoint;
        let peers = &laptop.sync.peers;
        let connection = peers.connect(&endpoint).unwrap();
        let log = laptop.session.read_known_devices().log;
        peers.exchange_entries(&connection, list_entries(&log));
        let session = phone.session.clone();
        // Asked once both have agreed on the private area, before any of it
        // is on its way.
        let lock = Arc::new(move || {
            session.forget_private_area();
            true
        });
        let private = laptop.open_areas().1;
        peers.exchange_areas(connection, vec![private], lock).ok()
    }

    #[test]
    fn locking_ends_an_exchange_of_the_private_area() {
        let (phone, laptop, robin) = trio();
        phone.note_in_private("diary");
        laptop.note_in_private("letter");
        while phone.requests.wait_for_next() != Some(SyncTrigger::Scheduled) {}
        assert!(exchange_while_locking(&phone, &laptop).is_none());

        // What needs no PIN goes on, starting at once.
        assert_eq!(
            phone.requests.wait_for_next(),
            Some(SyncTrigger::OpenAreasChanged)
        );
        let family = phone.session.read_open_household().into_family_area();
        phone.note(family, "milk");
        phone.note_in_background("account");
        phone.sync_until(|| laptop.has_note("account") == BOTH && robin.has_note("milk") == BOTH);
        assert_eq!(laptop.has_note("milk"), BOTH);
        assert_eq!(laptop.has_note("diary"), NEITHER);

        // The rest follows as soon as the area is open again.
        while phone.requests.wait_for_next() != Some(SyncTrigger::Scheduled) {}
        let mut page = phone.device.private_interactors(&phone.session);
        page.open_private_area(PIN).unwrap();
        assert_eq!(
            phone.requests.wait_for_next(),
            Some(SyncTrigger::OpenAreasChanged)
        );
        assert_eq!(phone.has_note("letter"), NEITHER);
        phone.sync_until(|| laptop.has_note("diary") == BOTH && phone.has_note("letter") == BOTH);
    }

    /// The news of the removal arrives in the middle of another sync.
    #[test]
    fn locking_also_ends_the_exchange_of_a_device_that_was_removed() {
        let mut peers = loopback_peers(3).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let mut invite =
            || phone.invite(peers.next().unwrap(), HouseholdInvitationPurpose::OwnDevice);
        let (laptop, tablet) = (invite(), invite());
        phone.sync.start_answering();
        laptop.sync.start_answering();
        let secrets = phone.session.read_locked_keyring().device_secrets;
        let to_phone = secrets.public_keys().endpoint;
        let connect = || laptop.sync.peers.connect(&to_phone).ok();
        let connection = try_for_a_while(connect).unwrap();
        // The phone does not know it yet.
        tablet.remove(laptop.device_id());
        laptop.hear_from(&tablet);
        assert!(!is_active(&laptop, laptop.device_id()));
        laptop.session.forget_private_area();
        assert!(!laptop.sync.peers.disconnect(&to_phone), "it has ended");
        drop(connection);
    }

    #[test]
    fn locking_leaves_the_devices_of_others_connected() {
        let (phone, laptop, robin) = trio();
        let endpoint = |home: &TestHome| {
            let secrets = home.session.read_locked_keyring().device_secrets;
            secrets.public_keys().endpoint
        };
        let to_robin = phone.sync.peers.connect(&endpoint(&robin)).unwrap();
        while phone.requests.wait_for_next() != Some(SyncTrigger::Scheduled) {}
        phone.note_in_background("account");
        phone.note_for_family("milk");
        while phone.requests.wait_for_next() != Some(SyncTrigger::Scheduled) {}
        phone.session.forget_private_area();
        // Nothing was cut off, so nothing has to be made up for.
        assert_eq!(phone.requests.wait_for_next(), Some(SyncTrigger::Scheduled));
        assert!(!phone.sync.peers.disconnect(&endpoint(&laptop)));
        let synced = phone.sync.device_sync.answer(to_robin).unwrap();
        let family = phone.session.read_locked_keyring().family_key.area_id;
        assert_eq!(synced, [family]);
    }

    #[test]
    fn stranger_gets_no_answer() {
        let mut peers = loopback_peers(2).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let laptop = phone.invite(peers.next().unwrap(), HouseholdInvitationPurpose::OwnDevice);
        phone.sync.start_answering();
        laptop.sync.start_answering();
        phone.note_for_family("milk");
        phone.sync_until(|| laptop.has_note("milk") == BOTH);
        // The last summary may come a moment after the note.
        let moment = Duration::from_millis(300);
        while laptop.synced.recv_timeout(moment).is_ok() {}

        // The laptop no longer knows the phone.
        let stranger = TestHome::founded(loopback_peers(1).remove(0));
        laptop
            .session
            .open_session(stranger.session.read_open_household());
        laptop
            .session
            .install_known_devices(stranger.session.read_known_devices());
        phone.note_for_family("bread");
        phone.sync.sync_changes(SyncTrigger::NetworkAvailable);
        assert!(
            laptop
                .synced
                .recv_timeout(Duration::from_millis(300))
                .is_err()
        );
    }

    /// A lost laptop knows the restored household by its address and calls it
    /// with everything it had.
    #[test]
    fn a_former_device_stays_out_of_the_restored_household() {
        let mut peers = loopback_peers(3).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let laptop = phone.invite(peers.next().unwrap(), HouseholdInvitationPurpose::OwnDevice);
        let family = phone.session.read_open_household().into_family_area();
        let former = phone.session.read_known_devices().access.devices[0].member_id;
        let new = TestHome::new(peers.next().unwrap());
        let restored = RestoredHousehold::found(
            &family.document,
            None,
            former,
            "New phone",
            SecretProvider::draw_new_household_keys(),
            ClockProvider::read_clock(),
        )
        .unwrap();
        let known = restored.known_devices;
        let documents = restored.documents;
        let keyring = new
            .device
            .save_household(&restored.keys, documents.clone(), &known);
        new.session.install_known_devices(known.clone());
        new.session.open_session(OpenHousehold {
            keyring,
            area_keys: vec![restored.keys.family_key, restored.keys.personal_key],
            documents,
        });
        new.note_for_family("new");

        // An altered app calls it, whatever its own list of devices says.
        new.sync.start_answering();
        laptop.sync.start_answering();
        let peers = &laptop.sync.peers;
        let endpoint = new.session.read_locked_keyring().device_secrets;
        // It may take a moment until the household can be reached.
        let address = endpoint.public_keys().endpoint;
        let connect = |_| {
            std::thread::sleep(Duration::from_millis(100));
            peers.connect(&address).ok()
        };
        let connection = (0..50).find_map(connect).unwrap();
        let log = laptop.session.read_known_devices().log;
        let received = peers.exchange_entries(&connection, list_entries(&log));
        assert!(received.entries.is_empty(), "not even who belongs to it");
        laptop.note_for_family("old");
        let area = laptop.session.read_open_household().into_family_area();
        assert_eq!(area.document.area_id, family.document.area_id);
        let exchanged = peers.exchange_areas(connection, vec![area], Arc::new(|| true));
        assert!(exchanged.is_err());
        assert_eq!(new.session.read_known_devices(), known);
        assert_eq!(new.has_note("old"), NEITHER);
        assert_eq!(laptop.has_note("new"), NEITHER);
    }

    #[test]
    fn locked_device_syncs_the_family_area_and_keeps_it() {
        let mut peers = loopback_peers(2).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let laptop = phone.invite(peers.next().unwrap(), HouseholdInvitationPurpose::OwnDevice);
        // Started again, nobody has typed the PIN yet.
        let mut app = laptop.device.launch_app(&laptop.session);
        app.start();
        assert!(!laptop.session.is_open());
        phone.sync.start_answering();
        laptop.sync.start_answering();
        phone.note_for_family("milk");
        phone.note_in_private("diary");
        phone.sync_until(|| laptop.synced.try_recv().is_ok());
        assert!(!laptop.session.is_open());

        app.unlock_app(PIN).unwrap();
        assert_eq!(laptop.has_note("milk"), BOTH);
        assert_eq!(laptop.has_note("diary"), NEITHER);
        laptop.sync_until(|| laptop.has_note("diary") == BOTH);
    }

    #[test]
    fn without_a_household_nothing_is_synced() {
        let home = TestHome::new(loopback_peers(1).remove(0));
        home.sync.start_answering();
        assert_eq!(home.sync.sync_changes(SyncTrigger::Scheduled), None);
    }

    #[test]
    fn only_own_changes_ask_for_a_sync() {
        let home = TestHome::founded(loopback_peers(1).remove(0));
        let (family, _) = home.open_areas();
        home.changes()
            .commit_received(family.clone(), home.device_id())
            .unwrap();
        assert_eq!(home.requests.wait_for_next(), Some(SyncTrigger::Scheduled));
        home.changes().commit(family).unwrap();
        assert_eq!(home.requests.wait_for_next(), Some(SyncTrigger::Changed));
    }
    /// Writes into the family document whatever a changed app could write.
    fn forge(home: &TestHome, change: impl FnOnce(&mut AutoCommit)) {
        let (mut area, _) = home.open_areas();
        change(&mut area.document.document);
        home.changes().commit(area).unwrap();
    }

    /// Two devices of Alex and one of Robin, all with the same documents.
    fn trio() -> (TestHome, TestHome, TestHome) {
        let mut peers = loopback_peers(3).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let laptop = phone.invite(peers.next().unwrap(), HouseholdInvitationPurpose::OwnDevice);
        let robin = phone.invite(peers.next().unwrap(), robin());
        for home in [&phone, &laptop, &robin] {
            home.sync.start_answering();
        }
        phone.note_for_family("ready");
        phone.sync_until(|| laptop.has_note("ready") == BOTH && robin.has_note("ready") == BOTH);
        (phone, laptop, robin)
    }

    /// The phone and the laptop are in sync, also after a restart.
    fn assert_still_working(phone: &TestHome, laptop: &TestHome) {
        phone.note_for_family("still syncing");
        laptop.note_for_family("both ways");
        phone.sync_until(|| {
            laptop.has_note("still syncing") == BOTH && phone.has_note("both ways") == BOTH
        });
        for home in [phone, laptop] {
            let session = Session::default();
            let mut app = home.device.launch_app(&session);
            app.start();
            assert!(matches!(
                app.unlock_app(PIN).unwrap(),
                UnlockOutcome::SheetMissing(_)
            ));
            let documents = session.read_open_household().documents;
            assert!(contains(&documents, "still syncing"));
        }
    }

    fn is_active(home: &TestHome, device_id: DeviceId) -> bool {
        let access = home.session.read_known_devices().access;
        HouseholdDevices::find_active(&access, device_id).is_some()
    }

    fn kinds(home: &TestHome) -> Vec<SyncNoticeKind> {
        let notices = home.sync.list_notices().into_iter();
        notices.map(|notice| notice.kind).collect()
    }

    #[test]
    fn a_newer_layout_is_reported_and_not_taken_over() {
        let (phone, laptop, robin) = trio();
        forge(&robin, |document| document.put(ROOT, "schema", 99).unwrap());
        robin.note_for_family("from the newer app");
        for home in [&phone, &laptop] {
            robin.sync_until(|| kinds(home) == [SyncNoticeKind::AppUpdateNeeded]);
            assert_eq!(home.has_note("from the newer app"), NEITHER);
        }
        assert_still_working(&phone, &laptop);
    }

    #[test]
    fn a_family_document_without_a_household_is_not_taken_over() {
        let (phone, laptop, robin) = trio();
        forge(&robin, |document| {
            document.delete(ROOT, "household").unwrap()
        });
        let sent = robin.open_areas().0.document;
        phone.rotation().receive(sent, robin.device_id()).unwrap();
        assert_eq!(
            phone.notices.list(),
            [SyncNotice::InvalidChanges(robin.device_id())]
        );
        assert_eq!(
            phone.sync.list_notices()[0].device_name.as_deref(),
            Some("Another device")
        );
        assert_still_working(&phone, &laptop);
    }

    #[test]
    fn a_notice_disappears_once_the_device_syncs_again() {
        let (phone, _laptop, robin) = trio();
        let gone = SyncNotice::InvalidChanges(robin.device_id());
        let other = SyncNotice::InvalidChanges(DeviceId::from_bytes([1; 16]));
        for notice in [gone, other, SyncNotice::HistoryRepaired] {
            phone.notices.add(notice);
        }
        phone.sync_until(|| phone.notices.list() == [other, SyncNotice::HistoryRepaired]);
    }

    /// The area with a change that no honest device writes: every version
    /// claims to be the same change of the same writer.
    fn two_faced(area: &KeyedArea, face: &str) -> KeyedArea {
        let mut area = area.clone();
        let document = &mut area.document.document;
        document.set_actor(ActorId::from([7u8; 16]));
        document.put(ROOT, face, true).unwrap();
        document.commit();
        area
    }

    #[test]
    fn devices_that_were_told_two_things_find_together_again() {
        let (phone, laptop, robin) = trio();
        let (family, _) = robin.open_areas();
        for (home, face) in [(&phone, "one"), (&laptop, "other")] {
            let sent = two_faced(&family, face).document;
            home.rotation().receive(sent, robin.device_id()).unwrap();
            assert_eq!(home.has_note(face), BOTH);
        }
        phone.note_for_family("milk");
        laptop.note_for_family("bread");
        phone.remove(robin.device_id());
        let notes = ["one", "other", "milk", "bread"];
        phone.sync_until(|| {
            let has_all = |home: &TestHome| notes.iter().all(|note| home.has_note(note) == BOTH);
            has_all(&phone) && has_all(&laptop)
        });
        for home in [&phone, &laptop] {
            assert_eq!(kinds(home), [SyncNoticeKind::HistoryRepaired]);
        }
        // From now on they sync as before.
        assert_still_working(&phone, &laptop);
        let heads = |home: &TestHome| home.open_areas().0.document.document.get_heads();
        phone.sync_until(|| heads(&phone) == heads(&laptop));
    }

    #[test]
    fn a_forged_founding_is_not_taken_over() {
        let (phone, laptop, robin) = trio();
        let mut forged = robin.open_areas().0.document;
        let founding = forged.document.get_changes(&[]).remove(0);
        let mut document = AutoCommit::new();
        document.set_actor(founding.actor_id().clone());
        document.put(ROOT, "household", "another one").unwrap();
        document.commit();
        forged.document = document;
        phone.rotation().receive(forged, robin.device_id()).unwrap();
        assert_eq!(
            phone.notices.list(),
            [SyncNotice::InvalidChanges(robin.device_id())]
        );
        assert_still_working(&phone, &laptop);
    }

    #[test]
    fn a_change_from_before_the_repair_is_not_lost() {
        let (phone, _, robin) = trio();
        let (family, _) = robin.open_areas();
        let send = |face| {
            let sent = two_faced(&family, face).document;
            phone.rotation().receive(sent, robin.device_id()).unwrap();
        };
        send("one");
        let mut page = phone.open_areas().0;
        page.document.document.put(ROOT, "typed", true).unwrap();
        // The repair happens while the page is still open.
        send("other");
        phone.changes().commit(page).unwrap();
        for note in ["one", "other", "typed"] {
            assert_eq!(phone.has_note(note), BOTH, "{note}");
        }
        assert_eq!(phone.notices.list(), [SyncNotice::HistoryRepaired]);
    }

    #[test]
    fn a_private_area_is_repaired_and_invalid_changes_are_not_taken_over() {
        let phone = TestHome::founded(loopback_peers(1).remove(0));
        let sender = DeviceId::from_bytes([1; 16]);
        let (_, private) = phone.open_areas();
        for face in ["one", "other"] {
            assert_eq!(phone.notices.list(), []);
            phone
                .changes()
                .commit_received(two_faced(&private, face), sender)
                .unwrap();
            assert_eq!(phone.has_note(face), BOTH);
        }
        assert_eq!(phone.has_note("one"), BOTH);
        assert_eq!(phone.notices.list(), [SyncNotice::HistoryRepaired]);

        let mut retyped = phone.open_areas().1;
        let document = &mut retyped.document.document;
        document.put(ROOT, "member_id", "somebody else").unwrap();
        phone.changes().commit_received(retyped, sender).unwrap();
        assert_eq!(
            phone.notices.list(),
            [
                SyncNotice::HistoryRepaired,
                SyncNotice::InvalidChanges(sender)
            ]
        );
        assert_eq!(phone.session.read_open_household().documents.len(), 3);
    }

    /// The updates in the document that somebody signed.
    fn read_updates(document: &AreaDocument) -> Vec<FamilyKeyUpdate> {
        HouseholdDocumentMapper::read_family_key_updates(document)
            .iter()
            .filter_map(|signed| MessageSigner::verify_key_update(signed).ok())
            .map(|verified| verified.update)
            .collect()
    }

    /// A new key for everybody this device knows, signed by it, after a
    /// changed app altered the update.
    fn sign_update(home: &TestHome, alter: impl FnOnce(&mut FamilyKeyUpdate)) -> SignedKeyUpdate {
        let known = home.session.read_known_devices();
        let usable = KeyWrapper::check_public_keys(&known.access);
        let recipients = KeyRotationRules::choose_recipients(&known.access, &usable);
        let keyring = home.session.read_locked_keyring();
        let version = FamilyKeyUpdateFactory::count_version(&known.log).unwrap();
        let key = SecretProvider::draw_rotated_key(keyring.family_key.area_id, version);
        let author = keyring.device_secrets.public_keys().endpoint;
        let mut update = FamilyKeyUpdateFactory::create(&known.log, author, &key, &recipients);
        alter(&mut update);
        MessageSigner::sign_key_update(&update, &keyring.device_secrets.endpoint)
    }

    /// Writes such an update into the family area, at the place of `author`.
    fn write_update(home: &TestHome, author: DeviceId, alter: impl FnOnce(&mut FamilyKeyUpdate)) {
        let signed = sign_update(home, alter);
        let (mut area, _) = home.open_areas();
        area.document =
            HouseholdDocumentMapper::write_family_key_update(area.document, author, &signed);
        home.changes().commit(area).unwrap();
    }

    fn uses_same_key(one: &TestHome, other: &TestHome) -> bool {
        let key = |home: &TestHome| home.session.read_locked_keyring().family_key;
        let (one, other) = (key(one), key(other));
        one.version == other.version && one.secret.expose() == other.secret.expose()
    }

    fn version_of(home: &TestHome) -> u32 {
        home.session.read_locked_keyring().family_key.version
    }

    #[test]
    fn the_highest_version_of_an_active_device_blocks_nothing() {
        let (phone, laptop, robin) = trio();
        write_update(&robin, robin.device_id(), |update| {
            update.version = u32::MAX;
        });
        robin.note_for_family("sent");
        robin.sync_until(|| phone.has_note("sent") == BOTH && laptop.has_note("sent") == BOTH);
        assert_eq!(version_of(&phone), 1);
        phone.remove(robin.device_id());
        assert!(!is_active(&phone, robin.device_id()));
        assert_eq!(version_of(&phone), 4);
        assert_still_working(&phone, &laptop);
        phone.remove(laptop.device_id());
        assert!(!is_active(&phone, laptop.device_id()));
    }

    #[test]
    fn a_removed_device_writing_as_another_one_blocks_nothing() {
        let (phone, laptop, robin) = trio();
        phone.remove(robin.device_id());
        let phone_keys = phone.session.read_locked_keyring().device_secrets;
        let forged_author = phone_keys.public_keys().endpoint;
        write_update(&robin, laptop.device_id(), |_| {});
        write_update(&robin, phone.device_id(), |update| {
            update.author = forged_author;
        });
        robin.note_for_family("sent");
        robin.sync_until(|| laptop.has_note("sent") == BOTH);
        assert_still_working(&phone, &laptop);
        laptop.sync_until(|| !is_active(&laptop, robin.device_id()));
        phone.sync_until(|| uses_same_key(&phone, &laptop));
        assert!(!uses_same_key(&phone, &robin));
    }

    #[test]
    fn devices_without_a_usable_key_do_not_stop_a_removal() {
        let (phone, laptop, robin) = trio();
        let secrets = SecretProvider::draw_device_secrets();
        let public_keys = DevicePublicKeys {
            sealing: [0; 32],
            ..secrets.public_keys()
        };
        let offer = offer(&robin.session, Ownership::NewPerson);
        let consent = consent_with(&offer, &secrets.endpoint, public_keys.sealing);
        robin.forge_entry(LogEntryFactory::create_addition(
            "Broken",
            public_keys,
            offer.ownership,
            consent,
        ));
        let broken = LogIdentifiers::device_id(&public_keys.endpoint);
        robin.sync_until(|| is_active(&phone, broken));
        phone.remove(robin.device_id());
        assert_eq!(version_of(&phone), 5);
        assert!(!is_active(&phone, robin.device_id()));
        assert_eq!(kinds(&phone), [SyncNoticeKind::UnusableKey]);
        assert_eq!(
            phone.sync.list_notices()[0].device_name.as_deref(),
            Some("Broken")
        );
        assert_still_working(&phone, &laptop);
        assert_eq!(
            (version_of(&phone), version_of(&laptop)),
            (5, 5),
            "one new key"
        );

        phone.remove(broken);
        assert_eq!(kinds(&phone), []);
    }

    /// Robin's phone claims whatever may open the way to Alex' private area.
    #[test]
    fn nothing_in_the_family_area_gives_a_private_area_away() {
        let (phone, laptop, robin) = trio();
        let access = robin.session.read_known_devices().access;
        let member_of = |home: &TestHome| {
            let device = HouseholdDevices::find_active(&access, home.device_id());
            device.unwrap().member_id.to_string()
        };
        let private_id = phone.open_areas().1.document.area_id;
        forge(&robin, |document| {
            let (_, areas) = document.get(ROOT, "areas").unwrap().unwrap();
            let entry = document.get(&areas, private_id.to_string()).unwrap();
            let (_, entry) = entry.unwrap();
            let robin = member_of(&robin);
            document.put(&entry, "member_id", robin).unwrap();
        });
        // Robin even has an area of that name to sync into.
        let mut keyring = robin.session.read_locked_keyring();
        keyring.personal_key_wrapped.area_id = private_id;
        robin.session.replace_keyring(keyring);
        let mut key = phone.open_areas().1.key;
        key.secret = SecretProvider::draw_personal_key().secret;
        let mut document = AutoCommit::new();
        document.put(ROOT, "trap", true).unwrap();
        robin.session.open_private_area(KeyedArea {
            document: AreaDocument {
                area_id: private_id,
                document,
            },
            key,
        });

        phone.note_in_private("diary");
        phone.note_for_family("milk");
        // The trap was never saved, so only what is open counts.
        let sees = |note| contains(&robin.session.read_open_household().documents, note);
        robin.sync_until(|| sees("milk"));
        robin.sync.sync_changes(SyncTrigger::Changed);
        assert!(!sees("diary"));
        for home in [&phone, &laptop] {
            assert!(!home.has_note("trap").0);
        }
        phone.sync_until(|| laptop.has_note("diary") == BOTH);
    }

    #[test]
    fn a_removed_device_does_not_come_back_through_one_that_was_offline() {
        let (phone, laptop, robin) = trio();
        phone.remove(robin.device_id());
        // The laptop does not know yet. Robin lets in a second device, which
        // Alex never sees, and writes both into the family area.
        let second = robin
            .device
            .add_device(&robin.session, Ownership::OwnDevice);
        let second = LogIdentifiers::device_id(&second.public_keys().endpoint);
        robin.note_for_family("from robin");
        robin.sync_until(|| laptop.has_note("from robin") == BOTH);
        assert!(is_active(&laptop, second));

        laptop.sync_until(|| !is_active(&laptop, robin.device_id()));
        for home in [&phone, &laptop] {
            assert!(!is_active(home, robin.device_id()));
            assert!(!is_active(home, second));
        }
        assert_still_working(&phone, &laptop);
        phone.note_for_family("after removal");
        phone.sync_until(|| laptop.has_note("after removal") == BOTH);
        robin.note_for_family("too late");
        robin.sync.sync_changes(SyncTrigger::Changed);
        assert_eq!(robin.has_note("after removal"), NEITHER);
        for home in [&phone, &laptop] {
            assert_eq!(home.has_note("too late"), NEITHER);
        }
    }

    #[test]
    fn a_removal_arrives_although_the_family_area_cannot_be_merged() {
        let (phone, laptop, robin) = trio();
        let (family, _) = robin.open_areas();
        for (home, face) in [(&phone, "one"), (&laptop, "other")] {
            let sent = two_faced(&family, face).document;
            home.rotation().receive(sent, robin.device_id()).unwrap();
        }
        phone.remove(robin.device_id());
        phone.sync_until(|| !is_active(&laptop, robin.device_id()));
    }

    #[test]
    fn an_entry_of_a_newer_app_stops_every_area_until_its_device_is_removed() {
        let (phone, laptop, robin) = trio();
        robin.forge_entry(LogChange::Unknown { kind: 99 });
        robin.sync_until(|| {
            kinds(&phone) == [SyncNoticeKind::NewerEntries]
                && kinds(&laptop) == [SyncNoticeKind::NewerEntries]
        });
        assert_eq!(
            phone.sync.list_notices()[0].device_name.as_deref(),
            Some("Another device")
        );
        phone.note_for_family("held back");
        phone.sync.sync_changes(SyncTrigger::Changed);
        for home in [&laptop, &robin] {
            assert_eq!(home.has_note("held back"), NEITHER);
        }
        phone.remove(robin.device_id());
        phone.sync_until(|| laptop.has_note("held back") == BOTH);
        assert_eq!(robin.has_note("held back"), NEITHER);
        assert_eq!(kinds(&laptop), []);
    }

    #[test]
    fn no_area_leaves_while_the_device_log_is_not_saved() {
        let (phone, laptop, robin) = trio();
        let file = phone.device.folder.path().join("devices");
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        laptop.remove(robin.device_id());
        laptop.sync_until(|| !is_active(&phone, robin.device_id()));
        phone.note_for_family("milk");
        phone.sync.sync_changes(SyncTrigger::Changed);
        assert_eq!(laptop.has_note("milk"), NEITHER);

        std::fs::remove_dir(&file).unwrap();
        phone.sync_until(|| laptop.has_note("milk") == BOTH);
        let session = Session::default();
        phone.device.launch_app(&session).start();
        assert_eq!(
            session.read_known_devices(),
            phone.session.read_known_devices()
        );
    }

    #[test]
    fn a_removal_ends_a_connection_that_is_open() {
        let (phone, _, robin) = trio();
        let endpoint = |home: &TestHome| {
            let secrets = home.session.read_locked_keyring().device_secrets;
            secrets.public_keys().endpoint
        };
        let is_answered = |is_removed: bool| {
            let connection = robin.sync.peers.connect(&endpoint(&phone)).unwrap();
            // Until the phone waits for the entries of Robin's device.
            std::thread::sleep(Duration::from_millis(300));
            if is_removed {
                phone.remove(robin.device_id());
            }
            let received = robin.sync.peers.exchange_entries(&connection, Vec::new());
            received.is_complete
        };
        assert!(is_answered(false));
        assert!(!is_answered(true));
    }

    #[test]
    fn no_area_leaves_before_every_entry_arrived() {
        let (phone, _, robin) = trio();
        let endpoint = phone.session.read_locked_keyring().device_secrets;
        let endpoint = endpoint.public_keys().endpoint;
        phone.note_for_family("milk");
        // Whoever holds an entry back must not get anything meanwhile.
        let gets_milk = |held_back: Option<SignedEntry>| {
            let peers = &robin.sync.peers;
            let connection = peers.connect(&endpoint).unwrap();
            let log = robin.session.read_known_devices().log;
            let entries = list_entries(&log).into_iter().chain(held_back);
            peers.exchange_entries(&connection, entries.collect());
            let open = robin.session.read_open_household();
            let areas = vec![open.into_family_area()];
            let exchanged = peers.exchange_areas(connection, areas, Arc::new(|| true));
            exchanged.is_ok_and(|exchanged| {
                let changed = exchanged.changed.into_iter();
                let changed: Vec<AreaDocument> = changed.map(|area| area.document).collect();
                contains(&changed, "milk")
            })
        };
        // Its name arrives, but the entry itself is refused for its size.
        let too_large = SignedEntry {
            bytes: vec![0; 5_000],
            signature: [0; 64],
        };
        assert!(!gets_milk(Some(too_large)));
        assert!(gets_milk(None));
    }

    #[test]
    fn devices_that_removed_each_other_go_on_alone() {
        let (phone, laptop, robin) = trio();
        phone.remove(robin.device_id());
        robin.remove(phone.device_id());
        let count = |home: &TestHome| home.session.read_known_devices().log.entries.len();
        let before = (count(&phone), count(&robin));
        phone.note_for_family("milk");
        robin.note_for_family("bread");
        for home in [&phone, &robin] {
            let access = home.session.read_known_devices().access;
            let partners = SyncRules::select_sync_partners(&access, home.device_id());
            assert_eq!(partners.len(), 1);
            assert_eq!(partners[0].device_id, laptop.device_id());
        }
        assert_eq!((count(&phone), count(&robin)), before);

        // The laptop hears of both and waits for an answer.
        laptop.hear_from(&phone);
        laptop.hear_from(&robin);
        for home in [&phone, &robin] {
            assert!(!is_active(&laptop, home.device_id()));
            home.sync.sync_changes(SyncTrigger::Changed);
        }
        laptop.sync.sync_changes(SyncTrigger::Changed);
        for note in ["milk", "bread"] {
            assert_eq!(laptop.has_note(note), NEITHER);
        }
    }

    #[test]
    fn a_key_that_is_in_use_is_not_saved_again() {
        let (phone, _, robin) = trio();
        phone.remove(robin.device_id());
        let read = || std::fs::read(phone.device.folder.path().join("keyring")).unwrap();
        let before = read();
        phone.rotation().run();
        assert!(before == read(), "every write looks different");
    }

    #[test]
    fn a_key_that_does_not_open_stays_unreplaced_during_a_dispute() {
        let (phone, laptop, robin) = trio();
        phone.remove(robin.device_id());
        robin.remove(phone.device_id());
        laptop.hear_from(&phone);
        laptop.hear_from(&robin);
        write_update(&laptop, laptop.device_id(), |update| {
            for (_, wrapped) in &mut update.devices {
                wrapped.ciphertext[0] ^= 1;
            }
        });
        laptop.rotation().run();
        assert_eq!(version_of(&laptop), 1);
        let unusable = SyncNotice::UnusableKey(laptop.device_id());
        assert!(laptop.notices.list().contains(&unusable));
    }

    #[test]
    fn once_both_sides_answered_alike_they_sync_again() {
        let (phone, laptop, robin) = trio();
        phone.remove(robin.device_id());
        robin.remove(phone.device_id());
        phone.note_for_family("milk");
        robin.note_for_family("bread");
        let answer_for_phone = |home: &TestHome| {
            home.hear_from(&phone);
            home.hear_from(&robin);
            let disputed = home.session.read_known_devices().access.disputed;
            let answers = disputed.iter().map(|removal| {
                let is_by_phone = removal.removed_by_device == phone.device_id();
                (removal.entry_id, is_by_phone)
            });
            let decisions = answers.collect();
            let answers = RemovalDecisions { decisions };
            home.log_changes().save_decisions(&answers).unwrap();
            home.rotation().run();
        };
        answer_for_phone(&laptop);
        assert!(is_active(&laptop, phone.device_id()));
        assert!(!is_active(&laptop, robin.device_id()));
        // The phone hears that it was removed, and does not decide itself.
        phone.hear_from(&laptop);
        laptop.sync.sync_changes(SyncTrigger::Changed);
        assert_eq!(laptop.has_note("milk"), NEITHER);

        answer_for_phone(&phone);
        laptop.sync_until(|| laptop.has_note("milk") == BOTH && uses_same_key(&laptop, &phone));
        assert_eq!(laptop.has_note("bread"), NEITHER);
        assert!(!uses_same_key(&laptop, &robin));
    }

    #[test]
    fn devices_in_sync_do_not_call_each_other_again() {
        let (phone, laptop, _) = trio();
        for home in [&phone, &laptop] {
            home.sync.sync_changes(SyncTrigger::Scheduled);
        }
        for home in [&phone, &laptop] {
            while home.requests.wait_for_next() != Some(SyncTrigger::Scheduled) {}
        }
        for home in [&phone, &laptop] {
            home.sync.sync_changes(SyncTrigger::Scheduled);
        }
        for home in [&phone, &laptop] {
            assert_eq!(home.requests.wait_for_next(), Some(SyncTrigger::Scheduled));
        }
    }

    #[test]
    fn a_key_that_does_not_open_is_replaced_and_reported() {
        let (phone, laptop, robin) = trio();
        write_update(&robin, robin.device_id(), |update| {
            for (_, wrapped) in &mut update.devices {
                wrapped.ciphertext[0] ^= 1;
            }
        });
        robin.note_for_family("sent along");
        let sent = robin.open_areas().0.document;
        phone.rotation().receive(sent, robin.device_id()).unwrap();
        assert_eq!(phone.has_note("sent along"), BOTH);
        let author = phone.session.read_locked_keyring().family_key_author;
        assert_eq!(author, Some(phone.device_id()));
        assert_still_working(&phone, &laptop);
        assert!(uses_same_key(&phone, &laptop));
        assert!(
            phone
                .notices
                .list()
                .iter()
                .all(|notice| *notice == SyncNotice::UnusableKey(robin.device_id()))
        );
    }

    #[test]
    fn a_guest_that_was_removed_does_not_know_the_key_afterwards() {
        let (phone, laptop, robin) = trio();
        // Everybody gets a key, and Robin keeps the update for later.
        write_update(&robin, robin.device_id(), |_| {});
        robin.sync_until(|| uses_same_key(&phone, &robin) && uses_same_key(&laptop, &robin));
        let guest = phone.invite(
            loopback_peers(1).remove(0),
            HouseholdInvitationPurpose::OwnDevice,
        );
        let known_to_guest = guest.session.read_locked_keyring().family_key;
        phone.remove(guest.device_id());
        // The same devices as before the guest came.
        for home in [&phone, &laptop, &robin] {
            home.note_for_family("after the guest");
        }
        phone.sync_until(|| uses_same_key(&phone, &robin) && uses_same_key(&laptop, &robin));
        let key = phone.session.read_locked_keyring().family_key;
        assert_ne!(key.secret.expose(), known_to_guest.secret.expose());
        assert_eq!(key.version, 5);
    }

    #[test]
    fn a_dispute_keeps_the_key_until_it_is_settled() {
        let (phone, laptop, robin) = trio();
        phone.remove(robin.device_id());
        robin.remove(phone.device_id());
        let before = laptop.session.read_locked_keyring().family_key;
        laptop.hear_from(&phone);
        laptop.hear_from(&robin);
        laptop.rotation().catch_up();
        let after = laptop.session.read_locked_keyring().family_key;
        assert_eq!(before.version, after.version);
        assert_eq!(before.secret.expose(), after.secret.expose());
    }

    #[test]
    fn only_a_new_key_of_this_device_asks_for_another_sync() {
        let (phone, laptop, robin) = trio();
        while phone.requests.wait_for_next() != Some(SyncTrigger::Scheduled) {}
        let receive = |home: &TestHome| {
            let sent = home.open_areas().0.document;
            phone.rotation().receive(sent, home.device_id()).unwrap();
            phone.requests.wait_for_next().unwrap()
        };
        assert_eq!(receive(&laptop), SyncTrigger::Scheduled);
        write_update(&laptop, laptop.device_id(), |_| {});
        assert_eq!(receive(&laptop), SyncTrigger::Scheduled);
        assert_eq!(version_of(&phone), 3);
        assert!(
            !uses_same_key(&phone, &laptop),
            "the laptop has yet to look"
        );
        let author = || phone.session.read_locked_keyring().family_key_author;
        assert_eq!(author(), Some(laptop.device_id()));

        // The laptop did not reach everybody.
        write_update(&laptop, laptop.device_id(), |update| {
            update.devices.retain(|(id, _)| *id != robin.device_id());
        });
        assert_eq!(receive(&laptop), SyncTrigger::Changed);
        assert_eq!(author(), Some(phone.device_id()));
        assert_eq!(receive(&laptop), SyncTrigger::Scheduled);
        assert_eq!(author(), Some(phone.device_id()));
    }

    #[test]
    fn an_area_from_before_a_new_key_is_saved_with_the_new_one() {
        let (phone, laptop, robin) = trio();
        laptop.note_for_family("on the way");
        let mut on_the_way = laptop.open_areas().0;
        on_the_way.key = phone.open_areas().0.key;
        phone.remove(robin.device_id());
        phone
            .changes()
            .commit_received(on_the_way, laptop.device_id())
            .unwrap();
        assert_eq!(phone.has_note("on the way"), BOTH);
    }

    #[test]
    fn what_cannot_be_saved_is_not_open_either() {
        let (phone, laptop, _) = trio();
        laptop.note_for_family("milk");
        laptop.note_in_private("letter");
        let (family, private) = laptop.open_areas();
        // Nothing can be written where a folder is in the way.
        let folder = phone.device.folder.path().join("areas");
        let files = std::fs::read_dir(&folder).unwrap();
        let blocked: Vec<_> = files
            .map(|file| file.unwrap().path().with_added_extension("new"))
            .collect();
        for path in &blocked {
            std::fs::create_dir(path).unwrap();
        }
        let sender = laptop.device_id();
        let receive = |family: KeyedArea| phone.rotation().receive(family.document, sender);
        assert!(receive(family.clone()).is_err());
        assert!(
            phone
                .changes()
                .commit_received(private.clone(), sender)
                .is_err()
        );
        for note in ["milk", "letter"] {
            assert_eq!(phone.has_note(note), NEITHER);
        }
        for path in &blocked {
            std::fs::remove_dir(path).unwrap();
        }
        receive(family).unwrap();
        phone.changes().commit_received(private, sender).unwrap();
        for note in ["milk", "letter"] {
            assert_eq!(phone.has_note(note), BOTH);
        }
    }

    #[test]
    fn what_was_saved_despite_an_error_is_opened() {
        let phone = TestHome::founded(loopback_peers(1).remove(0));
        // As if a write had replaced the file and then reported an error.
        let (mut saved, _) = phone.open_areas();
        saved.document.document = saved.document.document.fork();
        saved.document.document.put(ROOT, "saved", true).unwrap();
        phone.areas().save_area(&mut saved).unwrap();
        for file in std::fs::read_dir(phone.device.folder.path().join("areas")).unwrap() {
            let path = file.unwrap().path().with_added_extension("new");
            std::fs::create_dir(path).unwrap();
        }
        let received = phone.open_areas().0;
        let result = phone.changes().commit_received(received, phone.device_id());
        assert!(result.is_err());
        assert_eq!(phone.has_note("saved"), BOTH);
    }

    /// The tasks this device shows, and who takes care of them.
    fn list_assignees(home: &TestHome) -> Vec<(String, Option<MemberId>)> {
        let tasks = HouseholdTasks::new(home.session.clone(), home.changes()).list();
        let tasks = TaskOccurrences::list(tasks, &ClockProvider::read_local_time());
        let tasks = tasks.into_iter();
        tasks
            .map(|task| (task.entry.task.title, task.assignee))
            .collect()
    }

    fn persons(home: &TestHome) -> HouseholdPersons {
        HouseholdPersons::new(home.session.clone(), home.changes())
    }

    #[test]
    fn every_device_knows_who_takes_care_also_one_that_joins_later() {
        let mut peers = loopback_peers(3).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let robins = phone.invite(peers.next().unwrap(), robin());
        phone.sync.start_answering();
        robins.sync.start_answering();
        let local_time = ClockProvider::read_local_time();
        let membership = persons(&robins).find_membership();
        let (alex, robin) = (persons(&phone).find_own(), membership.me);

        // Alex adds a task while Robin takes on the shoes.
        let ids = SecretProvider::draw_responsibility_ids();
        let shoes = ResponsibilityDraft {
            title: "Shoes".into(),
            person_ids: BTreeSet::new(),
            remembering: PartOwner::Mentalibra,
            doing: PartOwner::Member(robin),
            knowledge: String::new(),
            follow_up_days: 3,
        };
        let shoes = ResponsibilityFactory::create(shoes, &membership, ids, &local_time).unwrap();
        let responsibilities =
            |home: &TestHome| HouseholdResponsibilities::new(home.session.clone(), home.changes());
        responsibilities(&robins).save(&shoes).unwrap();
        let task = TaskDraft {
            question: None,
            next_steps: Vec::new(),
            notes: String::new(),
            title: "Buy boots".into(),
            visibility: Visibility::Shared,
            responsibility_id: None,
            assignee: Some(alex),
            person_ids: Vec::new(),
            due: None,
        };
        let task_id = SecretProvider::draw_task_id();
        let task = TaskFactory::create(
            task,
            None,
            &persons(&phone).find_membership(),
            task_id,
            SecretProvider::draw_offer_ids().offer_id,
            &local_time,
        );
        let task = task.unwrap();
        let tasks = HouseholdTasks::new(phone.session.clone(), phone.changes());
        tasks.save(&task).unwrap();
        let boots = |assignee| vec![("Buy boots".to_owned(), assignee)];
        phone.sync_until(|| list_assignees(&robins) == boots(Some(alex)));
        phone.sync_until(|| !responsibilities(&phone).list(&BTreeSet::new()).is_empty());

        let link = |mut entry: TaskEntry| {
            entry.task.responsibility_id = Some(shoes.responsibility_id);
            entry.task.assignee = None;
            Ok(entry)
        };
        tasks.edit(task_id, [Visibility::Shared; 2], link).unwrap();
        phone.sync_until(|| list_assignees(&robins) == boots(Some(robin)));
        assert_eq!(list_assignees(&phone), boots(Some(robin)));

        let laptop = phone.invite(peers.next().unwrap(), HouseholdInvitationPurpose::OwnDevice);
        assert_eq!(list_assignees(&laptop), boots(Some(robin)));
        // Nobody has to write anything when Robin leaves.
        phone.remove(robins.device_id());
        assert_eq!(list_assignees(&phone), boots(None));
    }

    fn open_tasks(home: &TestHome) -> TaskInteractors {
        let session = home.session.clone();
        let (queue, notices) = (home.queue.clone(), home.notices.clone());
        TaskInteractors::new(home.device.folder.path(), session, queue, notices)
    }

    fn collect_reminders(home: &TestHome) -> ReminderSources {
        let files = HouseholdFileProvider::new(home.device.folder.path());
        let private_reminders =
            PrivateReminders::new(ReminderStore::new(files, home.device.keystore.clone()));
        let reminders =
            HouseholdReminders::new(home.session.clone(), home.changes(), private_reminders);
        let sources = reminders.collect(&ClockProvider::read_local_time());
        sources.unwrap()
    }

    #[test]
    fn a_task_changes_hands_once_the_other_side_agrees() {
        let mut peers = loopback_peers(2).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let robins = phone.invite(peers.next().unwrap(), robin());
        phone.sync.start_answering();
        robins.sync.start_answering();
        let (alex, robin) = (persons(&phone).find_own(), persons(&robins).find_own());
        let (alexs_page, robins_page) = (open_tasks(&phone), open_tasks(&robins));
        let list_questions = |home: &TestHome| {
            let rows = show_today(home).task_offers.into_iter();
            let offers = rows.map(|row| (row.title, row.offer.unwrap()));
            offers.collect::<Vec<_>>()
        };
        let boots = |assignee| vec![("Buy boots".to_owned(), assignee)];
        let create = |title: &str, assignee: MemberId| {
            let input = TaskInput {
                question: None,
                next_steps: Vec::new(),
                notes: "https://example.org/boots".into(),
                title: title.into(),
                visibility: Visibility::Shared,
                responsibility_id: None,
                assignee: Some(assignee.to_string()),
                person_ids: Vec::new(),
                due: None,
            };
            let created = alexs_page.create_task(input).unwrap();
            assert_eq!(created, CreateTaskOutcome::Saved);
        };
        create("Buy boots", alex);
        let row = alexs_page.show_tasks(TaskFilter::All).rows.remove(0);
        assert_eq!(row.draft.notes, "https://example.org/boots");
        let key = OccurrenceKey {
            task_id: row.task_id,
            number: 1,
            is_private: false,
        };
        let give = || {
            let input = AssignmentInput {
                key: key.clone(),
                assignee: Some(robin.to_string()),
                scope: AssignmentScope::FromNowOn,
                note: " Please ".into(),
                is_urgent: true,
            };
            let outcome = alexs_page.assign_task(input).unwrap();
            assert_eq!(outcome, AssignTaskOutcome::Offered);
        };
        let offer_key = |offer: &TaskOfferSummary| TaskOfferKey {
            key: key.clone(),
            offer_id: offer.offer_id.clone(),
        };
        let answer = |page: &TaskInteractors, offer: &TaskOfferSummary, is_accepted| {
            let input = TaskOfferAnswerInput {
                offer: offer_key(offer),
                is_accepted,
                note: " Next week ".into(),
            };
            page.answer_task_offer(&input).unwrap()
        };
        let (saved, missing) = (ChangeTaskOutcome::Saved, ChangeTaskOutcome::Missing);

        // Until Robin agrees it stays with Alex.
        give();
        assert_eq!(list_questions(&phone), []);
        phone.sync_until(|| !list_questions(&robins).is_empty());
        assert_eq!(list_assignees(&robins), boots(Some(alex)));
        let (title, asked) = list_questions(&robins).remove(0);
        assert_eq!(
            (title.as_str(), asked.note.as_str()),
            ("Buy boots", "Please")
        );
        assert!(asked.is_urgent && asked.kind == OfferKind::OfferedToMe);
        // Robin's device remembers when it got there, also while it is locked.
        let sources = collect_reminders(&robins);
        assert_eq!(sources.offers.len(), 1);
        assert_eq!(sources.device.seen_offers.len(), 1);
        assert_eq!(collect_reminders(&robins).device, sources.device);
        assert_eq!(collect_reminders(&phone).offers, []);
        assert_eq!(
            answer(&alexs_page, &asked, true),
            missing,
            "not Alex's to answer"
        );
        let withdrawn = robins_page.withdraw_task_offer(&offer_key(&asked));
        assert_eq!(withdrawn.unwrap(), missing, "not Robin's to take back");
        assert_eq!(answer(&robins_page, &asked, false), saved);
        assert_eq!(
            answer(&robins_page, &asked, true),
            missing,
            "already answered"
        );
        assert_eq!(list_questions(&robins), []);
        phone.sync_until(|| !list_questions(&phone).is_empty());
        let (_, declined) = list_questions(&phone).remove(0);
        assert_eq!(declined.refusal.as_deref(), Some("Next week"));
        assert_eq!(list_assignees(&phone), boots(Some(alex)));
        let withdraw = || alexs_page.withdraw_task_offer(&offer_key(&declined));
        assert_eq!(withdraw().unwrap(), saved);
        assert_eq!(withdraw().unwrap(), missing);
        assert_eq!(list_questions(&phone), []);

        // Then it works out.
        give();
        phone.sync_until(|| !list_questions(&robins).is_empty());
        let (_, again) = list_questions(&robins).remove(0);
        assert_eq!(
            answer(&robins_page, &asked, true),
            missing,
            "not the one shown"
        );
        assert_eq!(answer(&robins_page, &again, true), saved);
        phone.sync_until(|| list_assignees(&phone) == boots(Some(robin)));
        assert_eq!(list_assignees(&robins), boots(Some(robin)));
        assert_eq!(list_questions(&robins), []);
        assert_eq!(alexs_page.show_tasks(TaskFilter::Mine).rows, []);

        // A new one for Robin is open until then, and Robin is asked at once.
        create("Buy socks", robin);
        phone.sync_until(|| !list_questions(&robins).is_empty());
        assert_eq!(list_questions(&robins)[0].0, "Buy socks");
        let socks = |(title, assignee): &(String, Option<MemberId>)| {
            title == "Buy socks" && assignee.is_none()
        };
        assert!(list_assignees(&robins).iter().any(socks));
    }

    /// The page of the responsibilities on this device.
    fn open_page(home: &TestHome) -> ResponsibilityInteractors {
        let session = home.session.clone();
        let (queue, notices) = (home.queue.clone(), home.notices.clone());
        ResponsibilityInteractors::new(home.device.folder.path(), session, queue, notices)
    }

    fn list_offers(home: &TestHome) -> Vec<ResponsibilityRow> {
        let page = open_page(home);
        page.show_responsibilities(ResponsibilityFilter::Active)
            .offers
    }

    fn show_today(home: &TestHome) -> TodaySummary {
        let session = home.session.clone();
        let (queue, notices) = (home.queue.clone(), home.notices.clone());
        TodayInteractors::new(home.device.folder.path(), session, queue, notices).show_today()
    }

    #[test]
    fn a_responsibility_changes_hands_once_the_other_side_agrees() {
        let mut peers = loopback_peers(2).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let robins = phone.invite(peers.next().unwrap(), robin());
        phone.sync.start_answering();
        robins.sync.start_answering();
        let (alex, robin) = (persons(&phone).find_own(), persons(&robins).find_own());
        let (alexs_page, robins_page) = (open_page(&phone), open_page(&robins));
        let own = PartOwnerInput::Member(alex.to_string());
        let shoes = ResponsibilityInput {
            title: "Shoes".into(),
            person_ids: Vec::new(),
            remembering: own.clone(),
            doing: own,
            knowledge: "Size 31".into(),
            follow_up_days: 3,
        };
        let created = alexs_page.create_responsibility(shoes).unwrap();
        assert_eq!(created, CreateResponsibilityOutcome::Saved);
        let active = ResponsibilityFilter::Active;
        let shown = alexs_page.show_responsibilities(active);
        assert_eq!(shown.askable_ids, [robin.to_string()]);
        let id = shown.groups[0].rows[0].responsibility_id.clone();
        let offer = |parts: &[OwnerPart], note: &str| {
            let input = HandOverInput {
                responsibility_id: id.clone(),
                parts: parts.to_vec(),
                to: PartOwnerInput::Member(robin.to_string()),
                note: note.into(),
            };
            let outcome = alexs_page.hand_over_responsibility(input).unwrap();
            assert_eq!(outcome, HandOverOutcome::Offered);
        };
        let find_offer = |home: &TestHome| list_offers(home).remove(0).offer.unwrap();
        let answer = |offer: &OfferSummary, is_accepted| {
            let input = OfferAnswerInput {
                key: ResponsibilityOfferKey {
                    responsibility_id: id.clone(),
                    offer_id: offer.offer_id.clone(),
                },
                is_accepted,
                note: " Next month ".into(),
            };
            robins_page.answer_offer(input).unwrap()
        };
        let withdraw = |page: &ResponsibilityInteractors, offer: &OfferSummary| {
            let key = ResponsibilityOfferKey {
                responsibility_id: id.clone(),
                offer_id: offer.offer_id.clone(),
            };
            page.withdraw_offer(&key).unwrap()
        };
        let saved = ChangeResponsibilityOutcome::Saved;
        let outdated = ChangeResponsibilityOutcome::Outdated;

        // Robin would rather not take on everything.
        offer(&[OwnerPart::Remembering, OwnerPart::Doing], " Please ");
        phone.sync_until(|| !list_offers(&robins).is_empty());
        let asked = find_offer(&robins);
        assert_eq!(
            (asked.kind, asked.note.as_str()),
            (OfferKind::OfferedToMe, "Please")
        );
        assert_eq!(withdraw(&robins_page, &asked), outdated, "not Robin's");
        assert_eq!(answer(&asked, false), saved);
        assert_eq!(answer(&asked, true), outdated, "already answered");
        assert_eq!(list_offers(&robins), []);
        phone.sync_until(|| !list_offers(&phone).is_empty());
        assert_eq!(show_today(&phone).offers, list_offers(&phone));
        let declined = find_offer(&phone);
        assert_eq!(declined.refusal.as_deref(), Some("Next month"));
        assert_eq!(declined.kind, OfferKind::WaitingForOther);
        assert_eq!(withdraw(&alexs_page, &declined), saved);
        assert_eq!(withdraw(&alexs_page, &declined), outdated);
        assert_eq!(list_offers(&phone), []);

        // But getting the shoes is fine.
        offer(&[OwnerPart::Doing], "");
        phone.sync_until(|| !list_offers(&robins).is_empty());
        assert_eq!(answer(&asked, true), outdated, "not the one that is shown");
        assert_eq!(answer(&find_offer(&robins), true), saved);
        let find_doing = || match alexs_page.show_responsibility(&id) {
            ShowResponsibilityOutcome::Found(details) => details.row.doing,
            ShowResponsibilityOutcome::Missing => panic!("it is gone"),
        };
        phone.sync_until(|| find_doing() != PartOwnerName::Me);
        for (page, remembering, doing) in [
            (
                &alexs_page,
                PartOwnerName::Me,
                PartOwnerName::Other("Robin".into()),
            ),
            (
                &robins_page,
                PartOwnerName::Other("Alex".into()),
                PartOwnerName::Me,
            ),
        ] {
            let ShowResponsibilityOutcome::Found(details) = page.show_responsibility(&id) else {
                panic!("it is gone");
            };
            let row = details.row;
            assert_eq!((row.remembering, row.doing), (remembering, doing));
            assert_eq!(details.draft.knowledge, "Size 31");
        }
    }
}
