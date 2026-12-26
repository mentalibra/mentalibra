//! Where a phone can be woken through its push service (ADR 0012).

use serde::{Deserialize, Serialize};

use crate::{
    device_log::{EntryId, Signature},
    household::DeviceId,
};

/// What a phone says about its address.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WakeEndpoint {
    pub household_anchor: EntryId,
    /// The endpoint key of the phone.
    pub author: [u8; 32],
    /// Whoever knows it can wake the phone. `None` if it does not want that
    /// any more.
    pub url: Option<String>,
    /// Counts up. An earlier address must not come back.
    pub number: u64,
}

impl std::fmt::Debug for WakeEndpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "WakeEndpoint(number {}, hidden)", self.number)
    }
}

/// An endpoint as the phone signed it, byte for byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedWakeEndpoint {
    pub bytes: Vec<u8>,
    pub signature: Signature,
}

/// The endpoint of an active device that counts right now.
#[derive(Clone, PartialEq, Eq)]
pub struct CurrentWakeEndpoint {
    pub device_id: DeviceId,
    pub url: Option<String>,
    pub number: u64,
}

impl std::fmt::Debug for CurrentWakeEndpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CurrentWakeEndpoint({}, hidden)", self.device_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_hides_the_address() {
        let url = Some("https://push.example/secret".to_owned());
        let endpoint = WakeEndpoint {
            household_anchor: EntryId([1; 32]),
            author: [2; 32],
            url: url.clone(),
            number: 3,
        };
        assert_eq!(format!("{endpoint:?}"), "WakeEndpoint(number 3, hidden)");
        let current = CurrentWakeEndpoint {
            device_id: DeviceId::from_bytes([4; 16]),
            url,
            number: 3,
        };
        let expected = format!("CurrentWakeEndpoint({}, hidden)", "04".repeat(16));
        assert_eq!(format!("{current:?}"), expected);
    }
}
