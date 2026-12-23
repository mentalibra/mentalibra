//! Identifiers that follow from the key of a joining device.

use hkdf::Hkdf;
use mentalibra_core::household::{DeviceId, JoiningIds, MemberId};
use sha2::Sha256;

/// Names nothing but the identifiers, so that any way of joining may use it.
const CONTEXT: &[u8] = b"mentalibra joining ids 1";

/// The same identifiers for the same endpoint key, on every device. Two
/// devices that let in the same device thus write the same entry.
pub fn derive_joining_ids(endpoint_key: &[u8; 32]) -> JoiningIds {
    let mut bytes = [0; 32];
    Hkdf::<Sha256>::new(None, endpoint_key)
        .expand(CONTEXT, &mut bytes)
        .expect("32 bytes are within HKDF's limit");
    let (member, device) = bytes.split_at(16);
    JoiningIds {
        member_id: MemberId::from_bytes(member.try_into().expect("16 bytes")),
        device_id: DeviceId::from_bytes(device.try_into().expect("16 bytes")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_key_gives_same_ids_and_another_key_others() {
        let one = derive_joining_ids(&[1; 32]);
        assert_eq!(derive_joining_ids(&[1; 32]), one);
        let other = derive_joining_ids(&[2; 32]);
        assert_ne!(other.member_id, one.member_id);
        assert_ne!(other.device_id, one.device_id);
        assert_ne!(one.member_id.to_string(), one.device_id.to_string());
    }
}
