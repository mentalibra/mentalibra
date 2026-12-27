//! What the hardware says about this device.

use std::fmt;

/// Reads the state of the device from the system.
pub trait DeviceProvider: fmt::Debug + Send + Sync {
    /// Whether it runs without using up a battery. If the system does not
    /// say, it does not.
    fn has_mains_power(&self) -> bool;
}
