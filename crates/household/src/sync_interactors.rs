//! What the app does to keep the devices of a household in sync.

use std::{
    fmt,
    path::Path,
    sync::{Arc, Weak},
};

use mentalibra_core::household_document_mapper::HouseholdDocumentMapper;
use mentalibra_store::{
    area_store::AreaStore, household_file_provider::HouseholdFileProvider,
    keystore_provider::KeystoreProvider,
};
use mentalibra_sync::sync_peer_provider::{SyncConnection, SyncPeerProvider};
use tracing::debug;

use crate::{
    area_changes::AreaChanges,
    device_sync::DeviceSync,
    dialog::HouseholdSummary,
    family_key_rotation::FamilyKeyRotation,
    session::Session,
    sync_queue::{SyncQueue, SyncTrigger},
    sync_rules::SyncRules,
};

/// Called from another thread after another device has synced with this one.
pub type SyncListener = Arc<dyn Fn(HouseholdSummary) + Send + Sync>;

/// The interactions that run in the background, without a page of their own.
pub struct SyncInteractors {
    session: Session,
    peers: Arc<SyncPeerProvider>,
    device_sync: Arc<DeviceSync>,
    sync_queue: SyncQueue,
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
        on_synced: SyncListener,
    ) -> Self {
        let areas = AreaStore::new(HouseholdFileProvider::new(folder));
        let peers = Arc::new(peers);
        let rotation =
            FamilyKeyRotation::new(folder, keystore, session.clone(), sync_queue.clone());
        let area_changes = AreaChanges::new(session.clone(), areas, sync_queue.clone());
        Self {
            device_sync: Arc::new(DeviceSync::new(
                session.clone(),
                peers.clone(),
                area_changes,
                rotation,
            )),
            session,
            peers,
            sync_queue,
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
    pub fn sync_changes(&self, trigger: SyncTrigger) -> Option<HouseholdSummary> {
        debug!("sync: {trigger:?}");
        let open = self.session.read_syncable_household()?;
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        for partner in SyncRules::select_sync_partners(&household, open.keyring.device_id) {
            self.device_sync.run(&partner);
        }
        summarize(&self.session)
    }
}

/// Returns `None` if a stranger was refused. Dropping the connection ends it
/// before anything was sent.
fn answer_sync(
    session: &Session,
    device_sync: &Weak<DeviceSync>,
    connection: SyncConnection,
) -> Option<HouseholdSummary> {
    let open = session.read_syncable_household()?;
    let household = HouseholdDocumentMapper::read_household(&open.documents);
    let partner = SyncRules::find_sync_partner(&household, &connection.endpoint_key)?;
    device_sync.upgrade()?.answer(&partner, connection);
    summarize(session)
}

fn summarize(session: &Session) -> Option<HouseholdSummary> {
    let open = session.read_syncable_household()?;
    let household = HouseholdDocumentMapper::read_household(&open.documents);
    Some(HouseholdSummary::from(&household))
}

#[cfg(test)]
mod tests {
    use std::{
        sync::mpsc::{self, Receiver},
        time::Duration,
    };

    use automerge::{ROOT, ReadDoc, transaction::Transactable};
    use mentalibra_core::household::{AreaDocument, FamilyKeyUpdate, JoinRequest};
    use mentalibra_store::{
        keys::{JoinApproval, KeyedArea},
        secret_provider::SecretProvider,
    };
    use mentalibra_sync::sync_peer_provider::test_data::{loopback_peers, try_for_a_while};

    use super::*;
    use crate::{
        clock_provider::ClockProvider,
        household_devices::HouseholdDevices,
        household_invitation_rules::HouseholdInvitationPurpose,
        join_approval_envelope::JoinApprovalEnvelope,
        private_area::PrivateArea,
        session::OpenHousehold,
        setup_interactors::test_data::{PIN, TestDevice, draft},
        sync_queue::{SyncPauses, SyncRequests},
        waiting_request::WaitingJoin,
    };

    /// A device of a household with everything it was told.
    struct TestHome {
        session: Session,
        sync: SyncInteractors,
        synced: Receiver<HouseholdSummary>,
        queue: SyncQueue,
        requests: SyncRequests,
        device: TestDevice,
    }

    impl TestHome {
        fn new(peers: SyncPeerProvider) -> Self {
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
            let folder = device.folder.path();
            let sync = SyncInteractors::new(
                folder,
                device.keystore.clone(),
                session.clone(),
                peers,
                queue.clone(),
                on_synced,
            );
            Self {
                session,
                sync,
                synced,
                queue,
                requests,
                device,
            }
        }

        fn founded(peers: SyncPeerProvider) -> Self {
            let home = Self::new(peers);
            home.device
                .launch_app(&home.session)
                .create_household(&draft(), PIN)
                .unwrap();
            home
        }

        /// A device that joined the household of `self`, without a network.
        fn invite(&self, peers: SyncPeerProvider, purpose: HouseholdInvitationPurpose) -> Self {
            let secrets = SecretProvider::draw_device_secrets();
            let waiting = WaitingJoin {
                request_id: 1,
                request: JoinRequest {
                    device_name: "Another device".into(),
                    public_keys: secrets.public_keys(),
                },
                purpose,
            };
            let ids = SecretProvider::draw_joining_ids();
            let open = self.session.read_open_household();
            let (area, device) = HouseholdDevices::add(open, &waiting, &ids);
            self.changes().commit(area).unwrap();
            let open = self.session.read_open_household();
            let approval = JoinApprovalEnvelope::seal(open, &device, &waiting.purpose);
            let JoinApproval::Approved(sealed) = approval else {
                panic!("the device was approved");
            };
            let approved = JoinApprovalEnvelope::open(&sealed, secrets).unwrap();
            let (keys, documents) = PrivateArea::complete(approved, ClockProvider::read_clock());
            let joined = Self::new(peers);
            let keyring = joined.device.save_household(&keys, documents.clone());
            joined.session.open_session(OpenHousehold {
                keyring,
                area_keys: vec![keys.family_key, keys.personal_key],
                documents,
            });
            joined
        }

        fn changes(&self) -> AreaChanges {
            AreaChanges::new(self.session.clone(), self.areas(), self.queue.clone())
        }

        fn areas(&self) -> AreaStore {
            AreaStore::new(HouseholdFileProvider::new(self.device.folder.path()))
        }

        /// The family area and the private one.
        fn open_areas(&self) -> (KeyedArea, KeyedArea) {
            let open = self.session.read_open_household();
            let family = open.keyring.family_key.area_id;
            let find = |is_family: bool| {
                let wanted = |area_id| (area_id == family) == is_family;
                let key = open.area_keys.iter().find(|key| wanted(key.area_id));
                let document = open.documents.iter().find(|area| wanted(area.area_id));
                KeyedArea {
                    document: document.unwrap().clone(),
                    key: key.unwrap().clone(),
                }
            };
            (find(true), find(false))
        }

        fn note(&self, mut area: KeyedArea, note: &str) {
            area.document.document.put(ROOT, note, true).unwrap();
            self.changes().commit(area).unwrap();
        }

        fn note_for_family(&self, note: &str) {
            self.note(self.open_areas().0, note);
        }

        fn note_in_private(&self, note: &str) {
            self.note(self.open_areas().1, note);
        }

        /// Whether a note is open here, and whether it lies on the disk.
        fn has_note(&self, note: &str) -> (bool, bool) {
            // Not in the middle of a change of key, like every other reader.
            let _saving = self.session.wait_for_saving();
            let open = self.session.read_open_household();
            let saved = self.areas().load_areas(&open.area_keys).unwrap();
            (contains(&open.documents, note), contains(&saved, note))
        }

        /// Syncs until every partner that is switched on was reached.
        fn sync_until(&self, is_done: impl Fn() -> bool) {
            try_for_a_while(|| {
                self.sync.sync_changes(SyncTrigger::Changed);
                is_done().then_some(())
            })
            .expect("the devices sync");
        }
    }

    fn contains(areas: &[AreaDocument], note: &str) -> bool {
        areas
            .iter()
            .any(|area| area.document.get(ROOT, note).unwrap().is_some())
    }

    const BOTH: (bool, bool) = (true, true);
    const NEITHER: (bool, bool) = (false, false);

    fn robin() -> HouseholdInvitationPurpose {
        HouseholdInvitationPurpose::NewPerson {
            name: "Robin".into(),
        }
    }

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
            phone.session.clone(),
            phone.queue.clone(),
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
            tablet.session.clone(),
            tablet.queue.clone(),
            tablet_network,
            pairing.pending_join_approval(),
            on_join_answer,
        );
        let lines: Vec<String> = sheet.lines.iter().map(|line| line.digits.clone()).collect();
        assert_eq!(
            tablet_recovery.restore_family_area(&lines, "Alex", "Tablet"),
            RestoreOutcome::Waiting
        );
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
        assert!(seen.devices.iter().any(|device| device.name == "Tablet"));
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
        let rotation = FamilyKeyRotation::new(
            phone.device.folder.path(),
            phone.device.keystore.clone(),
            phone.session.clone(),
            phone.queue.clone(),
        );
        rotation.run(removed_ring.device_id, None).unwrap();
        let rotated = phone.session.read_open_household().into_family_area();
        let updates = HouseholdDocumentMapper::read_family_key_updates(&rotated.document);
        let issued = &updates[0];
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
        FamilyKeyRotation::new(
            phone.device.folder.path(),
            phone.device.keystore.clone(),
            phone.session.clone(),
            phone.queue.clone(),
        )
        .run(lost_id, None)
        .unwrap();

        // The laptop was offline and still took this from the lost device.
        let (mut area, _) = laptop.open_areas();
        let update = FamilyKeyUpdate {
            author: lost_id,
            version: u32::MAX,
            devices: Vec::new(),
            recovery: None,
        };
        area.document = HouseholdDocumentMapper::write_family_key_update(area.document, &update);
        laptop.changes().commit(area).unwrap();

        laptop.note_for_family("from the laptop");
        let family_key = |home: &TestHome| home.session.read_locked_keyring().family_key;
        phone.sync_until(|| {
            let (one, two) = (family_key(&phone), family_key(&laptop));
            phone.has_note("from the laptop") == BOTH
                && one.version == 2
                && two.version == 2
                && one.secret.expose() == two.secret.expose()
        });
    }

    #[test]
    fn a_device_that_joins_after_a_removal_agrees_on_the_family_key() {
        let mut peers = loopback_peers(3).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let removed = phone.invite(peers.next().unwrap(), robin());
        let rotation = FamilyKeyRotation::new(
            phone.device.folder.path(),
            phone.device.keystore.clone(),
            phone.session.clone(),
            phone.queue.clone(),
        );
        let removed_id = removed.session.read_locked_keyring().device_id;
        rotation.run(removed_id, None).unwrap();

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
        use crate::key_rotation_rules::KeyRotationRules;

        let mut peers = loopback_peers(4).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let laptop = phone.invite(peers.next().unwrap(), HouseholdInvitationPurpose::OwnDevice);
        let first = phone.invite(peers.next().unwrap(), robin());
        let second = phone.invite(peers.next().unwrap(), robin());
        phone.sync.start_answering();
        laptop.sync.start_answering();
        phone.note_for_family("ready");
        phone.sync_until(|| laptop.has_note("ready") == BOTH);

        let new_rotation = |home: &TestHome| {
            FamilyKeyRotation::new(
                home.device.folder.path(),
                home.device.keystore.clone(),
                home.session.clone(),
                home.queue.clone(),
            )
        };
        let first_id = first.session.read_locked_keyring().device_id;
        let second_id = second.session.read_locked_keyring().device_id;
        new_rotation(&phone).run(first_id, None).unwrap();
        new_rotation(&laptop).run(second_id, None).unwrap();
        phone.sync_until(|| {
            let one = phone.session.read_locked_keyring().family_key;
            let two = laptop.session.read_locked_keyring().family_key;
            one.version > 2
                && one.version == two.version
                && one.secret.expose() == two.secret.expose()
        });
        let area = phone.session.read_open_household().into_family_area();
        let updates = HouseholdDocumentMapper::read_family_key_updates(&area.document);
        let household =
            HouseholdDocumentMapper::read_household(std::slice::from_ref(&area.document));
        let update = KeyRotationRules::select(&updates, &household).unwrap();
        assert_eq!(update.version, area.key.version);
        assert_eq!(update.devices.len(), 2);
        assert!(
            update
                .devices
                .iter()
                .all(|(id, _)| *id != first_id && *id != second_id)
        );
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
        laptop.changes().commit_received(private).unwrap();
        assert!(!laptop.session.is_private_area_open());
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
        while laptop.synced.try_recv().is_ok() {}

        // The laptop no longer knows the phone.
        let stranger = TestHome::founded(loopback_peers(1).remove(0));
        laptop
            .session
            .open_session(stranger.session.read_open_household());
        phone.note_for_family("bread");
        phone.sync.sync_changes(SyncTrigger::NetworkAvailable);
        assert!(
            laptop
                .synced
                .recv_timeout(Duration::from_millis(300))
                .is_err()
        );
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
        home.changes().commit_received(family.clone()).unwrap();
        assert_eq!(home.requests.wait_for_next(), Some(SyncTrigger::Scheduled));
        home.changes().commit(family).unwrap();
        assert_eq!(home.requests.wait_for_next(), Some(SyncTrigger::Changed));
    }
}
