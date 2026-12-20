//! The household as it is held in memory while the app runs.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mentalibra_core::household::{AreaDocument, AreaId};
use mentalibra_store::keys::{AreaKey, KeyedArea, Keyring};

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
}

/// Holds the keyring and, once unlocked, the open household. Clones share the
/// same household, so that all interactions see each other's changes.
#[derive(Debug, Clone, Default)]
pub struct Session {
    state: Arc<Mutex<State>>,
    saving: Arc<Mutex<()>>,
}

#[derive(Debug, Default)]
enum State {
    #[default]
    Empty,
    Locked(Keyring),
    Open(OpenHousehold),
}

impl Session {
    /// Keeps the keyring until the app PIN opens it.
    pub fn hold_locked_keyring(&self, keyring: Keyring) {
        *self.state() = State::Locked(keyring);
    }

    /// The keyring. Stays readable once open, so unlocking twice is harmless.
    ///
    /// # Panics
    /// If no keyring is held yet.
    pub fn read_locked_keyring(&self) -> Keyring {
        match &*self.state() {
            State::Locked(keyring) | State::Open(OpenHousehold { keyring, .. }) => keyring.clone(),
            State::Empty => panic!("the keyring is loaded at the start"),
        }
    }

    /// Opens the household.
    pub fn open_session(&self, household: OpenHousehold) {
        *self.state() = State::Open(household);
    }

    /// A copy of the open household. Changes to it count once they are merged
    /// with `AreaChanges`.
    ///
    /// # Panics
    /// If the household is still locked.
    pub fn read_open_household(&self) -> OpenHousehold {
        let mut state = self.state();
        let open = open_household(&mut state);
        OpenHousehold {
            keyring: open.keyring.clone(),
            area_keys: open.area_keys.clone(),
            // A fork, not a clone: two changed clones would claim to be the
            // same author and could not be merged.
            documents: open
                .documents
                .iter_mut()
                .map(|area| AreaDocument {
                    area_id: area.area_id,
                    document: area.document.fork(),
                })
                .collect(),
        }
    }

    /// Replaces an open area with what `change` makes of it, without letting
    /// anybody else in between. Returns the new version, or `None` if the
    /// area is not open.
    ///
    /// # Panics
    /// If the household is still locked.
    pub fn change_open_area(
        &self,
        area_id: AreaId,
        change: impl FnOnce(AreaDocument) -> AreaDocument,
    ) -> Option<AreaDocument> {
        let mut state = self.state();
        let area = open_household(&mut state)
            .documents
            .iter_mut()
            .find(|area| area.area_id == area_id)?;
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
        match &mut *self.state() {
            State::Locked(held) | State::Open(OpenHousehold { keyring: held, .. }) => {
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
        let mut state = self.state();
        let open = open_household(&mut state);
        let area_id = area.key.area_id;
        open.area_keys.retain(|key| key.area_id != area_id);
        open.documents
            .retain(|document| document.area_id != area_id);
        open.area_keys.push(area.key);
        open.documents.push(area.document);
    }

    /// Drops every area but the family area, keys included. Does nothing
    /// while the household is locked.
    pub fn forget_private_area(&self) {
        if let State::Open(open) = &mut *self.state() {
            let family = open.keyring.family_key.area_id;
            // Dropping a key overwrites its secret.
            open.area_keys.retain(|key| key.area_id == family);
            open.documents.retain(|document| document.area_id == family);
        }
    }

    /// Whether more than the family area is open.
    pub fn is_private_area_open(&self) -> bool {
        match &*self.state() {
            State::Open(open) => open.area_keys.len() > 1,
            State::Empty | State::Locked(_) => false,
        }
    }

    /// Whether the household is unlocked.
    pub fn is_open(&self) -> bool {
        matches!(*self.state(), State::Open(_))
    }

    /// The state stays consistent even if an interaction panicked: it is only
    /// ever replaced as a whole.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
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
                &HouseholdFactory::create(&draft, &keys.ids, now),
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

        session.hold_locked_keyring(open.keyring.clone());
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
        session.hold_locked_keyring(open_household().keyring);
        session.read_open_household();
    }

    #[test]
    fn changes_made_at_the_same_time_are_all_kept() {
        let session = Session::default();
        session.open_session(open_household());
        let one = session.read_open_household().into_family_area();
        let other = session.read_open_household().into_family_area();

        let merge = |session: &Session, changed: KeyedArea| {
            session.change_open_area(changed.document.area_id, |open| {
                AreaMerge::run(open, changed.document).unwrap()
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
}
