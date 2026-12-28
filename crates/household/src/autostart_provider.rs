//! Whether the system starts the app when somebody signs in.

use std::fmt;

use serde::Serialize;

/// What the system says about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum AutostartState {
    On,
    Off,
    /// This system starts what it needs on its own.
    NotAvailable,
}

/// The entry of this app in what the system starts.
pub trait AutostartProvider: fmt::Debug + Send + Sync {
    /// Somebody may have changed it outside of the app.
    fn read_state(&self) -> AutostartState;
    /// The system may refuse it, so read the state again.
    fn switch(&self, is_on: bool);
}
