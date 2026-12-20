//! The personal key, opened with the app PIN, for unlocking the app and for
//! opening the private area again.

use mentalibra_store::{
    key_wrapper::{KeyWrapper, WrongPin},
    keyring_store::KeyringStore,
    keys::{AreaKey, PinAttemptRecord},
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
pub struct PersonalKey {
    keyrings: KeyringStore,
    session: Session,
}

impl PersonalKey {
    pub const fn new(keyrings: KeyringStore, session: Session) -> Self {
        Self { keyrings, session }
    }

    /// Slow on purpose, like every use of the PIN. Saves the keyring after
    /// each attempt, so that a restart does not end a wait.
    ///
    /// # Panics
    /// If no keyring was loaded yet.
    pub fn unlock(&self, pin: &str) -> Result<PinCheck, SaveError> {
        let _saving = self.session.wait_for_saving();
        let keyring = self.session.read_locked_keyring();
        let now = ClockProvider::read_clock();
        if let Err(WaitSeconds(seconds)) = PinAttempts::check_attempts(&keyring.pin_attempts, now) {
            return Ok(PinCheck::Wait(seconds));
        }
        let pin_key = PinKeyDeriver::derive(pin, &keyring.pin_parameters);
        match KeyWrapper::unlock_personal_key(&keyring, &pin_key) {
            Ok(key) => {
                self.remember_attempts(PinAttempts::forget_attempts())?;
                Ok(PinCheck::Unlocked(key))
            }
            Err(WrongPin) => {
                let record = PinAttempts::note_failed_attempt(keyring.pin_attempts, now);
                self.remember_attempts(record)?;
                Ok(PinCheck::WrongPin)
            }
        }
    }

    fn remember_attempts(&self, record: PinAttemptRecord) -> Result<(), SaveError> {
        let mut keyring = self.session.read_locked_keyring();
        keyring.pin_attempts = record;
        self.keyrings.rewrite_keyring(&keyring)?;
        self.session.replace_keyring(keyring);
        Ok(())
    }
}
