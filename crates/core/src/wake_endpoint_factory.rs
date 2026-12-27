//! Creates what a phone says about its address.

use crate::{device_log::EntryId, household::Timestamp, wake_endpoint::WakeEndpoint};

/// Creates wake endpoints.
#[derive(Debug)]
pub struct WakeEndpointFactory;

impl WakeEndpointFactory {
    /// The number is higher than every one before. It follows the clock, so
    /// that this also holds after the phone has lost its notes.
    pub fn create(
        household_anchor: EntryId,
        author: [u8; 32],
        url: Option<String>,
        last_number: u64,
        now: Timestamp,
    ) -> WakeEndpoint {
        let clock = u64::try_from(now.unix_millis).unwrap_or(0);
        WakeEndpoint {
            household_anchor,
            author,
            url,
            number: last_number.saturating_add(1).max(clock),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_number_always_grows() {
        let number = |last, unix_millis| {
            let now = Timestamp { unix_millis };
            WakeEndpointFactory::create(EntryId([0; 32]), [0; 32], None, last, now).number
        };
        assert_eq!(number(0, 1_000), 1_000);
        assert_eq!(number(1_000, 1_000), 1_001);
        assert_eq!(number(5_000, 1_000), 5_001, "the clock was set back");
        assert_eq!(number(0, -5), 1);
    }
}
