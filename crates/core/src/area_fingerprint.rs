//! Tells whether an area changed since it was backed up.

use automerge::{AutoCommit, ObjId, ObjType, ROOT, ReadDoc, Value};
use sha2::{Digest, Sha256};

use crate::{area_schema as schema, document_fields::values, household::AreaDocument};

/// What the devices write all the time without anybody changing anything.
const NO_CONTENT: [&str; 4] = [
    schema::BACKUP_STATUS,
    schema::DEVICE_STATUS,
    schema::JOB,
    schema::WAKE_ENDPOINT,
];

/// Calculates the fingerprint of what the app shows of an area.
#[derive(Debug)]
pub struct AreaFingerprint;

impl AreaFingerprint {
    /// Leaves out what the devices tell of themselves. Otherwise each backup
    /// would be a reason for the next one.
    pub fn calculate(area: &AreaDocument) -> [u8; 32] {
        let mut hasher = Sha256::new();
        let document = &area.document;
        for key in document.keys(ROOT) {
            if !NO_CONTENT.iter().any(|kind| key.starts_with(kind)) {
                add_entry(&mut hasher, document, &ROOT, &key);
            }
        }
        hasher.finalize().into()
    }

    /// Takes in a file that nobody can read right now. `nonce` is another one
    /// whenever the file is saved.
    pub fn include_file(fingerprint: &[u8; 32], nonce: &[u8]) -> [u8; 32] {
        Sha256::digest([fingerprint, nonce].concat()).into()
    }
}

fn add_entry(hasher: &mut Sha256, document: &AutoCommit, map: &ObjId, key: &str) {
    add_text(hasher, key);
    let values: Vec<_> = values(document, map, key).collect();
    // What was written at the same time and lost may be shown as well.
    add_text(hasher, &format!("{} values", values.len()));
    for (value, id) in values {
        add_value(hasher, document, &value, &id);
    }
}

fn add_value(hasher: &mut Sha256, document: &AutoCommit, value: &Value<'_>, id: &ObjId) {
    match value {
        Value::Object(ObjType::Map) => {
            let keys: Vec<_> = document.keys(id).collect();
            add_text(hasher, &format!("{} entries", keys.len()));
            for key in keys {
                add_entry(hasher, document, id, &key);
            }
        }
        Value::Object(ObjType::Text) => {
            add_text(hasher, &document.text(id).unwrap_or_default());
        }
        // The app writes nothing else.
        Value::Object(other) => add_text(hasher, &format!("{other:?}")),
        Value::Scalar(value) => add_text(hasher, &format!("{value:?}")),
    }
}

/// The length first, so that no two contents look the same.
fn add_text(hasher: &mut Sha256, text: &str) {
    hasher.update((text.len() as u64).to_be_bytes());
    hasher.update(text);
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{
        backup_status_entries::BackupStatusEntries,
        document_fields::update_long_text,
        document_fields::{delete, map_in, put},
        household::{DeviceId, Member, MemberId},
        household_document_mapper::{HouseholdDocumentMapper, test_data::founding_documents},
    };

    fn family() -> AreaDocument {
        founding_documents().remove(0)
    }

    #[test]
    fn every_change_of_the_content_counts() {
        let area = family();
        let before = AreaFingerprint::calculate(&area);
        let member = Member {
            member_id: MemberId::from_bytes([7; 16]),
            name: "Robin".into(),
        };
        let area = HouseholdDocumentMapper::write_member(area, &member);
        let with_robin = AreaFingerprint::calculate(&area);
        assert_ne!(before, with_robin);
        let renamed = Member {
            name: "Kim".into(),
            ..member
        };
        let area = HouseholdDocumentMapper::write_member(area, &renamed);
        assert_ne!(with_robin, AreaFingerprint::calculate(&area));
        let area = HouseholdDocumentMapper::remove_member(area, member.member_id);
        assert_eq!(before, AreaFingerprint::calculate(&area));
    }

    #[test]
    fn a_change_in_a_long_text_counts() {
        let with_text = |text| {
            let mut area = family();
            update_long_text(&mut area.document, &ROOT, "text", text);
            AreaFingerprint::calculate(&area)
        };
        assert_eq!(with_text("Size 31"), with_text("Size 31"));
        assert_ne!(with_text("Size 31"), with_text("Size 32"));
    }

    #[test]
    fn what_was_written_at_the_same_time_and_lost_counts() {
        let mut start = family();
        let mut write = |value: i64| {
            let mut version = start.document.fork();
            put(&mut version, &ROOT, "x", value);
            version
        };
        let mut versions = [1, 2, 3].map(&mut write);
        let mut calculate = |numbers: &[usize]| {
            let mut area = family();
            area.document = start.document.fork();
            for number in numbers {
                area.document.merge(&mut versions[*number]).unwrap();
            }
            AreaFingerprint::calculate(&area)
        };
        let all = calculate(&[0, 1, 2]);
        assert_eq!(all, calculate(&[2, 1, 0]));
        let others = [[0, 1], [0, 2], [1, 2]];
        assert!(others.iter().all(|some| calculate(some) != all));
    }

    #[test]
    fn what_devices_tell_of_themselves_is_no_change() {
        let area = family();
        let before = AreaFingerprint::calculate(&area);
        let device = DeviceId::from_bytes([1; 16]);
        let mut area = BackupStatusEntries::note(area, device, date(2027, 1, 5));
        for key in ["device_status:1:seen_at", "job:1:claim", "wake_endpoint:1"] {
            put(&mut area.document, &ROOT, key, 5);
        }
        assert_eq!(before, AreaFingerprint::calculate(&area));
    }

    #[test]
    fn what_stands_in_a_map_is_not_taken_for_what_stands_beside_it() {
        let mut inside = family();
        let map = map_in(&mut inside.document, &ROOT, "x");
        put(&mut inside.document, &map, "y", 1);
        let mut beside = family();
        map_in(&mut beside.document, &ROOT, "x");
        put(&mut beside.document, &ROOT, "y", 1);
        assert_ne!(
            AreaFingerprint::calculate(&inside),
            AreaFingerprint::calculate(&beside)
        );
        delete(&mut inside.document, &ROOT, "x");
        assert_eq!(
            AreaFingerprint::calculate(&inside),
            AreaFingerprint::calculate(&family())
        );
    }

    #[test]
    fn a_file_counts_as_changed_once_it_is_saved_again() {
        let include = AreaFingerprint::include_file;
        let saved = include(&[1; 32], &[2; 24]);
        assert_eq!(saved, include(&[1; 32], &[2; 24]));
        assert_ne!(saved, include(&[1; 32], &[3; 24]));
        assert_ne!(saved, include(&[2; 32], &[2; 24]));
        assert_ne!(saved, [1; 32]);
    }
}
