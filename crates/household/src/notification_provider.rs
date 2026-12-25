//! Shows notifications of the system.

use std::fmt;

use mentalibra_core::reminder::{NotificationAccess, NotificationContent};

/// The notifications of the system, also while no page is open.
pub trait NotificationProvider: fmt::Debug + Send + Sync {
    fn read_access(&self) -> NotificationAccess;
    /// Asks whoever uses the device and waits for the answer.
    fn request_access(&self) -> NotificationAccess;
    /// Returns whether the system takes it. Somebody may have forbidden it.
    fn show(&self, content: &NotificationContent) -> bool;
    /// Takes back whatever is still to be seen.
    fn hide_all(&self);
    /// The language of the system, for example `de-DE`.
    fn read_language(&self) -> String;
}
