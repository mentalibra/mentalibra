//! The bytes a recovering device signs.

use crate::household::RecoveryRequest;

/// Keeps these bytes apart from anything else the same key signs.
const CONTEXT: &[u8] = b"mentalibra recovery request 1";

/// Turns a recovery request into the bytes its signature covers.
#[derive(Debug)]
pub struct RecoveryRequestCodec;

impl RecoveryRequestCodec {
    /// Every field but the signature, the device that called and the sheet
    /// whose address it called. A signature for one caller or one household
    /// is worthless for another.
    pub fn encode_signed_part(
        request: &RecoveryRequest,
        caller_endpoint: &[u8; 32],
        proof_public_key: &[u8; 32],
    ) -> Vec<u8> {
        let mut bytes = Vec::new();
        put_field(&mut bytes, CONTEXT);
        put_field(&mut bytes, caller_endpoint);
        put_field(&mut bytes, proof_public_key);
        put_field(&mut bytes, &request.public_keys.endpoint);
        put_field(&mut bytes, &request.public_keys.sealing);
        put_field(&mut bytes, &request.requested_at.unix_millis.to_be_bytes());
        put_field(&mut bytes, request.person_name.as_bytes());
        put_field(&mut bytes, request.device_name.as_bytes());
        bytes
    }
}

/// With its length in front, so that no two requests give the same bytes.
fn put_field(bytes: &mut Vec<u8>, field: &[u8]) {
    let length = u64::try_from(field.len()).expect("a field fits in memory");
    bytes.extend_from_slice(&length.to_be_bytes());
    bytes.extend_from_slice(field);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::household::{DevicePublicKeys, Timestamp};

    fn request() -> RecoveryRequest {
        RecoveryRequest {
            person_name: "Alex".into(),
            device_name: "Phone".into(),
            public_keys: DevicePublicKeys {
                endpoint: [1; 32],
                sealing: [2; 32],
            },
            requested_at: Timestamp { unix_millis: 3 },
            consent: [0; 64],
            signature: [0; 64],
        }
    }

    fn encode(request: &RecoveryRequest) -> Vec<u8> {
        RecoveryRequestCodec::encode_signed_part(request, &[4; 32], &[5; 32])
    }

    #[test]
    fn every_field_but_the_signature_changes_the_bytes() {
        let original = encode(&request());
        let mut changed = vec![
            RecoveryRequestCodec::encode_signed_part(&request(), &[6; 32], &[5; 32]),
            RecoveryRequestCodec::encode_signed_part(&request(), &[4; 32], &[6; 32]),
        ];
        let variants: [fn(&mut RecoveryRequest); 6] = [
            |r| r.person_name.push('x'),
            |r| r.device_name.push('x'),
            |r| r.public_keys.endpoint[0] = 9,
            |r| r.public_keys.sealing[0] = 9,
            |r| r.requested_at.unix_millis = 4,
            // Moving a letter from one name to the other.
            |r| {
                r.person_name = "Alexp".into();
                r.device_name = "hone".into();
            },
        ];
        for change in variants {
            let mut request = request();
            change(&mut request);
            changed.push(encode(&request));
        }
        for bytes in changed {
            assert_ne!(bytes, original);
        }
        let mut signed = request();
        signed.signature = [7; 64];
        assert_eq!(encode(&signed), original);
    }

    #[test]
    fn bytes_start_with_the_context() {
        let bytes = encode(&request());
        assert_eq!(&bytes[..8], &(CONTEXT.len() as u64).to_be_bytes());
        assert_eq!(&bytes[8..8 + CONTEXT.len()], CONTEXT);
    }
}
