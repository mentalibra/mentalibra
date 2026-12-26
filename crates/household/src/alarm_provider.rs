//! Wakes the app at a certain time.

use std::fmt;

use mentalibra_core::household::Timestamp;

/// The alarms of the system. There are only two, and neither knows what it
/// is for. One set again replaces the earlier one; one set to a time that is
/// over rings at once.
pub trait AlarmProvider: fmt::Debug + Send + Sync {
    fn set(&self, at: Timestamp);
    fn cancel(&self);
    /// Leaves the other alarm alone.
    fn set_test_alarm(&self, at: Timestamp);
}
