//! Identifiers that follow from a key or an entry. Nobody can claim another
//! one.

use hkdf::Hkdf;
use sha2::Sha256;

use crate::{
    device_log::EntryId,
    household::{DeviceId, HouseholdId, MemberId},
};

const DEVICE_CONTEXT: &[u8] = b"mentalibra/device-id/1";
const MEMBER_CONTEXT: &[u8] = b"mentalibra/member-id/1";

#[derive(Debug)]
pub struct LogIdentifiers;

impl LogIdentifiers {
    pub fn device_id(endpoint_key: &[u8; 32]) -> DeviceId {
        DeviceId::from_bytes(derive(endpoint_key, DEVICE_CONTEXT))
    }

    /// A person is named after their first device.
    pub fn member_id(first_endpoint_key: &[u8; 32]) -> MemberId {
        MemberId::from_bytes(derive(first_endpoint_key, MEMBER_CONTEXT))
    }

    pub fn household_id(anchor: EntryId) -> HouseholdId {
        let (start, _) = anchor.0.split_first_chunk().expect("32 bytes hold 16");
        HouseholdId::from_bytes(*start)
    }
}

fn derive(key: &[u8; 32], context: &[u8]) -> [u8; 16] {
    let mut id = [0; 16];
    Hkdf::<Sha256>::new(None, key)
        .expand(context, &mut id)
        .expect("16 bytes are within HKDF's limit");
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_never_change() {
        // Stored logs depend on these values.
        let key = [7; 32];
        assert_eq!(
            LogIdentifiers::device_id(&key).to_string(),
            "4fde4d4ca33b83c5752f8bd488208b91"
        );
        assert_eq!(
            LogIdentifiers::member_id(&key).to_string(),
            "b0ddc8de0741bde0077b9e2f321b4f65"
        );
        let mut anchor = [9; 32];
        anchor[..16].fill(1);
        assert_eq!(
            LogIdentifiers::household_id(EntryId(anchor)),
            HouseholdId::from_bytes([1; 16])
        );
    }
}
