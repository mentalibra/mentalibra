//! The household as it is held in memory while the app runs.

use std::{
    fmt,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use mentalibra_core::{
    device_log::{DeviceLog, HouseholdAccess, LogSheet, RemovalDecisions},
    household::{AreaDocument, AreaId},
};
use mentalibra_store::keys::{AreaKey, KeyedArea, Keyring, PinAttemptRecord};

/// An unlocked household.
#[derive(Debug)]
pub struct OpenHousehold {
    pub keyring: Keyring,
    pub area_keys: Vec<AreaKey>,
    pub documents: Vec<AreaDocument>,
}

impl OpenHousehold {
    /// The family document with its key.
    ///
    /// # Panics
    /// If the family document is not open. It always is, see
    /// `HouseholdDocumentMapper::read_household`.
    pub fn into_family_area(self) -> KeyedArea {
        let key = self.keyring.family_key;
        let document = self
            .documents
            .into_iter()
            .find(|document| document.area_id == key.area_id)
            .expect("an open household has its family document");
        KeyedArea { document, key }
    }

    /// An open area with its key. `None` if it is not open.
    pub fn into_area(self, area_id: AreaId) -> Option<KeyedArea> {
        let mut documents = self.documents.into_iter();
        let mut keys = self.area_keys.into_iter();
        Some(KeyedArea {
            document: documents.find(|document| document.area_id == area_id)?,
            key: keys.find(|key| key.area_id == area_id)?,
        })
    }

    /// The background document with its key, if this device has it. Which one
    /// that is says the keyring, never a document.
    pub fn into_background_area(self) -> Option<KeyedArea> {
        let area_id = self.keyring.background.as_ref()?.area_key.area_id;
        self.into_area(area_id)
    }

    /// The private document with its key, if it is open.
    pub fn into_private_area(self) -> Option<KeyedArea> {
        let private = self.keyring.personal_key_wrapped.area_id;
        self.into_area(private)
    }

    /// Adds the private area, unless it is open here anyway.
    #[must_use]
    pub fn with_private_area(mut self, area: Option<KeyedArea>) -> Self {
        let is_open = |area: &KeyedArea| {
            let mut keys = self.area_keys.iter();
            keys.any(|key| key.area_id == area.key.area_id)
        };
        if let Some(area) = area.filter(|area| !is_open(area)) {
            self.area_keys.push(area.key);
            self.documents.push(area.document);
        }
        self
    }
}

/// What this device knows about the devices of the household.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownDevices {
    pub log: DeviceLog,
    /// The answers given on this device.
    pub decisions: RemovalDecisions,
    /// Worked out from the other two.
    pub access: HouseholdAccess,
    /// Whether the log lies on the disk like this. Until then no area is
    /// shared: after a restart this device would not know it any more.
    pub is_saved: bool,
}

/// Called whenever this device learned something about the devices.
pub type AccessListener = Arc<dyn Fn(&HouseholdAccess) + Send + Sync>;

/// Called with the session, and with whether the private area is open now,
/// right after it was opened or closed. Unlocking the app does not count.
/// Whoever opens or closes it waits for the listener, which must neither do so
/// itself nor save anything.
pub type PrivateAreaListener = Arc<dyn Fn(&Session, bool) + Send + Sync>;

/// Holds the keyring and, once unlocked, the open household. Clones share the
/// same household, so that all interactions see each other's changes.
#[derive(Clone, Default)]
pub struct Session {
    state: Arc<Mutex<SessionState>>,
    saving: Arc<Mutex<()>>,
    access_listener: Arc<Mutex<Option<AccessListener>>>,
    private_area_listener: Arc<Mutex<Option<PrivateAreaListener>>>,
    switching: Arc<Mutex<()>>,
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Session")
    }
}

/// Which sheet the file of the private area names.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PersonalSheet {
    /// The area was not open since the app started.
    #[default]
    Unknown,
    Missing,
    Named(LogSheet),
}

impl From<Option<LogSheet>> for PersonalSheet {
    fn from(sheet: Option<LogSheet>) -> Self {
        sheet.map_or(Self::Missing, Self::Named)
    }
}

#[derive(Debug, Default)]
struct SessionState {
    household: State,
    known_devices: Option<KnownDevices>,
    personal_sheet: PersonalSheet,
    open_vault: Option<KeyedArea>,
    lock_generation: u64,
    vault_access_blocked: bool,
}

impl SessionState {
    fn forget_vault(&mut self) {
        self.lock_generation = self.lock_generation.wrapping_add(1);
        self.open_vault = None;
    }

    fn forget_private_area(&mut self) {
        self.forget_vault();
        if let State::Open(open) = &mut self.household {
            let kept = keys_without_pin(&open.keyring);
            let is_kept = |area_id| kept.iter().any(|key| key.area_id == area_id);
            // Dropping a key overwrites its secret.
            open.area_keys.retain(|key| is_kept(key.area_id));
            open.documents.retain(|document| is_kept(document.area_id));
        }
    }

    fn documents(&mut self) -> &mut [AreaDocument] {
        match &mut self.household {
            State::Open(open) => &mut open.documents,
            State::Locked(locked) => &mut locked.documents,
            State::Empty => &mut [],
        }
    }

    fn is_private_area_open(&self) -> bool {
        let State::Open(open) = &self.household else {
            return false;
        };
        let private = open.keyring.personal_key_wrapped.area_id;
        open.area_keys.iter().any(|key| key.area_id == private)
    }
}

/// What this device can read without the app PIN.
#[derive(Debug)]
struct LockedHousehold {
    keyring: Keyring,
    /// The family area, or nothing if it could not be read, and the
    /// background area.
    documents: Vec<AreaDocument>,
}

#[derive(Debug, Default)]
enum State {
    #[default]
    Empty,
    Locked(LockedHousehold),
    Open(OpenHousehold),
}

impl Session {
    /// Keeps the household until the app PIN opens it. The family area is
    /// there for syncing in the meantime, never for the pages.
    pub fn hold_locked_household(&self, keyring: Keyring, family_area: Option<AreaDocument>) {
        self.switch_private_area(|state| {
            state.forget_vault();
            state.household = State::Locked(LockedHousehold {
                keyring,
                documents: family_area.into_iter().collect(),
            });
        });
    }

    /// The keyring. Stays readable once open, so unlocking twice is harmless.
    ///
    /// # Panics
    /// If no keyring is held yet.
    pub fn read_locked_keyring(&self) -> Keyring {
        match &self.state().household {
            State::Locked(LockedHousehold { keyring, .. })
            | State::Open(OpenHousehold { keyring, .. }) => keyring.clone(),
            State::Empty => panic!("the keyring is loaded at the start"),
        }
    }

    /// Keeps what is known about the devices, locked or open, and tells the
    /// listener.
    pub fn install_known_devices(&self, known_devices: KnownDevices) {
        let access = known_devices.access.clone();
        self.state().known_devices = Some(known_devices);
        let listener = self.access_listener().clone();
        if let Some(listener) = listener {
            listener(&access);
        }
    }

    /// Replaces an earlier listener.
    pub fn listen_for_access(&self, listener: AccessListener) {
        *self.access_listener() = Some(listener);
    }

    /// Replaces an earlier listener.
    pub fn listen_for_private_area(&self, listener: PrivateAreaListener) {
        *self.private_area_listener() = Some(listener);
    }

    /// # Panics
    /// If no household is held yet.
    pub fn read_known_devices(&self) -> KnownDevices {
        let known_devices = self.state().known_devices.clone();
        known_devices.expect("the device log is loaded together with the keyring")
    }

    /// Opens the household. A background area that is held already stays.
    pub fn open_session(&self, mut household: OpenHousehold) {
        // Whatever closing the area still ends must not hit what starts now.
        let _switching = self.wait_for_switching();
        let mut state = self.state();
        state.forget_vault();
        if let Some(keys) = &household.keyring.background {
            let area_id = keys.area_key.area_id;
            let mut held = state.documents().iter_mut();
            if let Some(area) = held.find(|area| area.area_id == area_id) {
                household.area_keys.push(keys.area_key.clone());
                household.documents.push(copy_area(area));
            }
        }
        state.household = State::Open(household);
    }

    /// A copy of the open household. Changes to it count once they are merged
    /// with `AreaChanges`.
    ///
    /// # Panics
    /// If the household is still locked.
    pub fn read_open_household(&self) -> OpenHousehold {
        copy_household(open_household(&mut self.state().household))
    }

    /// A copy of what may be synced right now: every open area, or only the
    /// family area and the background area while the app is locked. `None`
    /// without a household.
    pub fn read_syncable_household(&self) -> Option<OpenHousehold> {
        let mut syncable = match &mut self.state().household {
            State::Open(open) => copy_household(open),
            State::Locked(LockedHousehold { keyring, documents }) => {
                let is_held = |key: &AreaKey| {
                    let mut held = documents.iter();
                    held.any(|document| document.area_id == key.area_id)
                };
                if !is_held(&keyring.family_key) {
                    return None;
                }
                let mut area_keys = keys_without_pin(keyring);
                area_keys.retain(is_held);
                OpenHousehold {
                    keyring: keyring.clone(),
                    area_keys,
                    documents: documents.iter_mut().map(copy_area).collect(),
                }
            }
            State::Empty => return None,
        };
        syncable.keyring.vault = None;
        syncable.keyring.vault_attempts = PinAttemptRecord::default();
        Some(syncable)
    }

    /// Replaces an open area with what `change` makes of it, without letting
    /// anybody else in between. Returns the new version, or `None` if the
    /// area is not open. While the app is locked, the private area is not.
    pub fn change_open_area(
        &self,
        area_id: AreaId,
        change: impl FnOnce(AreaDocument) -> AreaDocument,
    ) -> Option<AreaDocument> {
        let mut state = self.state();
        let mut documents = state.documents().iter_mut();
        let area = documents.find(|area| area.area_id == area_id)?;
        *area = change(area.clone());
        Some(area.clone())
    }

    /// Lets one change after the other be saved, so that an older version
    /// never replaces a newer one on the disk. Ends when dropped.
    pub fn wait_for_saving(&self) -> MutexGuard<'_, ()> {
        self.saving.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Replaces the keyring, locked or open, for example after a PIN attempt.
    ///
    /// # Panics
    /// If no keyring is held yet.
    pub fn replace_keyring(&self, keyring: Keyring) {
        match &mut self.state().household {
            State::Locked(LockedHousehold { keyring: held, .. })
            | State::Open(OpenHousehold { keyring: held, .. }) => {
                *held = keyring;
            }
            State::Empty => panic!("the keyring is loaded at the start"),
        }
    }

    /// Adds the private area, or replaces it if it is open already.
    ///
    /// # Panics
    /// If the household is still locked.
    pub fn open_private_area(&self, area: KeyedArea) {
        self.switch_private_area(|state| {
            let open = open_household(&mut state.household);
            let area_id = area.key.area_id;
            open.area_keys.retain(|key| key.area_id != area_id);
            open.documents
                .retain(|document| document.area_id != area_id);
            open.area_keys.push(area.key);
            open.documents.push(area.document);
        });
    }

    /// Keeps the background area, locked or open, in place of the one held
    /// before.
    ///
    /// # Panics
    /// If no household is held yet.
    pub fn hold_background_area(&self, area: KeyedArea) {
        let KeyedArea { document, key } = area;
        let mut state = self.state();
        let documents = match &mut state.household {
            State::Locked(locked) => &mut locked.documents,
            State::Open(open) => {
                open.area_keys.retain(|held| held.area_id != key.area_id);
                open.area_keys.push(key);
                &mut open.documents
            }
            State::Empty => panic!("a background area belongs to a loaded household"),
        };
        documents.retain(|held| held.area_id != document.area_id);
        documents.push(document);
    }

    /// Installs the saved family document and its active key together.
    pub fn install_family_area(&self, keyring: Keyring, area: AreaDocument) {
        let mut state = self.state();
        match &mut state.household {
            State::Locked(locked) => {
                locked.keyring = keyring;
                locked
                    .documents
                    .retain(|document| document.area_id != area.area_id);
                locked.documents.push(area);
            }
            State::Open(open) => {
                let area_id = area.area_id;
                open.area_keys.retain(|key| key.area_id != area_id);
                open.area_keys.push(keyring.family_key.clone());
                open.keyring = keyring;
                open.documents
                    .retain(|document| document.area_id != area_id);
                open.documents.push(area);
            }
            State::Empty => panic!("a family area belongs to a loaded household"),
        }
    }

    /// Drops every area that needs the app PIN, keys included. Does nothing
    /// while the household is locked.
    pub fn forget_private_area(&self) {
        self.switch_private_area(SessionState::forget_private_area);
    }

    /// The same, but nothing happens if the area is closed already. Waits for
    /// whoever is just closing it.
    pub fn close_private_area_again(&self) {
        self.switch_private_area(|state| {
            if state.is_private_area_open() {
                state.forget_private_area();
            }
        });
    }

    /// Tells the listener if the change opened or closed the private area,
    /// once the session can be used again. One switch after the other: whoever
    /// finds the area closed may rely on what the listener does about it.
    fn switch_private_area(&self, change: impl FnOnce(&mut SessionState)) {
        let _switching = self.wait_for_switching();
        let mut state = self.state();
        let was_open = state.is_private_area_open();
        change(&mut state);
        let is_open = state.is_private_area_open();
        drop(state);
        let listener = self.private_area_listener().clone();
        if let Some(listener) = listener.filter(|_| is_open != was_open) {
            listener(self, is_open);
        }
    }

    /// Notes which personal sheet the file of the private area names from now
    /// on. The caller waited for saving.
    pub fn note_personal_sheet(&self, sheet: PersonalSheet) {
        self.state().personal_sheet = sheet;
    }

    /// The personal sheet noted last, also while the area is locked.
    pub fn read_personal_sheet(&self) -> PersonalSheet {
        self.state().personal_sheet
    }

    /// Whether the area is in memory, locked or open.
    pub fn is_area_held(&self, area_id: AreaId) -> bool {
        let mut state = self.state();
        let mut documents = state.documents().iter();
        documents.any(|area| area.area_id == area_id)
    }

    /// Whether the own private area is open.
    pub fn is_private_area_open(&self) -> bool {
        self.state().is_private_area_open()
    }

    pub fn lock_generation(&self) -> u64 {
        self.state().lock_generation
    }

    /// Installs the vault only while the private area stays open and no
    /// lock has intervened since this interaction started.
    pub fn open_vault(&self, area: KeyedArea, generation: u64) -> bool {
        let mut state = self.state();
        if state.lock_generation != generation || !state.is_private_area_open() {
            return false;
        }
        state.open_vault = Some(area);
        true
    }

    pub fn forget_vault(&self) {
        self.state().forget_vault();
    }

    pub fn is_vault_open(&self) -> bool {
        self.state().open_vault.is_some()
    }

    pub(crate) fn has_vault(&self) -> bool {
        match &self.state().household {
            State::Open(open) => open.keyring.vault.is_some(),
            State::Locked(locked) => locked.keyring.vault.is_some(),
            State::Empty => false,
        }
    }

    pub(crate) fn block_vault_access(&self) {
        let mut state = self.state();
        state.vault_access_blocked = true;
        state.forget_vault();
    }

    pub(crate) fn vault_access_blocked(&self) -> bool {
        self.state().vault_access_blocked
    }

    /// Whether the household is unlocked.
    pub fn is_open(&self) -> bool {
        matches!(self.state().household, State::Open(_))
    }

    fn wait_for_switching(&self) -> MutexGuard<'_, ()> {
        self.switching
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn access_listener(&self) -> MutexGuard<'_, Option<AccessListener>> {
        let listener = self.access_listener.lock();
        listener.unwrap_or_else(PoisonError::into_inner)
    }

    fn private_area_listener(&self) -> MutexGuard<'_, Option<PrivateAreaListener>> {
        let listener = self.private_area_listener.lock();
        listener.unwrap_or_else(PoisonError::into_inner)
    }

    /// The state stays consistent even if an interaction panicked: it is only
    /// ever replaced as a whole.
    fn state(&self) -> MutexGuard<'_, SessionState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The keys that open their areas while the app is locked.
fn keys_without_pin(keyring: &Keyring) -> Vec<AreaKey> {
    let background = keyring
        .background
        .as_ref()
        .map(|keys| keys.area_key.clone());
    std::iter::once(keyring.family_key.clone())
        .chain(background)
        .collect()
}

fn copy_household(open: &mut OpenHousehold) -> OpenHousehold {
    OpenHousehold {
        keyring: open.keyring.clone(),
        area_keys: open.area_keys.clone(),
        documents: open.documents.iter_mut().map(copy_area).collect(),
    }
}

/// A fork, not a clone: two changed clones would claim to be the same author
/// and could not be merged.
fn copy_area(area: &mut AreaDocument) -> AreaDocument {
    AreaDocument {
        area_id: area.area_id,
        document: area.document.fork(),
    }
}

fn open_household(state: &mut State) -> &mut OpenHousehold {
    match state {
        State::Open(household) => household,
        State::Empty | State::Locked(_) => panic!("the household is unlocked first"),
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, thread, time::Duration};

    use mentalibra_core::device_log::EntryId;
    use mentalibra_core::{
        area_merge::AreaMerge,
        household::{HouseholdDraft, Member, MemberId, Timestamp},
        household_document_mapper::HouseholdDocumentMapper,
        household_factory::HouseholdFactory,
    };
    use mentalibra_store::{
        key_wrapper::KeyWrapper,
        keys::{NewHouseholdKeys, PinKey},
        secret_provider::SecretProvider,
    };

    use super::*;
    use crate::setup_interactors::test_data::known_devices;

    fn keyring(keys: &NewHouseholdKeys) -> Keyring {
        // Any key will do: these tests never open the personal key.
        let pin_key = PinKey(keys.device_secrets.sealing.clone());
        KeyWrapper::assemble_keyring(
            &pin_key,
            SecretProvider::draw_pin_parameters(),
            &keys.device_keys(),
        )
    }

    fn open_household() -> OpenHousehold {
        let keys = SecretProvider::draw_new_household_keys();
        let draft = HouseholdDraft {
            household_name: "Sample household".into(),
            member_name: "Alex".into(),
            device_name: "Test phone".into(),
        };
        let now = Timestamp { unix_millis: 0 };
        OpenHousehold {
            keyring: keyring(&keys),
            documents: HouseholdDocumentMapper::write_household(
                keys.ids.family_area_id,
                &HouseholdFactory::create(&draft, &keys.ids, EntryId([1; 32]), now),
            ),
            area_keys: vec![keys.family_key, keys.personal_key],
        }
    }

    fn with_member(mut area: KeyedArea, number: u8) -> KeyedArea {
        let member = Member {
            member_id: MemberId::from_bytes([number; 16]),
            name: format!("Member {number}"),
        };
        area.document = HouseholdDocumentMapper::write_member(area.document, &member);
        area
    }

    fn member_names(documents: &[AreaDocument]) -> Vec<String> {
        let mut names: Vec<_> = HouseholdDocumentMapper::read_household(documents)
            .members
            .into_iter()
            .map(|member| member.name)
            .collect();
        names.sort();
        names
    }

    #[test]
    fn keyring_is_readable_while_locked_and_open() {
        let open = open_household();
        let device_id = open.keyring.device_id;
        let session = Session::default();
        assert!(!session.is_open());

        session.hold_locked_household(open.keyring.clone(), None);
        assert!(!session.is_open());
        assert_eq!(session.read_locked_keyring().device_id, device_id);

        session.open_session(open);
        assert!(session.is_open());
        assert_eq!(session.read_locked_keyring().device_id, device_id);
        assert_eq!(session.read_open_household().area_keys.len(), 2);
    }

    #[test]
    #[should_panic(expected = "unlocked first")]
    fn locked_household_cannot_be_read() {
        let session = Session::default();
        session.hold_locked_household(open_household().keyring, None);
        session.read_open_household();
    }

    #[test]
    fn locked_household_syncs_only_its_family_area() {
        let session = Session::default();
        assert!(session.read_syncable_household().is_none());
        let open = open_household();
        let family = open.keyring.family_key.area_id;
        let private = open.area_keys[1].area_id;
        session.hold_locked_household(open.keyring.clone(), None);
        assert!(session.read_syncable_household().is_none());
        assert!(session.change_open_area(family, |area| area).is_none());

        let documents = open.documents;
        let family_area = documents.iter().find(|area| area.area_id == family);
        session.hold_locked_household(open.keyring, family_area.cloned());
        assert!(!session.is_open());
        let copy = session.read_syncable_household().unwrap();
        assert_eq!(copy.area_keys.len(), 1);
        assert!(session.change_open_area(private, |area| area).is_none());
        let changed = with_member(copy.into_family_area(), 1);
        session.change_open_area(family, |area| {
            AreaMerge::run(area, changed.document).unwrap().document
        });
        let copy = session.read_syncable_household().unwrap();
        assert_eq!(member_names(&copy.documents), ["Alex", "Member 1"]);
    }

    #[test]
    fn changes_made_at_the_same_time_are_all_kept() {
        let session = Session::default();
        session.open_session(open_household());
        let one = session.read_open_household().into_family_area();
        let other = session.read_open_household().into_family_area();

        let merge = |session: &Session, changed: KeyedArea| {
            session.change_open_area(changed.document.area_id, |open| {
                AreaMerge::run(open, changed.document).unwrap().document
            })
        };
        merge(&session, with_member(one, 1));
        let merged = merge(&session.clone(), with_member(other, 2)).unwrap();

        let expected = ["Alex", "Member 1", "Member 2"];
        assert_eq!(member_names(&[merged]), expected);
        let open = session.read_open_household();
        assert_eq!(member_names(&open.documents), expected);
        assert_eq!(open.documents.len(), 2);
    }

    #[test]
    fn copy_changes_nothing_until_it_is_merged() {
        let session = Session::default();
        session.open_session(open_household());
        with_member(session.read_open_household().into_family_area(), 1);
        assert_eq!(
            member_names(&session.read_open_household().documents),
            ["Alex"]
        );
    }

    #[test]
    fn whoever_listens_hears_every_news_about_the_devices() {
        let session = Session::default();
        session.install_known_devices(known_devices());
        let heard = Arc::new(Mutex::new(Vec::new()));
        let (hearing, reading) = (heard.clone(), session.clone());
        session.listen_for_access(Arc::new(move |access| {
            // It may read the session.
            assert_eq!(reading.read_known_devices().access, *access);
            hearing.lock().unwrap().push(access.clone());
        }));
        let known = known_devices();
        session.clone().install_known_devices(known.clone());
        assert_eq!(*heard.lock().unwrap(), [known.access]);
    }

    #[test]
    fn whoever_listens_hears_when_the_private_area_opens_or_closes() {
        let session = Session::default();
        let heard = Arc::new(Mutex::new(Vec::<bool>::new()));
        let hearing = heard.clone();
        session.listen_for_private_area(Arc::new(move |session, is_open| {
            // It may read the session.
            assert_eq!(session.is_private_area_open(), is_open);
            hearing.lock().unwrap().push(is_open);
        }));
        let tell = || std::mem::take(&mut *heard.lock().unwrap());

        session.open_session(open_household());
        let area = session.read_open_household().into_private_area().unwrap();
        assert!(tell().is_empty());
        session.forget_private_area();
        session.forget_private_area();
        assert_eq!(tell(), [false]);
        session.open_private_area(area);
        let again = session.read_open_household().into_private_area().unwrap();
        session.open_private_area(again);
        assert_eq!(tell(), [true]);
        let keyring = session.read_locked_keyring();
        session.hold_locked_household(keyring, None);
        assert_eq!(tell(), [false]);
    }

    #[test]
    fn nobody_finds_the_private_area_closed_before_the_listener_is_done() {
        let session = Session::default();
        session.open_session(open_household());
        let (told, hears) = mpsc::channel();
        let (finish, finished) = mpsc::channel::<()>();
        let finished = Mutex::new(finished);
        session.listen_for_private_area(Arc::new(move |_, _| {
            told.send(()).unwrap();
            let _ = finished.lock().unwrap().recv();
        }));
        let start = |action: fn(&Session)| {
            let session = session.clone();
            thread::spawn(move || action(&session))
        };
        let first = start(Session::forget_private_area);
        hears.recv_timeout(Duration::from_secs(10)).unwrap();
        let others = [
            start(Session::forget_private_area),
            start(Session::close_private_area_again),
            start(|session| session.open_session(open_household())),
        ];
        thread::sleep(Duration::from_millis(100));
        assert!(others.iter().all(|other| !other.is_finished()));
        drop(finish);
        first.join().unwrap();
        for other in others {
            other.join().unwrap();
        }
    }

    #[test]
    fn debug_output_tells_no_secrets() {
        assert_eq!(format!("{:?}", Session::default()), "Session");
    }
}
