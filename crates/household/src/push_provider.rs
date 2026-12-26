//! The push service of this device, which other devices wake it through.

use std::fmt;

/// An app that receives signals for others, for example ntfy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Distributor {
    pub distributor_id: String,
    pub name: String,
}

/// What this device has registered with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PushState {
    /// Kept even if somebody has removed that app.
    pub chosen_distributor_id: Option<String>,
    pub distributors: Vec<Distributor>,
}

/// Registers this device with a push service. The address comes later and
/// goes to `WakeInteractors::update_wake_endpoint`.
pub trait PushProvider: fmt::Debug + Send + Sync {
    /// `None` on a device that nobody has to wake.
    fn read_state(&self) -> Option<PushState>;
    /// In place of an earlier registration.
    fn register(&self, distributor_id: &str);
    fn unregister(&self);
}
