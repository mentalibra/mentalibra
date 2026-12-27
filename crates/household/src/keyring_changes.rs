//! Changes to the keyring besides the PIN attempts and the keys that are
//! replaced.

use mentalibra_store::{keyring_store::KeyringStore, keys::BackgroundKeys, save_error::SaveError};

use crate::session::Session;

/// Adds to the keyring of this device what it did not have before.
#[derive(Debug, Clone)]
pub struct KeyringChanges {
    keyrings: KeyringStore,
    session: Session,
}

impl KeyringChanges {
    pub const fn new(keyrings: KeyringStore, session: Session) -> Self {
        Self { keyrings, session }
    }

    /// Writes nothing if the keys are there already: they never change, as
    /// little as the personal key they come from.
    ///
    /// The caller waited for saving. Otherwise this could undo a PIN attempt
    /// that is counted at the same time, or a new family key.
    pub fn add_background_keys(&self, keys: BackgroundKeys) -> Result<(), SaveError> {
        let mut keyring = self.session.read_locked_keyring();
        if keyring.background.is_some() {
            return Ok(());
        }
        keyring.background = Some(keys);
        self.keyrings.rewrite_keyring(&keyring)?;
        self.session.replace_keyring(keyring);
        Ok(())
    }
}
