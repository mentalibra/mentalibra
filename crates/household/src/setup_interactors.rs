//! What the setup pages can do: start, found a household, unlock.

use std::path::Path;

use mentalibra_core::{
    device_log::RemovalDecisions,
    device_log_rules::DeviceLogRules,
    household::{HouseholdDraft, StoreProblem, Timestamp},
    household_document_mapper::HouseholdDocumentMapper,
    household_factory::HouseholdFactory,
};
use mentalibra_store::{
    area_store::AreaStore,
    device_log_store::DeviceLogStore,
    household_file_provider::HouseholdFileProvider,
    household_store::HouseholdStore,
    keyring_protector::KeyringProtector,
    keyring_store::{KeyringStore, LoadedKeyring},
    keys::NewHouseholdKeys,
    keystore_provider::KeystoreProvider,
    message_signer::MessageSigner,
    save_error::SaveError,
    secret_provider::SecretProvider,
};
use serde::Serialize;

use crate::{
    background_area::BackgroundArea,
    clock_provider::ClockProvider,
    dialog::{HouseholdSummary, InputProblem},
    family_keys::FamilyKeys,
    log_entry_factory::LogEntryFactory,
    personal_key::{PersonalKey, PinCheck},
    session::{KnownDevices, OpenHousehold, Session},
    setup_rules::{SetupRules, SetupState},
};

/// What the app finds when it starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum StartOutcome {
    /// Ask for the app PIN.
    Locked,
    /// Offer to found or join a household.
    NoHousehold,
    Unreadable(StoreProblem),
}

/// What became of founding a household.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum CreateOutcome {
    Created(HouseholdSummary),
    Invalid(Vec<InputProblem>),
}

/// What became of entering the app PIN.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum UnlockOutcome {
    Ready(HouseholdSummary),
    /// Setup is not finished: go on with the recovery sheet.
    SheetMissing(HouseholdSummary),
    WrongPin,
    /// Too many failed attempts: try again in this many seconds.
    Wait(u32),
    Unreadable(StoreProblem),
}

/// The interactions of the setup pages.
#[derive(Debug)]
pub struct SetupInteractors {
    keyrings: KeyringStore,
    personal_key: PersonalKey,
    background_area: BackgroundArea,
    areas: AreaStore,
    device_log: DeviceLogStore,
    households: HouseholdStore,
    session: Session,
}

impl SetupInteractors {
    /// Works on the household in `folder` and opens it in `session`.
    pub fn new(folder: &Path, keystore: KeystoreProvider, session: Session) -> Self {
        let files = HouseholdFileProvider::new(folder);
        let protector = KeyringProtector::new(keystore);
        let keyrings = KeyringStore::new(files.clone(), protector.clone());
        let device_log = DeviceLogStore::new(files.clone(), protector);
        let areas = AreaStore::new(files);
        Self {
            households: HouseholdStore::new(areas.clone(), device_log.clone(), keyrings.clone()),
            personal_key: PersonalKey::new(keyrings.clone(), session.clone()),
            background_area: BackgroundArea::new(keyrings.clone(), areas.clone(), session.clone()),
            keyrings,
            areas,
            device_log,
            session,
        }
    }

    /// Looks for a household. Only the family area and the background area are
    /// loaded, so that this device can sync before somebody unlocks it.
    pub fn start(&mut self) -> StartOutcome {
        // A sync must not save between loading and holding.
        let _saving = self.session.wait_for_saving();
        match self.keyrings.load_keyring() {
            LoadedKeyring::Found(mut keyring) => {
                let known_devices = match self.load_known_devices() {
                    Ok(known_devices) => known_devices,
                    Err(problem) => return StartOutcome::Unreadable(problem),
                };
                // A restart may land on either side of replacing the family file.
                let mut family_area = self.areas.load_area(&keyring.family_key).ok();
                if let Some((new, _)) = &keyring.pending_family_key {
                    if family_area.is_none() {
                        family_area = self.areas.load_area(new).ok();
                        if family_area.is_some() {
                            keyring = FamilyKeys::only_keep_newest(keyring);
                        }
                    } else {
                        keyring.pending_family_key = None;
                    }
                    if family_area.is_some() {
                        // Both keys on disk also let the next start recover.
                        if let Err(error) = self.keyrings.rewrite_keyring(&keyring) {
                            tracing::warn!("could not clean up family keys: {error}");
                        }
                    }
                }
                self.session.hold_locked_household(keyring, family_area);
                self.background_area.open();
                self.session.install_known_devices(known_devices);
                StartOutcome::Locked
            }
            LoadedKeyring::Missing => StartOutcome::NoHousehold,
            LoadedKeyring::Unreadable(problem) => StartOutcome::Unreadable(problem),
        }
    }

    /// Founds a household with its first member and opens it.
    ///
    /// Slow on purpose, like every use of the PIN: run it off the UI thread.
    pub fn create_household(
        &mut self,
        draft: &HouseholdDraft,
        pin: &str,
    ) -> Result<CreateOutcome, SaveError> {
        let draft = match SetupRules::check_input(draft, pin) {
            Ok(draft) => draft,
            Err(problems) => return Ok(CreateOutcome::Invalid(problems)),
        };
        let keys = SecretProvider::draw_new_household_keys();
        let now = ClockProvider::read_clock();
        let known_devices = found_device_log(&draft.device_name, &keys, now);
        let anchor = known_devices.log.household_anchor;
        let household = HouseholdFactory::create(&draft, &keys.ids, anchor, now);
        let documents =
            HouseholdDocumentMapper::write_household(keys.ids.family_area_id, &household);
        let keyring = self.households.persist_household(
            pin,
            &keys.device_keys(),
            documents.clone(),
            &known_devices.log,
            &known_devices.decisions,
        )?;
        self.session.install_known_devices(known_devices);
        let _saving = self.session.wait_for_saving();
        self.session.open_session(OpenHousehold {
            keyring,
            area_keys: vec![keys.family_key, keys.personal_key.clone()],
            documents,
        });
        self.background_area.prepare(&keys.personal_key);
        Ok(CreateOutcome::Created(HouseholdSummary::from(&household)))
    }

    /// Opens the household with the app PIN. Slow on purpose.
    ///
    /// # Panics
    /// If [`SetupInteractors::start`] did not find a household before.
    pub fn unlock_app(&mut self, pin: &str) -> Result<UnlockOutcome, SaveError> {
        let personal_key = match self.personal_key.unlock(pin)? {
            PinCheck::Unlocked(key) => key,
            PinCheck::WrongPin => return Ok(UnlockOutcome::WrongPin),
            PinCheck::Wait(seconds) => return Ok(UnlockOutcome::Wait(seconds)),
        };
        // A sync must not save between loading and opening.
        let _saving = self.session.wait_for_saving();
        let keyring = self.session.read_locked_keyring();
        let area_keys = vec![keyring.family_key.clone(), personal_key.clone()];
        let documents = match self.areas.load_areas(&area_keys) {
            Ok(documents) => documents,
            Err(problem) => return Ok(UnlockOutcome::Unreadable(problem)),
        };
        let household = HouseholdDocumentMapper::read_household(&documents);
        self.session.open_session(OpenHousehold {
            keyring,
            area_keys,
            documents,
        });
        self.background_area.prepare(&personal_key);
        let log = self.session.read_known_devices().log;
        Ok(match SetupRules::determine_setup_state(&household, &log) {
            SetupState::Ready(summary) => UnlockOutcome::Ready(summary),
            SetupState::SheetMissing(summary) => UnlockOutcome::SheetMissing(summary),
        })
    }

    fn load_known_devices(&self) -> Result<KnownDevices, StoreProblem> {
        let log = self.device_log.load_log()?;
        let decisions = self.device_log.load_decisions()?;
        let access = DeviceLogRules::decide_access(&log, &decisions);
        Ok(KnownDevices {
            log,
            decisions,
            access,
            is_saved: true,
        })
    }
}

/// The device log of a new household: this device alone.
pub(crate) fn found_device_log(
    device_name: &str,
    keys: &NewHouseholdKeys,
    now: Timestamp,
) -> KnownDevices {
    let public_keys = keys.ids.device_public_keys;
    let nonce = keys.founding_nonce;
    let entry = LogEntryFactory::create_founding(device_name, public_keys, nonce, now);
    let entry = MessageSigner::sign_entry(&entry, &keys.device_secrets.endpoint)
        .expect("a founding entry of this device is valid");
    let log = MessageSigner::verify_log(entry.entry_id, vec![entry.signed])
        .expect("a founding entry is a whole log");
    let decisions = RemovalDecisions::default();
    let access = DeviceLogRules::decide_access(&log, &decisions);
    KnownDevices {
        log,
        decisions,
        access,
        is_saved: true,
    }
}

/// A device with made-up data, also for the tests of other interactors.
#[cfg(test)]
pub(crate) mod test_data {
    use std::collections::{BTreeMap, BTreeSet};

    use ed25519_dalek::{Signer, SigningKey};
    use mentalibra_core::{
        device_log::{
            DeviceAccess, DeviceLog, DeviceState, HouseholdAccess, JoinConsent, JoinOffer,
            LogChange, LogSheet, Ownership, Signature, SignedEntry, ValidSheet,
        },
        device_log_codec::DeviceLogCodec,
        device_log_merge::DeviceLogMerge,
        household::{
            AreaDocument, DeviceId, DevicePublicKeys, DeviceRemoval, MemberId, SheetId, SheetJoin,
        },
        log_identifiers::LogIdentifiers,
    };
    use mentalibra_store::{
        keys::{DeviceKeys, DeviceSecrets, Keyring, Secret},
        keystore_provider::test_data::memory_keystore,
        message_signer::MessageSigner,
    };
    use mentalibra_sync::rendezvous_provider::RendezvousProvider;
    use tempfile::{TempDir, tempdir};

    use super::*;
    use crate::{
        device_log_changes::DeviceLogChanges,
        log_entry_factory::LogEntryFactory,
        pairing_interactors::{PairingInteractors, PairingListeners},
        private_interactors::PrivateInteractors,
        sync_notices::SyncNotices,
        sync_queue::{SyncPauses, SyncQueue},
    };

    pub const PIN: &str = "123456";

    /// A queue that no thread listens to.
    pub fn unheard_queue() -> SyncQueue {
        SyncQueue::new(SyncPauses::default()).0
    }

    pub struct TestDevice {
        pub folder: TempDir,
        pub(crate) keystore: KeystoreProvider,
    }

    impl TestDevice {
        pub fn new() -> Self {
            Self {
                folder: tempdir().unwrap(),
                keystore: memory_keystore(),
            }
        }

        pub fn launch_app(&self, session: &Session) -> SetupInteractors {
            SetupInteractors::new(self.folder.path(), self.keystore.clone(), session.clone())
        }

        pub fn save_household(
            &self,
            keys: &DeviceKeys,
            areas: Vec<AreaDocument>,
            known: &KnownDevices,
        ) -> Keyring {
            let files = HouseholdFileProvider::new(self.folder.path());
            let keyring =
                KeyringStore::new(files.clone(), KeyringProtector::new(self.keystore.clone()));
            let device_log =
                DeviceLogStore::new(files.clone(), KeyringProtector::new(self.keystore.clone()));
            HouseholdStore::new(AreaStore::new(files), device_log, keyring)
                .persist_household(PIN, keys, areas, &known.log, &known.decisions)
                .unwrap()
        }

        pub fn private_interactors(&self, session: &Session) -> PrivateInteractors {
            PrivateInteractors::new(self.folder.path(), self.keystore.clone(), session.clone())
        }

        pub fn pairing_interactors(
            &self,
            session: &Session,
            rendezvous: RendezvousProvider,
            listeners: PairingListeners,
        ) -> PairingInteractors {
            let keystore = self.keystore.clone();
            PairingInteractors::new(
                self.folder.path(),
                keystore,
                session.clone(),
                rendezvous,
                unheard_queue(),
                SyncNotices::default(),
                listeners,
            )
        }
    }

    impl TestDevice {
        pub fn log_changes(&self, session: &Session) -> DeviceLogChanges {
            let store = DeviceLogStore::new(
                HouseholdFileProvider::new(self.folder.path()),
                KeyringProtector::new(self.keystore.clone()),
            );
            DeviceLogChanges::new(session.clone(), store)
        }

        /// Lets a new device in by the device log alone.
        pub fn add_device(&self, session: &Session, ownership: Ownership) -> DeviceSecrets {
            let secrets = SecretProvider::draw_device_secrets();
            let keys = secrets.public_keys();
            let offer = offer(session, ownership);
            let consent = consent_with(&offer, &secrets.endpoint, keys.sealing);
            let addition =
                LogEntryFactory::create_addition("Another device", keys, ownership, consent);
            self.log_changes(session).write(vec![addition]).unwrap();
            secrets
        }

        pub fn remove_device(&self, session: &Session, device_id: DeviceId) {
            let removal = LogEntryFactory::create_removal(&[device_id]);
            self.log_changes(session).write(removal).unwrap();
        }
    }

    /// Whatever a changed app on this device could write, signed by it.
    pub fn forge_entry(session: &Session, change: LogChange) -> SignedEntry {
        let secrets = session.read_locked_keyring().device_secrets;
        let log = session.read_known_devices().log;
        let author = secrets.public_keys().endpoint;
        let kind = match change {
            LogChange::Unknown { kind } => Some(u8::try_from(kind).unwrap()),
            _ => None,
        };
        let change = kind.map_or(change, |_| LogChange::EntriesCombined);
        let now = Timestamp { unix_millis: 1 };
        let mut entries = LogEntryFactory::create(&log, vec![change], author, now);
        let mut entry = entries.pop().unwrap();
        entry.affects_access = true;
        let mut bytes = DeviceLogCodec::encode_entry(&entry).unwrap();
        if let Some(kind) = kind {
            // Behind the anchor, the author and the parents.
            bytes[1 + 32 + 32 + 1 + 32 * entry.parents.len()] = kind;
        }
        let message = [b"mentalibra/device-log/1".as_slice(), &bytes].concat();
        let signature = SigningKey::from_bytes(secrets.endpoint.expose()).sign(&message);
        SignedEntry {
            bytes,
            signature: signature.to_bytes(),
        }
    }

    /// What a device that just founded a household knows.
    pub fn known_devices() -> KnownDevices {
        let keys = SecretProvider::draw_new_household_keys();
        found_device_log(&draft().device_name, &keys, Timestamp { unix_millis: 1 })
    }

    /// An active device. Nobody added it.
    pub fn device_access(number: u8, member_id: MemberId, name: &str) -> DeviceAccess {
        DeviceAccess {
            device_id: DeviceId::from_bytes([number; 16]),
            member_id,
            name: name.into(),
            public_keys: DevicePublicKeys {
                endpoint: [number; 32],
                sealing: [number; 32],
            },
            added_by: None,
            added_at: Timestamp { unix_millis: 0 },
            joined_with_sheet: None,
            state: DeviceState::Active,
            removal: None,
        }
    }

    pub fn joined_with_sheet(mut device: DeviceAccess) -> DeviceAccess {
        device.joined_with_sheet = Some(SheetJoin {
            sheet_id: SheetId::from_bytes([9; 16]),
            joined_at: Timestamp { unix_millis: 5 },
        });
        device
    }

    pub fn removed(mut device: DeviceAccess) -> DeviceAccess {
        device.state = DeviceState::Removed;
        device.removal = Some(DeviceRemoval {
            removed_at: Timestamp { unix_millis: 7 },
            removed_by: MemberId::from_bytes([1; 16]),
        });
        device
    }

    /// A sheet whose keys belong to no code.
    pub fn valid_sheet(number: u8, created_by: DeviceId) -> ValidSheet {
        ValidSheet {
            sheet: LogSheet {
                sheet_id: SheetId::from_bytes([number; 16]),
                salt: [0; 32],
                proof_public_key: [8; 32],
                sealing_public_key: [number; 32],
            },
            created_by,
            created_at: Timestamp { unix_millis: 1 },
        }
    }

    /// A device log that says exactly this.
    pub fn access_of(devices: &[DeviceAccess]) -> HouseholdAccess {
        HouseholdAccess {
            devices: devices.to_vec(),
            valid_sheet: None,
            disputed: Vec::new(),
            blocked_by: BTreeSet::new(),
        }
    }

    pub fn id_of(secrets: &DeviceSecrets) -> DeviceId {
        LogIdentifiers::device_id(&secrets.public_keys().endpoint)
    }

    /// The first device of a household and what it wrote.
    pub fn founding_log() -> (DeviceSecrets, DeviceLog) {
        let drawn = SecretProvider::draw_new_household_keys();
        let secrets = drawn.device_secrets;
        let now = Timestamp { unix_millis: 1 };
        let keys = secrets.public_keys();
        let entry = LogEntryFactory::create_founding("Phone", keys, drawn.founding_nonce, now);
        let entry = MessageSigner::sign_entry(&entry, &secrets.endpoint).unwrap();
        let log = DeviceLog {
            household_anchor: entry.entry_id,
            entries: BTreeMap::new(),
        };
        (secrets, DeviceLogMerge::add(log, [entry]))
    }

    /// The log after `author` wrote the change, knowing all of `log`.
    pub fn write_log(log: &DeviceLog, author: &DeviceSecrets, change: LogChange) -> DeviceLog {
        let endpoint = author.public_keys().endpoint;
        let now = Timestamp { unix_millis: 9 };
        let entries = LogEntryFactory::create(log, vec![change], endpoint, now);
        let signed = entries
            .iter()
            .map(|entry| MessageSigner::sign_entry(entry, &author.endpoint).unwrap());
        DeviceLogMerge::add(log.clone(), signed)
    }

    pub fn add_to_log(
        log: &DeviceLog,
        author: &DeviceSecrets,
        new: &DeviceSecrets,
        ownership: Ownership,
    ) -> DeviceLog {
        let offer = JoinOffer {
            household_anchor: log.household_anchor,
            added_by: author.public_keys().endpoint,
            ownership,
        };
        let consent = MessageSigner::sign_consent(&offer, new);
        let change =
            LogEntryFactory::create_addition("Tablet", new.public_keys(), ownership, consent);
        write_log(log, author, change)
    }

    pub fn remove_from_log(
        log: &DeviceLog,
        author: &DeviceSecrets,
        targets: &[DeviceId],
    ) -> DeviceLog {
        let changes = LogEntryFactory::create_removal(targets);
        write_log(log, author, changes[0].clone())
    }

    /// The offer of the device in `session`.
    pub fn offer(session: &Session, ownership: Ownership) -> JoinOffer {
        let keyring = session.read_locked_keyring();
        JoinOffer {
            household_anchor: session.read_known_devices().log.household_anchor,
            added_by: keyring.device_secrets.public_keys().endpoint,
            ownership,
        }
    }

    /// An honest consent, but to any sealing key.
    pub fn consent_with(offer: &JoinOffer, endpoint: &Secret, sealing: [u8; 32]) -> Signature {
        let consent = DeviceLogCodec::encode_consent(&JoinConsent {
            household_anchor: offer.household_anchor,
            added_by: offer.added_by,
            sealing_public_key: sealing,
            ownership: offer.ownership,
        });
        let message = [b"mentalibra/join-consent/1".as_slice(), &consent].concat();
        SigningKey::from_bytes(endpoint.expose())
            .sign(&message)
            .to_bytes()
    }

    /// What the device in `session` knows while a dispute concerns it.
    pub fn suspend(session: &Session) {
        let mut known = session.read_known_devices();
        let device_id = session.read_locked_keyring().device_id;
        let mut devices = known.access.devices.iter_mut();
        let own = devices.find(|device| device.device_id == device_id);
        own.unwrap().state = DeviceState::Suspended;
        session.install_known_devices(known);
    }

    /// The offer to a device that holds the valid sheet.
    pub fn sheet_offer(session: &Session) -> JoinOffer {
        let sheet = session.read_known_devices().access.valid_sheet.unwrap();
        offer(session, Ownership::WithSheet(sheet.sheet.sheet_id))
    }

    pub fn draft() -> HouseholdDraft {
        HouseholdDraft {
            household_name: "Sample household".into(),
            member_name: "Alex".into(),
            device_name: "Test phone".into(),
        }
    }

    pub fn summary() -> HouseholdSummary {
        HouseholdSummary {
            household_name: "Sample household".into(),
            member_names: vec!["Alex".into()],
        }
    }
}

/// The interactions on real files, with every object dropped in between.
#[cfg(test)]
mod tests {
    use std::fs;

    use mentalibra_core::log_identifiers::LogIdentifiers;

    use super::{test_data::*, *};

    fn launch(device: &TestDevice) -> SetupInteractors {
        device.launch_app(&Session::default())
    }

    #[test]
    fn new_device_has_no_household() {
        assert_eq!(
            launch(&TestDevice::new()).start(),
            StartOutcome::NoHousehold
        );
    }

    #[test]
    fn household_opens_with_the_pin_after_a_restart() {
        let device = TestDevice::new();
        let created = launch(&device).create_household(&draft(), PIN).unwrap();
        assert_eq!(created, CreateOutcome::Created(summary()));

        let mut app = launch(&device);
        assert_eq!(app.start(), StartOutcome::Locked);
        assert_eq!(
            app.unlock_app(PIN).unwrap(),
            UnlockOutcome::SheetMissing(summary())
        );
        assert_eq!(app.session.read_open_household().documents.len(), 3);
    }

    #[test]
    fn wrong_pin_opens_nothing_and_can_be_corrected() {
        let device = TestDevice::new();
        launch(&device).create_household(&draft(), PIN).unwrap();

        let mut app = launch(&device);
        app.start();
        assert_eq!(app.unlock_app("654321").unwrap(), UnlockOutcome::WrongPin);
        assert!(!app.session.is_open());
        assert_eq!(
            app.unlock_app(PIN).unwrap(),
            UnlockOutcome::SheetMissing(summary())
        );
        assert!(app.session.is_open());
        // A second tap on the button must not harm.
        assert_eq!(
            app.unlock_app(PIN).unwrap(),
            UnlockOutcome::SheetMissing(summary())
        );
    }

    #[test]
    fn fifth_wrong_pin_means_waiting() {
        let device = TestDevice::new();
        launch(&device).create_household(&draft(), PIN).unwrap();

        let mut app = launch(&device);
        app.start();
        for _ in 0..5 {
            assert_eq!(app.unlock_app("654321").unwrap(), UnlockOutcome::WrongPin);
        }
        assert!(matches!(
            app.unlock_app(PIN).unwrap(),
            UnlockOutcome::Wait(1..=30)
        ));
        assert!(!app.session.is_open());
    }

    #[test]
    fn founding_opens_the_household() {
        let device = TestDevice::new();
        let mut app = launch(&device);
        app.create_household(&draft(), PIN).unwrap();
        let open = app.session.read_open_household();
        assert_eq!(open.area_keys.len(), 3);
        assert_eq!(open.documents.len(), 3);
    }

    #[test]
    fn invalid_input_saves_nothing() {
        let device = TestDevice::new();
        let mut app = launch(&device);
        let outcome = app.create_household(&draft(), "12345").unwrap();
        assert_eq!(
            outcome,
            CreateOutcome::Invalid(vec![InputProblem::PinTooShort])
        );
        assert_eq!(fs::read_dir(device.folder.path()).unwrap().count(), 0);
        assert!(!app.session.is_open());
    }

    #[test]
    fn existing_household_is_never_overwritten() {
        let device = TestDevice::new();
        let mut app = launch(&device);
        app.create_household(&draft(), PIN).unwrap();
        let mut second = draft();
        second.household_name = "Other household".into();
        assert!(matches!(
            app.create_household(&second, PIN),
            Err(SaveError::HouseholdExists)
        ));

        let mut app = launch(&device);
        app.start();
        assert_eq!(
            app.unlock_app(PIN).unwrap(),
            UnlockOutcome::SheetMissing(summary())
        );
    }

    #[test]
    fn damaged_files_are_reported() {
        let device = TestDevice::new();
        launch(&device).create_household(&draft(), PIN).unwrap();

        let mut app = launch(&device);
        app.start();
        fs::remove_dir_all(device.folder.path().join("areas")).unwrap();
        assert!(matches!(
            app.unlock_app(PIN).unwrap(),
            UnlockOutcome::Unreadable(StoreProblem::AreaMissing(_))
        ));
        assert!(!app.session.is_open());

        fs::write(device.folder.path().join("keyring"), b"").unwrap();
        assert_eq!(
            launch(&device).start(),
            StartOutcome::Unreadable(StoreProblem::KeyringDamaged)
        );
    }

    #[test]
    fn a_household_begins_with_this_device_in_the_device_log() {
        let device = TestDevice::new();
        let session = Session::default();
        // Much longer than an entry of the log may be.
        let mut draft = draft();
        draft.device_name = "é".repeat(5_000);
        device
            .launch_app(&session)
            .create_household(&draft, PIN)
            .unwrap();
        let known = session.read_known_devices();
        assert_eq!(known.log.entries.len(), 1);
        let keyring = session.read_locked_keyring();
        let [own] = known.access.devices.as_slice() else {
            panic!("only this device");
        };
        assert_eq!(own.device_id, keyring.device_id);
        assert_eq!(own.public_keys, keyring.device_secrets.public_keys());
        let open = session.read_open_household();
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        let anchor = known.log.household_anchor;
        assert_eq!(household.household_id, LogIdentifiers::household_id(anchor));
        assert_eq!(household.members[0].member_id, own.member_id);

        let restarted = Session::default();
        assert_eq!(device.launch_app(&restarted).start(), StartOutcome::Locked);
        assert_eq!(restarted.read_known_devices(), known);
    }

    #[test]
    fn a_household_without_its_device_log_does_not_open() {
        let device = TestDevice::new();
        launch(&device).create_household(&draft(), PIN).unwrap();
        let folder = device.folder.path();
        for (file, problem) in [
            ("decisions", StoreProblem::DeviceLogDamaged),
            ("devices", StoreProblem::DeviceLogDamaged),
        ] {
            let content = fs::read(folder.join(file)).unwrap();
            fs::write(folder.join(file), b"damaged").unwrap();
            assert_eq!(launch(&device).start(), StartOutcome::Unreadable(problem));
            fs::write(folder.join(file), content).unwrap();
        }
        fs::remove_file(folder.join("devices")).unwrap();
        assert_eq!(
            launch(&device).start(),
            StartOutcome::Unreadable(StoreProblem::DeviceLogMissing)
        );
    }
}
