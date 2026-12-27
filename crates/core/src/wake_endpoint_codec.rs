//! Turns the address of a phone into bytes and back.

use crate::wake_endpoint::WakeEndpoint;

/// Encodes wake endpoints. Bytes that do not follow the format exactly are
/// refused.
#[derive(Debug)]
pub struct WakeEndpointCodec;

impl WakeEndpointCodec {
    /// The bytes to sign.
    pub fn encode(endpoint: &WakeEndpoint) -> Vec<u8> {
        postcard::to_stdvec(endpoint).expect("plain data can always be written")
    }

    pub fn decode(bytes: &[u8]) -> Option<WakeEndpoint> {
        let endpoint = postcard::from_bytes(bytes).ok()?;
        // One content has one form, and nothing follows it.
        (Self::encode(&endpoint) == bytes).then_some(endpoint)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_log::EntryId;

    #[test]
    fn only_the_exact_bytes_are_read() {
        let endpoint = WakeEndpoint {
            household_anchor: EntryId([1; 32]),
            author: [2; 32],
            url: Some("https://push.example/topic".into()),
            number: 300,
        };
        let mut bytes = WakeEndpointCodec::encode(&endpoint);
        assert_eq!(WakeEndpointCodec::decode(&bytes), Some(endpoint));
        for length in 0..bytes.len() {
            assert_eq!(WakeEndpointCodec::decode(&bytes[..length]), None);
        }
        bytes.push(0);
        assert_eq!(WakeEndpointCodec::decode(&bytes), None);
    }
}
