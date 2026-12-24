//! Opens the vault key and remembers its password attempts on this device.

use mentalibra_core::household::StoreProblem;
use mentalibra_store::{
    key_wrapper::{KeyWrapper, WrongPassword},
    keyring_store::{KeyringStore, LoadedKeyring},
    keys::{AreaKey, Keyring, PinAttemptRecord, PinKey, PinParameters},
    save_error::SaveError,
};

use crate::{
    clock_provider::ClockProvider,
    pin_attempts::{PinAttempts, WaitSeconds},
    session::Session,
    vault_rules::VaultRules,
};

#[derive(Debug)]
pub(crate) enum VaultCheck {
    Unlocked(AreaKey),
    WrongPassword,
    Wait(u32),
    Locked,
}

#[derive(Debug)]
pub(crate) struct VaultKey {
    keyrings: KeyringStore,
    session: Session,
}

impl VaultKey {
    pub(crate) const fn new(keyrings: KeyringStore, session: Session) -> Self {
        Self { keyrings, session }
    }

    /// The caller holds the session's saving guard.
    pub(crate) fn unlock(
        &self,
        password: &str,
        derive: impl FnOnce(&str, &PinParameters) -> PinKey,
    ) -> Result<VaultCheck, StoreProblem> {
        let now = ClockProvider::read_clock();
        let keyring = self.session.read_locked_keyring();
        let Some(wrap) = keyring.vault else {
            return Ok(VaultCheck::Locked);
        };
        if let Err(WaitSeconds(seconds)) = PinAttempts::check_attempts(&keyring.vault_attempts, now)
        {
            return Ok(VaultCheck::Wait(seconds));
        }
        VaultRules::check_parameters(&wrap)?;
        let pin_key = derive(password, &wrap.pin_parameters);
        let (check, record) = match KeyWrapper::unlock_vault_key(&pin_key, &wrap) {
            Ok(key) => (VaultCheck::Unlocked(key), PinAttempts::forget_attempts()),
            Err(WrongPassword) => (
                VaultCheck::WrongPassword,
                PinAttempts::note_failed_attempt(keyring.vault_attempts, now),
            ),
        };
        let failed_attempt = matches!(check, VaultCheck::WrongPassword);
        self.remember_attempts_with(record, failed_attempt, |keyring| {
            self.keyrings.rewrite_keyring(keyring)
        })
        .map_err(|_| StoreProblem::KeyringDamaged)?;
        Ok(check)
    }

    pub(crate) fn remember_attempts_with(
        &self,
        record: PinAttemptRecord,
        failed_attempt: bool,
        rewrite: impl FnOnce(&Keyring) -> Result<(), SaveError>,
    ) -> Result<(), SaveError> {
        let mut keyring = self.session.read_locked_keyring();
        keyring.vault_attempts = record;
        match rewrite(&keyring) {
            Ok(()) => self.session.replace_keyring(keyring),
            Err(error) => {
                match self.keyrings.load_keyring() {
                    LoadedKeyring::Found(saved) => {
                        let recorded = saved.vault_attempts == record;
                        self.session.replace_keyring(saved);
                        if failed_attempt && !recorded {
                            self.session.block_vault_access();
                        }
                    }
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
