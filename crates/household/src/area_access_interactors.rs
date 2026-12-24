//! Locks the private area and vault independently of other interactions.

use crate::session::Session;

/// The area access interactions that must reach the session directly.
#[derive(Debug)]
pub struct AreaAccessInteractors {
    session: Session,
}

impl AreaAccessInteractors {
    pub const fn new(session: Session) -> Self {
        Self { session }
    }

    /// Captures the generation before a vault request waits for its turn.
    pub fn lock_generation(&self) -> u64 {
        self.session.lock_generation()
    }

    pub fn lock_vault(&self) {
        self.session.forget_vault();
    }

    pub fn lock_private_area(&self) {
        self.session.forget_private_area();
    }

    /// Closes a private area that an earlier request reopened while we waited.
    /// The caller has waited for that request to finish.
    pub fn finish_private_area_lock(&self) {
        if self.session.is_private_area_open() {
            self.lock_private_area();
        }
    }
}
