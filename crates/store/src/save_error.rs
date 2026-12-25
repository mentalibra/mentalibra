//! Why something could not be saved.

use std::io;

/// The device could not save. Nothing that was saved before is lost.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error("this device already belongs to a household")]
    HouseholdExists,
    #[error("the system's key store refused: {0}")]
    Keystore(#[from] keyring_core::Error),
    #[error("what is saved cannot be read right now")]
    Unreadable,
    #[error("could not write to the device: {0}")]
    File(#[from] io::Error),
}
