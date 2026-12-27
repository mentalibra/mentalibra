//! Signs what other devices must be able to check, and checks it.

use std::collections::BTreeMap;

use ed25519_dalek::{Signer, SigningKey, VerifyingKey};
use mentalibra_core::{
    device_log::{
        DeviceLog, EntryId, JoinConsent, JoinOffer, LogChange, LogEntry, Signature, SignedEntry,
        SignedSeal, VerifiedEntry,
    },
    device_log_codec::DeviceLogCodec,
    device_log_merge::DeviceLogMerge,
    family_key_update_codec::FamilyKeyUpdateCodec,
    household::{DevicePublicKeys, FamilyKeyUpdate, SheetId, SignedKeyUpdate, VerifiedKeyUpdate},
    wake_endpoint::{SignedWakeEndpoint, WakeEndpoint},
    wake_endpoint_codec::WakeEndpointCodec,
};

use crate::{
    backup::{BackupPartKind, SignedPart},
    keys::{DeviceSecrets, Secret},
};

/// Each kind of message starts differently, so that a signature is worth
/// nothing anywhere else.
const ENTRY_CONTEXT: &[u8] = b"mentalibra/device-log/1";
const CONSENT_CONTEXT: &[u8] = b"mentalibra/join-consent/1";

const KEY_UPDATE_CONTEXT: &[u8] = b"mentalibra/family-key/1";
const WAKE_ENDPOINT_CONTEXT: &[u8] = b"mentalibra/wake-endpoint/1";
const SHEET_SEAL_CONTEXT: &[u8] = b"mentalibra/sheet-seal/1";
const FAMILY_BACKUP_CONTEXT: &[u8] = b"mentalibra/family-backup/1";
const PRIVATE_BACKUP_CONTEXT: &[u8] = b"mentalibra/private-backup/1";

/// The entry is malformed, or a signature in it does not fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidEntry;

/// The key update is malformed, or somebody else signed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidKeyUpdate;

/// The wake endpoint is malformed, or somebody else signed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidWakeEndpoint;

/// Signs with the key that also proves the device's identity when it connects.
#[derive(Debug)]
pub struct MessageSigner;

impl MessageSigner {
    /// Signs an entry of this device. The result is checked like one from
    /// another device, so that nothing is written that the others refuse.
    pub fn sign_entry(
        entry: &LogEntry,
        endpoint_secret: &Secret,
    ) -> Result<VerifiedEntry, InvalidEntry> {
        let bytes = DeviceLogCodec::encode_entry(entry).ok_or(InvalidEntry)?;
        let signature = sign(ENTRY_CONTEXT, &bytes, endpoint_secret);
        Self::verify_entry(SignedEntry { bytes, signature })
    }

    /// Checks the form first, then the signature of the author and, for a new
    /// device, its consent. Whether the entry counts is not decided here.
    pub fn verify_entry(signed: SignedEntry) -> Result<VerifiedEntry, InvalidEntry> {
        let entry = DeviceLogCodec::decode_entry(&signed.bytes).ok_or(InvalidEntry)?;
        let is_signed = is_signed_by(
            &entry.author,
            ENTRY_CONTEXT,
            &signed.bytes,
            &signed.signature,
        );
        if !is_signed || !has_consent(&entry) {
            return Err(InvalidEntry);
        }
        Ok(VerifiedEntry {
            entry_id: DeviceLogCodec::identify(&signed.bytes),
            entry,
            signed,
        })
    }

    /// Signs a change of the family key by this device.
    pub fn sign_key_update(update: &FamilyKeyUpdate, endpoint_secret: &Secret) -> SignedKeyUpdate {
        let bytes = FamilyKeyUpdateCodec::encode(update);
        let signature = sign(KEY_UPDATE_CONTEXT, &bytes, endpoint_secret);
        SignedKeyUpdate { bytes, signature }
    }

    /// Checks the form and the signature of the author. Whether the update
    /// counts is not decided here.
    pub fn verify_key_update(
        signed: &SignedKeyUpdate,
    ) -> Result<VerifiedKeyUpdate, InvalidKeyUpdate> {
        let update = FamilyKeyUpdateCodec::decode(&signed.bytes).ok_or(InvalidKeyUpdate)?;
        let is_signed = is_signed_by(
            &update.author,
            KEY_UPDATE_CONTEXT,
            &signed.bytes,
            &signed.signature,
        );
        if !is_signed {
            return Err(InvalidKeyUpdate);
        }
        Ok(VerifiedKeyUpdate {
            update_id: FamilyKeyUpdateCodec::identify(&signed.bytes),
            update,
        })
    }

    /// Signs where this phone can be woken.
    pub fn sign_wake_endpoint(
        endpoint: &WakeEndpoint,
        endpoint_secret: &Secret,
    ) -> SignedWakeEndpoint {
        let bytes = WakeEndpointCodec::encode(endpoint);
        let signature = sign(WAKE_ENDPOINT_CONTEXT, &bytes, endpoint_secret);
        SignedWakeEndpoint { bytes, signature }
    }

    /// Checks the form and the signature of the phone. Whether the endpoint
    /// counts is not decided here.
    pub fn verify_wake_endpoint(
        signed: &SignedWakeEndpoint,
    ) -> Result<WakeEndpoint, InvalidWakeEndpoint> {
        let endpoint = WakeEndpointCodec::decode(&signed.bytes).ok_or(InvalidWakeEndpoint)?;
        let is_signed = is_signed_by(
            &endpoint.author,
            WAKE_ENDPOINT_CONTEXT,
            &signed.bytes,
            &signed.signature,
        );
        is_signed.then_some(endpoint).ok_or(InvalidWakeEndpoint)
    }

    /// The new device agrees to be added in exactly this way.
    pub fn sign_consent(offer: &JoinOffer, new_device: &DeviceSecrets) -> Signature {
        let bytes = encode_consent(offer, &new_device.public_keys());
        sign(CONSENT_CONTEXT, &bytes, &new_device.endpoint)
    }

    /// Whether the device with these keys agreed to the offer.
    pub fn verify_consent(
        offer: &JoinOffer,
        public_keys: &DevicePublicKeys,
        consent: &Signature,
    ) -> bool {
        let bytes = encode_consent(offer, public_keys);
        is_signed_by(&public_keys.endpoint, CONSENT_CONTEXT, &bytes, consent)
    }

    /// Signs a part of a backup that this device makes.
    pub fn sign_part(kind: BackupPartKind, bytes: Vec<u8>, endpoint_secret: &Secret) -> SignedPart {
        let signature = sign(part_context(kind), &bytes, endpoint_secret);
        SignedPart { bytes, signature }
    }

    pub fn sign_seal(
        seal: [u8; 32],
        household_anchor: EntryId,
        sheet_id: SheetId,
        endpoint_secret: &Secret,
    ) -> SignedSeal {
        let bytes = encode_seal(&seal, household_anchor, sheet_id);
        SignedSeal {
            seal,
            signature: sign(SHEET_SEAL_CONTEXT, &bytes, endpoint_secret),
        }
    }

    /// Whether the device with this endpoint key sealed that sheet for that
    /// household.
    pub fn verify_seal(
        signed: &SignedSeal,
        household_anchor: EntryId,
        sheet_id: SheetId,
        endpoint: &[u8; 32],
    ) -> bool {
        let bytes = encode_seal(&signed.seal, household_anchor, sheet_id);
        is_signed_by(endpoint, SHEET_SEAL_CONTEXT, &bytes, &signed.signature)
    }

    /// Whether the device with this endpoint key made the part.
    pub fn verify_part(kind: BackupPartKind, part: &SignedPart, endpoint: &[u8; 32]) -> bool {
        is_signed_by(endpoint, part_context(kind), &part.bytes, &part.signature)
    }

    /// Checks every entry of a whole log. One that lacks an entry is refused:
    /// it could be the one that removed a device.
    pub fn verify_log(
        household_anchor: EntryId,
        entries: Vec<SignedEntry>,
    ) -> Result<DeviceLog, InvalidEntry> {
        let count = entries.len();
        let verified = entries
            .into_iter()
            .map(Self::verify_entry)
            .collect::<Result<Vec<_>, _>>()?;
        let empty = DeviceLog {
            household_anchor,
            entries: BTreeMap::new(),
        };
        let log = DeviceLogMerge::add(empty, verified);
        if count > 0 && log.entries.len() == count {
            Ok(log)
        } else {
            Err(InvalidEntry)
        }
    }
}

const fn part_context(kind: BackupPartKind) -> &'static [u8] {
    match kind {
        BackupPartKind::Family => FAMILY_BACKUP_CONTEXT,
        BackupPartKind::Private => PRIVATE_BACKUP_CONTEXT,
    }
}

fn encode_seal(seal: &[u8; 32], household_anchor: EntryId, sheet_id: SheetId) -> Vec<u8> {
    [&seal[..], &household_anchor.0, &sheet_id.to_bytes()].concat()
}

fn encode_consent(offer: &JoinOffer, public_keys: &DevicePublicKeys) -> Vec<u8> {
    DeviceLogCodec::encode_consent(&JoinConsent {
        household_anchor: offer.household_anchor,
        added_by: offer.added_by,
        sealing_public_key: public_keys.sealing,
        ownership: offer.ownership,
    })
}

/// Only the addition of a device needs one.
fn has_consent(entry: &LogEntry) -> bool {
    let LogChange::DeviceAdded {
        public_keys,
        ownership,
        consent,
        ..
    } = &entry.change
    else {
        return true;
    };
    let Some(household_anchor) = entry.household_anchor else {
        return false;
    };
    let offer = JoinOffer {
        household_anchor,
        added_by: entry.author,
        ownership: *ownership,
    };
    MessageSigner::verify_consent(&offer, public_keys, consent)
}

fn sign(context: &[u8], bytes: &[u8], secret: &Secret) -> Signature {
    SigningKey::from_bytes(secret.expose())
        .sign(&[context, bytes].concat())
        .to_bytes()
}

fn is_signed_by(key: &[u8; 32], context: &[u8], bytes: &[u8], signature: &Signature) -> bool {
    let Ok(key) = VerifyingKey::from_bytes(key) else {
        return false;
    };
    let signature = ed25519_dalek::Signature::from_bytes(signature);
    // The strict check refuses weak keys, for which a signature fits anything.
    key.verify_strict(&[context, bytes].concat(), &signature)
        .is_ok()
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        device_log::{EntryId, Ownership},
        household::{DeviceId, DevicePublicKeys, Timestamp},
    };

    use super::*;
    use crate::keys::DeviceSecrets;

    const HOUSEHOLD: EntryId = EntryId([1; 32]);

    fn secrets(number: u8) -> DeviceSecrets {
        DeviceSecrets {
            endpoint: Secret::new([number; 32]),
            sealing: Secret::new([number + 100; 32]),
        }
    }

    fn public_keys(number: u8) -> DevicePublicKeys {
        secrets(number).public_keys()
    }

    /// Device 1 writes it.
    fn entry(change: LogChange) -> LogEntry {
        LogEntry {
            household_anchor: Some(HOUSEHOLD),
            author: public_keys(1).endpoint,
            parents: vec![HOUSEHOLD],
            affects_access: true,
            change,
            written_at: Timestamp { unix_millis: 7 },
        }
    }

    #[test]
    fn a_seal_counts_only_for_its_sheet_and_household() {
        let sheet_id = SheetId::from_bytes([3; 16]);
        let key = public_keys(1).endpoint;
        let signed = MessageSigner::sign_seal([7; 32], HOUSEHOLD, sheet_id, &secrets(1).endpoint);
        assert_eq!(signed.seal, [7; 32]);
        let verify = MessageSigner::verify_seal;
        assert!(verify(&signed, HOUSEHOLD, sheet_id, &key));
        let other_seal = SignedSeal {
            seal: [8; 32],
            ..signed
        };
        assert!(!verify(&other_seal, HOUSEHOLD, sheet_id, &key));
        assert!(!verify(&signed, EntryId([2; 32]), sheet_id, &key));
        let other_sheet = SheetId::from_bytes([4; 16]);
        assert!(!verify(&signed, HOUSEHOLD, other_sheet, &key));
        let other_device = public_keys(2).endpoint;
        assert!(!verify(&signed, HOUSEHOLD, sheet_id, &other_device));
    }

    fn removal() -> LogEntry {
        entry(LogChange::DevicesRemoved {
            device_ids: vec![DeviceId::from_bytes([5; 16])],
        })
    }

    fn offer() -> JoinOffer {
        JoinOffer {
            household_anchor: HOUSEHOLD,
            added_by: public_keys(1).endpoint,
            ownership: Ownership::OwnDevice,
        }
    }

    /// Device 1 adds device 2, which agreed to `consent`.
    fn addition(consent: Signature) -> LogEntry {
        entry(LogChange::DeviceAdded {
            device_name: "Tablet".into(),
            public_keys: public_keys(2),
            ownership: Ownership::OwnDevice,
            consent,
        })
    }

    fn sign_entry(entry: &LogEntry) -> Result<VerifiedEntry, InvalidEntry> {
        MessageSigner::sign_entry(entry, &secrets(1).endpoint)
    }

    #[test]
    fn signed_entry_is_accepted_and_keeps_its_bytes() {
        let verified = sign_entry(&removal()).expect("it is valid");
        assert_eq!(verified.entry, removal());
        let again = MessageSigner::verify_entry(verified.signed.clone());
        assert_eq!(again, Ok(verified.clone()));
        let name = DeviceLogCodec::identify(&verified.signed.bytes);
        assert_eq!(verified.entry_id, name);
    }

    #[test]
    fn every_changed_byte_is_noticed() {
        let consent = MessageSigner::sign_consent(&offer(), &secrets(2));
        for entry in [removal(), addition(consent)] {
            let signed = sign_entry(&entry).expect("it is valid").signed;
            for at in 0..signed.bytes.len() {
                let mut changed = signed.clone();
                changed.bytes[at] ^= 1;
                assert_eq!(MessageSigner::verify_entry(changed), Err(InvalidEntry));
            }
            for at in 0..signed.signature.len() {
                let mut changed = signed.clone();
                changed.signature[at] ^= 1;
                assert_eq!(MessageSigner::verify_entry(changed), Err(InvalidEntry));
            }
        }
    }

    #[test]
    fn a_key_update_counts_only_as_its_author_signed_it() {
        let update = FamilyKeyUpdate {
            household_anchor: HOUSEHOLD,
            author: public_keys(1).endpoint,
            parents: vec![HOUSEHOLD],
            version: 1,
            devices: Vec::new(),
            recovery: None,
        };
        let signed = MessageSigner::sign_key_update(&update, &secrets(1).endpoint);
        let verified = MessageSigner::verify_key_update(&signed).expect("it is valid");
        assert_eq!(verified.update, update);
        let by_another = MessageSigner::sign_key_update(&update, &secrets(2).endpoint);
        let mut changed = signed.clone();
        *changed.bytes.last_mut().expect("it has bytes") ^= 1;
        let mut as_entry = signed;
        as_entry.signature = sign(ENTRY_CONTEXT, &as_entry.bytes, &secrets(1).endpoint);
        for wrong in [by_another, changed, as_entry] {
            assert_eq!(
                MessageSigner::verify_key_update(&wrong),
                Err(InvalidKeyUpdate)
            );
        }
    }

    #[test]
    fn nobody_signs_for_another_device() {
        let signed = MessageSigner::sign_entry(&removal(), &secrets(2).endpoint);
        assert_eq!(signed, Err(InvalidEntry));
    }

    #[test]
    fn weak_key_signs_nothing() {
        // For this key, a signature of zeros would fit every message.
        let mut weak = [0; 32];
        weak[0] = 1;
        let mut signature = [0; 64];
        signature[0] = 1;
        let mut entry = removal();
        entry.author = weak;
        let bytes = DeviceLogCodec::encode_entry(&entry).expect("a known change");
        let signed = SignedEntry { bytes, signature };
        assert_eq!(MessageSigner::verify_entry(signed), Err(InvalidEntry));
    }

    #[test]
    fn signature_of_another_kind_of_message_is_refused() {
        let bytes = DeviceLogCodec::encode_entry(&removal()).expect("a known change");
        for context in [CONSENT_CONTEXT, KEY_UPDATE_CONTEXT, b""] {
            let signature = sign(context, &bytes, &secrets(1).endpoint);
            let signed = SignedEntry {
                bytes: bytes.clone(),
                signature,
            };
            assert_eq!(MessageSigner::verify_entry(signed), Err(InvalidEntry));
        }
        let bytes = DeviceLogCodec::encode_consent(&JoinConsent {
            household_anchor: HOUSEHOLD,
            added_by: public_keys(1).endpoint,
            sealing_public_key: public_keys(2).sealing,
            ownership: Ownership::OwnDevice,
        });
        let consent = sign(ENTRY_CONTEXT, &bytes, &secrets(2).endpoint);
        assert_eq!(sign_entry(&addition(consent)), Err(InvalidEntry));
    }

    #[test]
    fn new_device_must_agree_to_exactly_this() {
        let sign = |offer: &JoinOffer, new_device: &DeviceSecrets| {
            let consent = MessageSigner::sign_consent(offer, new_device);
            sign_entry(&addition(consent))
        };
        assert!(sign(&offer(), &secrets(2)).is_ok());
        // Somebody else agreed for it.
        assert_eq!(sign(&offer(), &secrets(1)), Err(InvalidEntry));
        let mut other_sealing_key = secrets(2);
        other_sealing_key.sealing = secrets(3).sealing;
        assert_eq!(sign(&offer(), &other_sealing_key), Err(InvalidEntry));
        let others = [
            JoinOffer {
                household_anchor: EntryId([9; 32]),
                ..offer()
            },
            JoinOffer {
                added_by: public_keys(3).endpoint,
                ..offer()
            },
            JoinOffer {
                ownership: Ownership::NewPerson,
                ..offer()
            },
        ];
        for other in others {
            assert_eq!(sign(&other, &secrets(2)), Err(InvalidEntry));
        }
    }

    #[test]
    fn unknown_change_is_checked_but_never_signed() {
        let unknown = entry(LogChange::Unknown { kind: 99 });
        assert_eq!(sign_entry(&unknown), Err(InvalidEntry));
    }

    #[test]
    fn signatures_never_change() {
        // Other apps must come to the same result.
        assert_eq!(ENTRY_CONTEXT, b"mentalibra/device-log/1");
        assert_eq!(CONSENT_CONTEXT, b"mentalibra/join-consent/1");
    }

    fn wake_endpoint() -> WakeEndpoint {
        WakeEndpoint {
            household_anchor: HOUSEHOLD,
            author: public_keys(1).endpoint,
            url: Some("https://push.example/topic".into()),
            number: 1,
        }
    }

    #[test]
    fn only_the_phone_itself_signs_its_wake_endpoint() {
        let endpoint = wake_endpoint();
        let signed = MessageSigner::sign_wake_endpoint(&endpoint, &secrets(1).endpoint);
        assert_eq!(
            MessageSigner::verify_wake_endpoint(&signed),
            Ok(endpoint.clone())
        );
        let invalid = Err(InvalidWakeEndpoint);
        let forged = MessageSigner::sign_wake_endpoint(&endpoint, &secrets(2).endpoint);
        assert_eq!(MessageSigner::verify_wake_endpoint(&forged), invalid);
        let mut altered = signed;
        altered.bytes = WakeEndpointCodec::encode(&WakeEndpoint {
            number: 2,
            ..endpoint
        });
        assert_eq!(MessageSigner::verify_wake_endpoint(&altered), invalid);
        altered.bytes.clear();
        assert_eq!(MessageSigner::verify_wake_endpoint(&altered), invalid);
    }

    #[test]
    fn a_signature_for_something_else_is_no_wake_endpoint() {
        let bytes = WakeEndpointCodec::encode(&wake_endpoint());
        for context in [ENTRY_CONTEXT, CONSENT_CONTEXT, KEY_UPDATE_CONTEXT] {
            let signature = sign(context, &bytes, &secrets(1).endpoint);
            let bytes = bytes.clone();
            let signed = SignedWakeEndpoint { bytes, signature };
            assert_eq!(
                MessageSigner::verify_wake_endpoint(&signed),
                Err(InvalidWakeEndpoint)
            );
        }
    }
}
