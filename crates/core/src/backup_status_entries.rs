//! What the devices tell each other of their backups.

use automerge::{ROOT, ReadDoc};
use jiff::civil::Date;

use crate::{
    area_schema as schema,
    document_fields::{put, text},
    household::{AreaDocument, DeviceId},
};

/// That a device made a backup, as far as it told the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackupStatusEntry {
    pub device_id: DeviceId,
    pub saved_on: Date,
}

/// Days after which a device tells of a backup again. More often would only
/// grow the document.
const DAYS_BETWEEN_ENTRIES: i32 = 7;

/// Notes in the family area when a device made a backup. Each device has an
/// entry of its own.
#[derive(Debug)]
pub struct BackupStatusEntries;

impl BackupStatusEntries {
    /// Leaves the area alone if the last entry is not a week old. One from the
    /// future, after a clock was wrong, does not count.
    pub fn note(mut area: AreaDocument, device_id: DeviceId, today: Date) -> AreaDocument {
        let key = format!("{}{device_id}", schema::BACKUP_STATUS);
        let is_recent = read(&area, &key)
            .and_then(|saved_on| today.since(saved_on).ok())
            .is_some_and(|age| (0..DAYS_BETWEEN_ENTRIES).contains(&age.get_days()));
        if !is_recent {
            put(&mut area.document, &ROOT, &key, today.to_string());
        }
        area
    }

    /// The entries of all devices, ordered by identifier.
    pub fn list(area: &AreaDocument) -> Vec<BackupStatusEntry> {
        area.document
            .keys(ROOT)
            .filter_map(|key| {
                Some(BackupStatusEntry {
                    device_id: DeviceId::parse(key.strip_prefix(schema::BACKUP_STATUS)?)?,
                    saved_on: read(area, &key)?,
                })
            })
            .collect()
    }
}

fn read(area: &AreaDocument, key: &str) -> Option<Date> {
    text(&area.document, &ROOT, key)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::household_document_mapper::test_data::founding_documents;

    const ONE: DeviceId = DeviceId::from_bytes([1; 16]);
    const TWO: DeviceId = DeviceId::from_bytes([2; 16]);

    fn days_noted(days: &[Date]) -> Vec<Date> {
        let family = founding_documents().remove(0);
        let area = days.iter().fold(family, |area, day| {
            BackupStatusEntries::note(area, ONE, *day)
        });
        let entries = BackupStatusEntries::list(&area);
        entries.iter().map(|entry| entry.saved_on).collect()
    }

    #[test]
    fn a_device_tells_of_its_backups_once_a_week() {
        let first = date(2027, 1, 28);
        assert_eq!(days_noted(&[]), []);
        assert_eq!(days_noted(&[first, date(2027, 2, 3)]), [first]);
        let later = date(2027, 2, 4);
        assert_eq!(days_noted(&[first, later]), [later]);
        let much_later = date(2027, 3, 28);
        assert_eq!(days_noted(&[first, much_later]), [much_later]);
    }

    #[test]
    fn an_entry_from_the_future_is_corrected() {
        let today = date(2027, 1, 28);
        assert_eq!(days_noted(&[date(2027, 1, 29), today]), [today]);
    }

    #[test]
    fn every_device_has_its_own_entry() {
        let day = date(2027, 1, 28);
        let area = BackupStatusEntries::note(founding_documents().remove(0), TWO, day);
        let mut area = BackupStatusEntries::note(area, ONE, day);
        let entry = |device_id| BackupStatusEntry {
            device_id,
            saved_on: day,
        };
        assert_eq!(BackupStatusEntries::list(&area), [entry(ONE), entry(TWO)]);
        let key = format!("{}{ONE}", schema::BACKUP_STATUS);
        put(&mut area.document, &ROOT, &key, "yesterday");
        assert_eq!(BackupStatusEntries::list(&area), [entry(TWO)]);
    }
}
