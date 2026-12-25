//! Turns entries of the device log into bytes and back.

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};

use crate::{
    device_log::{
        DeviceLog, EntryId, JoinConsent, LogChange, LogEntry, LogSheet, Ownership,
        RemovalDecisions, Signature, SignedEntry,
    },
    household::{DeviceId, DevicePublicKeys, Timestamp},
};

/// The most bytes of an entry.
pub const MAX_ENTRY_BYTES: usize = 2048;
/// The most parents of an entry.
pub const MAX_PARENTS: usize = 16;
/// The most devices one entry removes.
pub const MAX_REMOVED_DEVICES: usize = 32;

/// The first byte of each file. They differ, so that one is never taken for
/// the other.
const LOG_FORMAT: u8 = 1;
const DECISIONS_FORMAT: u8 = 101;

const FOUNDED: u32 = 0;
const DEVICE_ADDED: u32 = 1;
const DEVICES_REMOVED: u32 = 2;
const SHEET_REPLACED: u32 = 3;
const ENTRIES_COMBINED: u32 = 4;

/// The part every version of the app can read, whatever the change is.
#[derive(Serialize, Deserialize)]
struct EntryEnvelope {
    household_anchor: Option<EntryId>,
    author: [u8; 32],
    parents: Vec<EntryId>,
    kind: u32,
    affects_access: bool,
    written_at: Timestamp,
    change: Vec<u8>,
}

/// Encodes entries. Bytes that do not follow the format exactly are refused.
#[derive(Debug)]
pub struct DeviceLogCodec;

impl DeviceLogCodec {
    /// The bytes to sign. `None` for a change of a newer app: only its author
    /// can write it.
    pub fn encode_entry(entry: &LogEntry) -> Option<Vec<u8>> {
        let (kind, change) = match &entry.change {
            LogChange::Founded {
                device_name,
                public_keys,
                nonce,
            } => (FOUNDED, to_bytes(&(device_name, public_keys, nonce))),
            LogChange::DeviceAdded {
                device_name,
                public_keys,
                ownership,
                consent,
            } => {
                let consent = consent.as_slice();
                let change = to_bytes(&(device_name, public_keys, ownership, consent));
                (DEVICE_ADDED, change)
            }
            LogChange::DevicesRemoved { device_ids } => (DEVICES_REMOVED, to_bytes(device_ids)),
            LogChange::SheetReplaced(sheet) => (SHEET_REPLACED, to_bytes(sheet)),
            LogChange::EntriesCombined => (ENTRIES_COMBINED, Vec::new()),
            LogChange::Unknown { .. } => return None,
        };
        Some(to_bytes(&EntryEnvelope {
            household_anchor: entry.household_anchor,
            author: entry.author,
            parents: entry.parents.clone(),
            kind,
            affects_access: entry.affects_access,
            written_at: entry.written_at,
            change,
        }))
    }

    /// Reads an entry and checks everything it says about itself.
    pub fn decode_entry(bytes: &[u8]) -> Option<LogEntry> {
        if bytes.len() > MAX_ENTRY_BYTES {
            return None;
        }
        let envelope: EntryEnvelope = from_bytes(bytes)?;
        let change = decode_change(envelope.kind, &envelope.change)?;
        let entry = LogEntry {
            household_anchor: envelope.household_anchor,
            author: envelope.author,
            parents: envelope.parents,
            affects_access: envelope.affects_access,
            change,
            written_at: envelope.written_at,
        };
        is_well_formed(&entry).then_some(entry)
    }

    /// The name of an entry with these bytes.
    pub fn identify(bytes: &[u8]) -> EntryId {
        EntryId(Sha256::digest(bytes).into())
    }

    /// The bytes a new device signs.
    pub fn encode_consent(consent: &JoinConsent) -> Vec<u8> {
        to_bytes(&(
            consent.household_anchor,
            consent.added_by,
            consent.sealing_public_key,
            consent.ownership,
        ))
    }

    /// The whole log for its file, with the household it belongs to.
    pub fn encode_log(log: &DeviceLog) -> Vec<u8> {
        let entries = log.entries.values().map(|entry| &entry.signed);
        to_bytes(&(
            LOG_FORMAT,
            log.household_anchor,
            Self::encode_entries(entries),
        ))
    }

    /// Reads what [`DeviceLogCodec::encode_log`] wrote.
    pub fn decode_log(bytes: &[u8]) -> Option<(EntryId, Vec<SignedEntry>)> {
        let (format, household_anchor, entries) = from_bytes::<(u8, EntryId, Vec<u8>)>(bytes)?;
        let entries = Self::decode_entries(&entries)?;
        (format == LOG_FORMAT).then_some((household_anchor, entries))
    }

    pub fn encode_decisions(decisions: &RemovalDecisions) -> Vec<u8> {
        to_bytes(&(DECISIONS_FORMAT, &decisions.decisions))
    }

    /// Reads what [`DeviceLogCodec::encode_decisions`] wrote.
    pub fn decode_decisions(bytes: &[u8]) -> Option<RemovalDecisions> {
        let (format, decisions): (u8, _) = from_bytes(bytes)?;
        (format == DECISIONS_FORMAT).then_some(RemovalDecisions { decisions })
    }

    /// Entries for a file or a message.
    pub fn encode_entries<'a>(entries: impl IntoIterator<Item = &'a SignedEntry>) -> Vec<u8> {
        let entries: Vec<(&[u8], &[u8])> = entries
            .into_iter()
            .map(|entry| (entry.bytes.as_slice(), entry.signature.as_slice()))
            .collect();
        to_bytes(&entries)
    }

    /// Reads what [`DeviceLogCodec::encode_entries`] wrote. Whether the
    /// entries themselves are readable is not checked here.
    pub fn decode_entries(bytes: &[u8]) -> Option<Vec<SignedEntry>> {
        from_bytes::<Vec<(Vec<u8>, Vec<u8>)>>(bytes)?
            .into_iter()
            .map(|(bytes, signature)| {
                Some(SignedEntry {
                    bytes,
                    signature: signature.try_into().ok()?,
                })
            })
            .collect()
    }
}

/// A kind this app knows must be readable; any other one is kept as unknown.
fn decode_change(kind: u32, bytes: &[u8]) -> Option<LogChange> {
    Some(match kind {
        FOUNDED => {
            let (device_name, public_keys, nonce) =
                from_bytes::<(String, DevicePublicKeys, [u8; 32])>(bytes)?;
            LogChange::Founded {
                device_name,
                public_keys,
                nonce,
            }
        }
        DEVICE_ADDED => {
            let (device_name, public_keys, ownership, consent) =
                from_bytes::<(String, DevicePublicKeys, Ownership, Vec<u8>)>(bytes)?;
            LogChange::DeviceAdded {
                device_name,
                public_keys,
                ownership,
                consent: Signature::try_from(consent).ok()?,
            }
        }
        DEVICES_REMOVED => LogChange::DevicesRemoved {
            device_ids: from_bytes::<Vec<DeviceId>>(bytes)?,
        },
        SHEET_REPLACED => LogChange::SheetReplaced(from_bytes::<LogSheet>(bytes)?),
        ENTRIES_COMBINED => bytes.is_empty().then_some(LogChange::EntriesCombined)?,
        kind => LogChange::Unknown { kind },
    })
}

fn is_well_formed(entry: &LogEntry) -> bool {
    let is_founding = matches!(entry.change, LogChange::Founded { .. });
    let has_right_place = is_founding == entry.household_anchor.is_none()
        && is_founding == entry.parents.is_empty()
        && entry.parents.len() <= MAX_PARENTS
        && is_ascending(&entry.parents);
    let is_change_right = match &entry.change {
        LogChange::Founded { public_keys, .. } => public_keys.endpoint == entry.author,
        LogChange::DeviceAdded { public_keys, .. } => public_keys.endpoint != entry.author,
        LogChange::DevicesRemoved { device_ids } => {
            !device_ids.is_empty()
                && device_ids.len() <= MAX_REMOVED_DEVICES
                && is_ascending(device_ids)
        }
        LogChange::SheetReplaced(_) | LogChange::EntriesCombined | LogChange::Unknown { .. } => {
            true
        }
    };
    let is_flag_right = match entry.change {
        LogChange::Unknown { .. } => true,
        LogChange::EntriesCombined => !entry.affects_access,
        _ => entry.affects_access,
    };
    has_right_place && is_change_right && is_flag_right
}

/// Without duplicates.
fn is_ascending<T: Ord>(items: &[T]) -> bool {
    items.is_sorted_by(|one, next| one < next)
}

fn to_bytes(value: &impl Serialize) -> Vec<u8> {
    postcard::to_stdvec(value).expect("plain data can always be written")
}

fn from_bytes<T: DeserializeOwned>(bytes: &[u8]) -> Option<T> {
    let (value, rest) = postcard::take_from_bytes(bytes).ok()?;
    rest.is_empty().then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log_test_data::{TestLog, adding, device_id, endpoint, founding, removing, sheet};

    fn entry(change: LogChange) -> LogEntry {
        let mut log = TestLog::new();
        let at = log.write(0, &[0], change);
        log.entries[at].entry.clone()
    }

    fn read(entry: &LogEntry) -> Option<LogEntry> {
        DeviceLogCodec::decode_entry(&DeviceLogCodec::encode_entry(entry)?)
    }

    fn envelope(kind: u32, affects_access: bool, change: Vec<u8>) -> Vec<u8> {
        to_bytes(&EntryEnvelope {
            household_anchor: Some(EntryId([1; 32])),
            author: endpoint(0),
            parents: vec![EntryId([1; 32])],
            kind,
            affects_access,
            written_at: Timestamp { unix_millis: 5 },
            change,
        })
    }

    fn every_change() -> Vec<LogChange> {
        let with_sheet = Ownership::WithSheet(sheet(1).sheet_id);
        vec![
            adding(1, Ownership::OwnDevice),
            adding(1, Ownership::NewPerson),
            adding(1, with_sheet),
            removing(&[1, 2]),
            LogChange::SheetReplaced(sheet(1)),
            LogChange::EntriesCombined,
        ]
    }

    #[test]
    fn entries_come_back_as_they_were() {
        let founded = TestLog::new().entries[0].entry.clone();
        assert_eq!(read(&founded), Some(founded));
        for change in every_change() {
            let entry = entry(change);
            assert_eq!(read(&entry), Some(entry));
        }
    }

    #[test]
    fn missing_and_surplus_bytes_are_refused() {
        for change in every_change() {
            let bytes = DeviceLogCodec::encode_entry(&entry(change)).expect("a known change");
            for length in 0..bytes.len() {
                assert_eq!(DeviceLogCodec::decode_entry(&bytes[..length]), None);
            }
            assert_eq!(
                DeviceLogCodec::decode_entry(&[bytes, vec![0]].concat()),
                None
            );
        }
    }

    #[test]
    fn surplus_bytes_inside_the_change_are_refused() {
        let sheet_bytes = to_bytes(&sheet(1));
        let good = envelope(SHEET_REPLACED, true, sheet_bytes.clone());
        assert!(DeviceLogCodec::decode_entry(&good).is_some());
        let surplus = envelope(SHEET_REPLACED, true, [sheet_bytes, vec![0]].concat());
        assert_eq!(DeviceLogCodec::decode_entry(&surplus), None);
        let combined = envelope(ENTRIES_COMBINED, false, vec![0]);
        assert_eq!(DeviceLogCodec::decode_entry(&combined), None);
    }

    #[test]
    fn unknown_kind_is_readable_but_not_writable() {
        for affects_access in [true, false] {
            let bytes = envelope(99, affects_access, vec![1, 2, 3]);
            let entry = DeviceLogCodec::decode_entry(&bytes).expect("the start is readable");
            assert_eq!(entry.change, LogChange::Unknown { kind: 99 });
            assert_eq!(entry.affects_access, affects_access);
            assert_eq!(entry.author, endpoint(0));
            assert_eq!(DeviceLogCodec::encode_entry(&entry), None);
        }
    }

    #[test]
    fn entry_must_have_the_right_place() {
        let mut second_founding = entry(founding(0));
        assert_eq!(read(&second_founding), None);
        second_founding.household_anchor = None;
        assert_eq!(read(&second_founding), None);
        second_founding.parents.clear();
        assert!(read(&second_founding).is_some());
        second_founding.author = endpoint(1);
        assert_eq!(read(&second_founding), None);

        let mut without_household = entry(removing(&[1]));
        without_household.household_anchor = None;
        assert_eq!(read(&without_household), None);
        let mut without_parents = entry(removing(&[1]));
        without_parents.parents.clear();
        assert_eq!(read(&without_parents), None);
    }

    #[test]
    fn parents_are_few_and_in_order() {
        let with_parents = |parents: Vec<u8>| {
            let mut entry = entry(LogChange::EntriesCombined);
            let parents = parents.into_iter();
            entry.parents = parents.map(|number| EntryId([number; 32])).collect();
            read(&entry).is_some()
        };
        assert!(with_parents((0..16).collect()));
        assert!(!with_parents((0..17).collect()));
        assert!(!with_parents(vec![2, 1]));
        assert!(!with_parents(vec![1, 1]));
    }

    #[test]
    fn removed_devices_are_few_and_in_order() {
        let is_readable = |device_ids: Vec<DeviceId>| {
            read(&entry(LogChange::DevicesRemoved { device_ids })).is_some()
        };
        let ids = |count: u8| -> Vec<DeviceId> {
            (0..count)
                .map(|number| DeviceId::from_bytes([number; 16]))
                .collect()
        };
        assert!(is_readable(ids(32)));
        assert!(!is_readable(ids(33)));
        assert!(!is_readable(ids(0)));
        assert!(!is_readable(vec![device_id(1), device_id(1)]));
        assert!(!is_readable(ids(2).into_iter().rev().collect()));
    }

    #[test]
    fn device_cannot_add_itself() {
        assert_eq!(read(&entry(adding(0, Ownership::OwnDevice))), None);
    }

    #[test]
    fn flag_must_fit_the_change() {
        for change in every_change() {
            let mut entry = entry(change);
            entry.affects_access = !entry.affects_access;
            assert_eq!(read(&entry), None);
        }
    }

    #[test]
    fn large_entries_are_refused() {
        // Two bytes for the length of the change from 128 bytes on.
        let overhead = envelope(99, true, vec![0; 200]).len() - 200;
        let bytes = envelope(99, true, vec![0; MAX_ENTRY_BYTES - overhead]);
        assert_eq!(bytes.len(), 2048);
        assert!(DeviceLogCodec::decode_entry(&bytes).is_some());
        let bytes = envelope(99, true, vec![0; MAX_ENTRY_BYTES - overhead + 1]);
        assert_eq!(DeviceLogCodec::decode_entry(&bytes), None);
    }

    #[test]
    fn name_is_the_hash_of_the_bytes() {
        let name = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let entry_id = DeviceLogCodec::identify(b"abc");
        assert_eq!(entry_id.to_string(), name);
        assert_eq!(format!("{entry_id:?}"), format!("EntryId({name})"));
    }

    #[test]
    fn consent_covers_every_value() {
        let consent = JoinConsent {
            household_anchor: EntryId([1; 32]),
            added_by: [2; 32],
            sealing_public_key: [3; 32],
            ownership: Ownership::OwnDevice,
        };
        let changed = [
            JoinConsent {
                household_anchor: EntryId([9; 32]),
                ..consent.clone()
            },
            JoinConsent {
                added_by: [9; 32],
                ..consent.clone()
            },
            JoinConsent {
                sealing_public_key: [9; 32],
                ..consent.clone()
            },
            JoinConsent {
                ownership: Ownership::NewPerson,
                ..consent.clone()
            },
        ];
        let bytes = DeviceLogCodec::encode_consent(&consent);
        for other in changed {
            assert_ne!(DeviceLogCodec::encode_consent(&other), bytes);
        }
    }

    #[test]
    fn lists_come_back_as_they_were() {
        let entries: Vec<SignedEntry> = TestLog::with_devices(3)
            .entries
            .into_iter()
            .map(|entry| entry.signed)
            .collect();
        let bytes = DeviceLogCodec::encode_entries(&entries);
        assert_eq!(DeviceLogCodec::decode_entries(&bytes), Some(entries));
        assert_eq!(
            DeviceLogCodec::decode_entries(&[bytes, vec![0]].concat()),
            None
        );
        assert_eq!(DeviceLogCodec::decode_entries(&[0]), Some(Vec::new()));
        let short_signature = to_bytes(&[(vec![1_u8], vec![2_u8; 63])].to_vec());
        assert_eq!(DeviceLogCodec::decode_entries(&short_signature), None);
    }

    #[test]
    fn files_come_back_as_they_were() {
        let log = TestLog::with_devices(3);
        let bytes = DeviceLogCodec::encode_log(&log.log());
        let (anchor, entries) = DeviceLogCodec::decode_log(&bytes).expect("it is a log");
        assert_eq!(anchor, log.id(0));
        assert_eq!(entries.len(), 3);
        let decisions = log.answers(&[(1, true), (2, false)]);
        let answers = DeviceLogCodec::encode_decisions(&decisions);
        assert_eq!(DeviceLogCodec::decode_decisions(&answers), Some(decisions));

        for (file, format) in [(bytes, LOG_FORMAT), (answers, DECISIONS_FORMAT)] {
            assert_eq!(file[0], format);
            let mut other = file.clone();
            other[0] += 1;
            assert_eq!(DeviceLogCodec::decode_log(&other), None);
            assert_eq!(DeviceLogCodec::decode_decisions(&other), None);
            let surplus = [file, vec![0]].concat();
            assert_eq!(DeviceLogCodec::decode_log(&surplus), None);
            assert_eq!(DeviceLogCodec::decode_decisions(&surplus), None);
        }
    }
}
