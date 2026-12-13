//! The household as it is held in memory while the app runs.

use mentalibra_core::household::AreaDocument;
use mentalibra_store::keys::{AreaKey, Keyring};

/// An unlocked household.
#[derive(Debug, Clone)]
pub struct OpenHousehold {
    pub keyring: Keyring,
    pub area_keys: Vec<AreaKey>,
    pub documents: Vec<AreaDocument>,
}

/// Holds the keyring and, once unlocked, the open household.
#[derive(Debug, Default)]
pub struct Session {
    state: State,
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
    pub fn hold_locked_keyring(&mut self, keyring: Keyring) {
        self.state = State::Locked(keyring);
    }

    /// The keyring. Stays readable once open, so unlocking twice is harmless.
    ///
    /// # Panics
    /// If no keyring is held yet.
    pub fn read_locked_keyring(&self) -> &Keyring {
        match &self.state {
            State::Locked(keyring) | State::Open(OpenHousehold { keyring, .. }) => keyring,
            State::Empty => panic!("the keyring is loaded at the start"),
        }
    }

    /// Opens the household.
    pub fn open_session(&mut self, household: OpenHousehold) {
        self.state = State::Open(household);
    }

    /// The open household.
    ///
    /// # Panics
    /// If the household is still locked.
    pub fn read_open_household(&self) -> &OpenHousehold {
        match &self.state {
            State::Open(household) => household,
            State::Empty | State::Locked(_) => panic!("the household is unlocked first"),
        }
    }

    /// Whether the household is unlocked.
    pub const fn is_open(&self) -> bool {
        matches!(self.state, State::Open(_))
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_store::{
        key_wrapper::KeyWrapper, keys::PinKey, secret_provider::SecretProvider,
    };

    use super::*;

    fn keyring() -> Keyring {
        let keys = SecretProvider::draw_new_household_keys();
        // Any key will do: these tests never open the personal key.
        let pin_key = PinKey(keys.device_secrets.sealing.clone());
        KeyWrapper::assemble_keyring(&pin_key, SecretProvider::draw_pin_parameters(), &keys)
    }

    #[test]
    fn keyring_is_readable_while_locked_and_open() {
        let keyring = keyring();
        let mut session = Session::default();
        assert!(!session.is_open());

        session.hold_locked_keyring(keyring.clone());
        assert!(!session.is_open());
        assert_eq!(session.read_locked_keyring().device_id, keyring.device_id);

        session.open_session(OpenHousehold {
            keyring: keyring.clone(),
            area_keys: vec![keyring.family_key.clone()],
            documents: Vec::new(),
        });
        assert!(session.is_open());
        assert_eq!(session.read_locked_keyring().device_id, keyring.device_id);
        assert_eq!(session.read_open_household().area_keys.len(), 1);
    }

    #[test]
    #[should_panic(expected = "unlocked first")]
    fn locked_household_cannot_be_read() {
        let mut session = Session::default();
        session.hold_locked_keyring(keyring());
        session.read_open_household();
    }
}
