//! What the clock of a device shows: plain data without behaviour.

use jiff::civil::Date;

use crate::household::Timestamp;

/// "Now" and "today" on this device. Read once for each interaction and handed
/// on, so that midnight never passes in the middle of a calculation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalTime {
    pub now: Timestamp,
    pub today: Date,
    /// IANA name, for example `Europe/Berlin`.
    pub time_zone: String,
}
