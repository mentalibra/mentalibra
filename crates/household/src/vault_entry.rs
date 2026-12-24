//! Records the device-local vault in its keyring.

use mentalibra_store::{
    keyring_store::{KeyringStore, LoadedKeyring},
    keys::{Keyring, VaultWrap},
    save_error::SaveError,
};

use crate::session::Session;

#[derive(Debug)]
pub(crate) struct VaultEntry {
    keyrings: KeyringStore,
    session: Session,
}

impl VaultEntry {
    pub(crate) const fn new(keyrings: KeyringStore, session: Session) -> Self {
        Self { keyrings, session }
    }

    /// The caller holds the session's saving guard.
    pub(crate) fn record(&self, wrap: VaultWrap) -> Result<(), SaveError> {
        self.record_with(wrap, |keyring| self.keyrings.rewrite_keyring(keyring))
    }

    pub(crate) fn record_with(
        &self,
        wrap: VaultWrap,
        rewrite: impl FnOnce(&Keyring) -> Result<(), SaveError>,
    ) -> Result<(), SaveError> {
        let mut keyring = self.session.read_locked_keyring();
        keyring.vault = Some(wrap);
        match rewrite(&keyring) {
            Ok(()) => self.session.replace_keyring(keyring),
            Err(error) => {
                match self.keyrings.load_keyring() {
                    LoadedKeyring::Found(saved) => self.session.replace_keyring(saved),
                    LoadedKeyring::Missing | LoadedKeyring::Unreadable(_) => {
                        self.session.block_vault_access();
                    }
                }
                return Err(error);
            }
        }
        Ok(())
    }
}
