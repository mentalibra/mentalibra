//! Turns a change of the family key into bytes and back.

use sha2::{Digest, Sha256};

use crate::household::FamilyKeyUpdate;

/// Encodes key updates. Bytes that do not follow the format exactly are
/// refused.
#[derive(Debug)]
pub struct FamilyKeyUpdateCodec;

impl FamilyKeyUpdateCodec {
    /// The bytes to sign.
    pub fn encode(update: &FamilyKeyUpdate) -> Vec<u8> {
        postcard::to_stdvec(update).expect("plain data can always be written")
    }

    pub fn decode(bytes: &[u8]) -> Option<FamilyKeyUpdate> {
        let update = postcard::from_bytes(bytes).ok()?;
        // One content has one form, and nothing follows it.
        (Self::encode(&update) == bytes).then_some(update)
    }

    /// The hash that tells one update from another.
    pub fn identify(bytes: &[u8]) -> [u8; 32] {
        Sha256::digest(bytes).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        device_log::EntryId,
        household::{AreaId, DeviceId, SheetId, WrappedKey},
    };

    #[test]
    fn only_the_exact_bytes_are_read_back() {
        let wrapped = WrappedKey {
            area_id: AreaId::from_bytes([1; 16]),
            version: 3,
            ephemeral_public: [2; 32],
            nonce: [3; 24],
            ciphertext: vec![4; 48],
        };
        let update = FamilyKeyUpdate {
            household_anchor: EntryId([5; 32]),
            author: [6; 32],
            parents: vec![EntryId([7; 32])],
            version: 3,
            devices: vec![(DeviceId::from_bytes([8; 16]), wrapped.clone())],
            recovery: Some((SheetId::from_bytes([9; 16]), wrapped)),
        };
        let mut bytes = FamilyKeyUpdateCodec::encode(&update);
        assert_eq!(FamilyKeyUpdateCodec::decode(&bytes), Some(update));
        let id = FamilyKeyUpdateCodec::identify(&bytes);
        bytes.push(0);
        assert_eq!(FamilyKeyUpdateCodec::decode(&bytes), None);
        assert_ne!(FamilyKeyUpdateCodec::identify(&bytes), id);
        assert_eq!(FamilyKeyUpdateCodec::decode(&[]), None);
    }
}
