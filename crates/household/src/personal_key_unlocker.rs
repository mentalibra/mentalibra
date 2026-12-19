//! Opens the personal key with the app PIN, for unlocking the app and for
//! opening the private area again.

use mentalibra_store::{
    key_wrapper::{KeyWrapper, WrongPin},
    keyring_store::KeyringStore,
    keys::{AreaKey, Keyring, PinAttemptRecord},
    pin_key_deriver::PinKeyDeriver,
    save_error::SaveError,
};

use crate::{
    clock_provider::ClockProvider,
    pin_attempts::{PinAttempts, WaitSeconds},
    session::Session,
};

/// What came of an app PIN.
#[derive(Debug)]
pub enum PinCheck {
    Unlocked(AreaKey),
    WrongPin,
    /// Too many failed attempts: try again in this many seconds.
    Wait(u32),
}

/// Checks the app PIN against the keyring in the session.
#[derive(Debug, Clone)]
pub struct PersonalKeyUnlocker {
    keyrings: KeyringStore,
    session: Session,
}

impl PersonalKeyUnlocker {
    pub const fn new(keyrings: KeyringStore, session: Session) -> Self {
        Self { keyrings, session }
    }

    /// Slow on purpose, like every use of the PIN. Saves the keyring after
    /// each attempt, so that a restart does not end a wait.
    ///
    /// # Panics
    /// If no keyring was loaded yet.
    pub fn unlock_personal_key(&self, pin: &str) -> Result<PinCheck, SaveError> {
        let keyring = self.session.read_locked_keyring();
        let now = ClockProvider::read_clock();
        if let Err(WaitSeconds(seconds)) = PinAttempts::check_attempts(&keyring.pin_attempts, now) {
            return Ok(PinCheck::Wait(seconds));
        }
        let pin_key = PinKeyDeriver::derive_pin_key(pin, &keyring.pin_parameters);
        match KeyWrapper::unlock_personal_key(&keyring, &pin_key) {
            Ok(key) => {
                self.remember_attempts(keyring, PinAttempts::forget_attempts())?;
                Ok(PinCheck::Unlocked(key))
            }
            Err(WrongPin) => {
                let record = PinAttempts::note_failed_attempt(keyring.pin_attempts, now);
                self.remember_attempts(keyring, record)?;
                Ok(PinCheck::WrongPin)
            }
        }
    }

    fn remember_attempts(
        &self,
        mut keyring: Keyring,
        record: PinAttemptRecord,
    ) -> Result<(), SaveError> {
        keyring.pin_attempts = record;
        self.keyrings.rewrite_keyring(&keyring)?;
        self.session.replace_keyring(keyring);
        Ok(())
    }
}
