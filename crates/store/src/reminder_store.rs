//! What only this device knows about reminders. It is read while the app is
//! locked, so it never holds a title of something private.

use std::sync::{Arc, Mutex, PoisonError};

use mentalibra_core::{
    household::{StoreProblem, Timestamp},
    reminder::DeviceReminders,
    reminder_history::ReminderHistory,
};

use crate::{
    household_file_provider::HouseholdFileProvider, keyring_protector::KeyringProtector,
    keystore_provider::KeystoreProvider, save_error::SaveError,
};

/// First byte of the encoded record. Raise it when the layout changes.
const FORMAT: u8 = 3;

/// The same without the offers that were seen, which come last.
const FORMAT_WITHOUT_OFFERS: u8 = 2;

/// Also without what is held back, which comes before them.
const FORMAT_WITHOUT_HELD: u8 = 1;

/// An empty list in their place.
const NOTHING: u8 = 0;

/// Keeps [`DeviceReminders`] encrypted with the device's master key and
/// replaces the file whole. Clones wait for each other.
#[derive(Debug, Clone)]
pub struct ReminderStore {
    files: HouseholdFileProvider,
    protector: KeyringProtector,
    changing: Arc<Mutex<()>>,
}

impl ReminderStore {
    pub fn new(files: HouseholdFileProvider, keystore: KeystoreProvider) -> Self {
        Self {
            files,
            protector: KeyringProtector::new(keystore),
            changing: Arc::default(),
        }
    }

    /// Begins a new record if there is none or if it is damaged. An error may
    /// pass: what is saved stays as it is.
    pub fn load(&self, now: Timestamp) -> Result<DeviceReminders, SaveError> {
        let _changing = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(record) = self.read()? {
            return Ok(ReminderHistory::adjust(record, now));
        }
        let record = ReminderHistory::begin(now);
        // The next time it is tried again.
        drop(self.write(&record));
        Ok(record)
    }

    /// Replaces the record. The same one is not written again.
    pub fn change(
        &self,
        now: Timestamp,
        change: impl FnOnce(DeviceReminders) -> DeviceReminders,
    ) -> Result<(), SaveError> {
        let _changing = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        let saved = self.read()?;
        let record = saved.clone().unwrap_or_else(|| ReminderHistory::begin(now));
        let record = change(ReminderHistory::adjust(record, now));
        if saved.as_ref() == Some(&record) {
            return Ok(());
        }
        self.write(&record)
    }

    /// Forgets everything, for a device that leaves the household.
    pub fn remove(&self) -> Result<(), SaveError> {
        let _changing = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(self.files.remove_reminders_file()?)
    }

    fn read(&self) -> Result<Option<DeviceReminders>, SaveError> {
        let Some(blob) = self.files.read_reminders_file()? else {
            return Ok(None);
        };
        match self.protector.unprotect_bytes(&blob) {
            Ok(bytes) => Ok(decode(&bytes)),
            Err(StoreProblem::KeystoreUnavailable) => Err(SaveError::Unreadable),
            Err(_) => Ok(None),
        }
    }

    fn write(&self, record: &DeviceReminders) -> Result<(), SaveError> {
        let bytes =
            postcard::to_extend(record, vec![FORMAT]).expect("a record always has a byte form");
        let blob = self.protector.protect_bytes(&bytes)?;
        self.files.write_reminders_file(&blob)?;
        Ok(())
    }
}

/// `None` if it is damaged or was written by a newer app.
fn decode(bytes: &[u8]) -> Option<DeviceReminders> {
    let (&format, content) = bytes.split_first()?;
    let content = match format {
        FORMAT => content.to_vec(),
        FORMAT_WITHOUT_OFFERS => [content, &[NOTHING]].concat(),
        FORMAT_WITHOUT_HELD => [content, &[NOTHING, NOTHING]].concat(),
        _ => return None,
    };
    match postcard::take_from_bytes(&content) {
        Ok((record, [])) => Some(record),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::reminder::{
        HeldReminder, PrivateTime, ReminderKey, ReminderSubject, SeenOffer,
    };
    use tempfile::{TempDir, tempdir};

    use super::*;
    use crate::keystore_provider::test_data::{memory_keystore, no_keystore};

    const fn at(unix_millis: i64) -> Timestamp {
        Timestamp { unix_millis }
    }

    fn store(folder: &TempDir) -> ReminderStore {
        ReminderStore::new(HouseholdFileProvider::new(folder.path()), memory_keystore())
    }

    fn full(mut record: DeviceReminders) -> DeviceReminders {
        record.is_silent = true;
        record.shown = vec![ReminderKey {
            begins: at(30),
            subject: ReminderSubject::Entry([7; 16]),
        }];
        record.private_times = vec![PrivateTime {
            date: "2027-01-05".parse().unwrap(),
            at: Some(at(50)),
            ends: Some(at(60)),
            is_event: true,
        }];
        record.held = vec![HeldReminder {
            key: ReminderKey {
                begins: at(70),
                subject: ReminderSubject::PrivateTask,
            },
            since: Some(at(75)),
            until: at(80),
        }];
        record.seen_offers = vec![SeenOffer {
            offer_id: [8; 16],
            seen_at: at(1),
            is_shown: true,
            is_shown_again: true,
        }];
        record
    }

    #[test]
    fn the_first_look_is_remembered() {
        let folder = tempdir().unwrap();
        let store = store(&folder);
        let first = ReminderHistory::begin(at(5));
        assert_eq!(store.load(at(5)).unwrap(), first);
        assert_eq!(store.load(at(9)).unwrap(), first);
        // The clock was set back.
        assert_eq!(store.load(at(3)).unwrap(), ReminderHistory::begin(at(3)));
    }

    #[test]
    fn a_change_is_kept_and_counts_from_the_clock() {
        let folder = tempdir().unwrap();
        let store = store(&folder);
        store.change(at(4), full).unwrap();
        let expected = full(ReminderHistory::begin(at(4)));
        assert_eq!(store.load(at(9)).unwrap(), expected);
        store.change(at(2), |record| record).unwrap();
        let expected = full(ReminderHistory::begin(at(2)));
        assert_eq!(store.load(at(9)).unwrap(), expected);
    }

    /// An update of the app must not forget what was shown.
    #[test]
    fn a_record_of_an_earlier_app_is_still_read() {
        let mut record = full(ReminderHistory::begin(at(4)));
        record.seen_offers.clear();
        let second = (
            record.is_silent,
            record.starts_at,
            record.last_check_at,
            &record.shown,
            &record.private_times,
            &record.held,
        );
        let bytes = postcard::to_extend(&second, vec![2]).unwrap();
        assert_eq!(decode(&bytes), Some(record.clone()));
        record.held.clear();
        let earlier = (
            record.is_silent,
            record.starts_at,
            record.last_check_at,
            &record.shown,
            &record.private_times,
        );
        let bytes = postcard::to_extend(&earlier, vec![1]).unwrap();
        assert_eq!(decode(&bytes), Some(record));
        assert_eq!(decode(&[&bytes[..], &[0]].concat()), None);
        assert_eq!(decode(&[&[4], &bytes[1..]].concat()), None);
    }

    #[test]
    fn the_same_record_is_not_written_again() {
        let folder = tempdir().unwrap();
        let store = store(&folder);
        store.change(at(4), full).unwrap();
        let path = folder.path().join("reminders");
        let before = std::fs::read(&path).unwrap();
        store.change(at(5), |record| record).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn only_this_device_reads_it() {
        let folder = tempdir().unwrap();
        store(&folder).change(at(1), full).unwrap();
        let on_disk = std::fs::read(folder.path().join("reminders")).unwrap();
        assert!(!on_disk.windows(16).any(|window| window == [7; 16]));
    }

    #[test]
    fn what_cannot_be_read_right_now_stays() {
        let folder = tempdir().unwrap();
        let store = store(&folder);
        store.change(at(1), full).unwrap();
        let files = HouseholdFileProvider::new(folder.path());
        let without_key = ReminderStore::new(files, no_keystore());
        assert!(without_key.load(at(2)).is_err());
        assert!(without_key.change(at(2), |record| record).is_err());
        assert!(store.load(at(2)).unwrap().is_silent);
        // A folder in the place of the file cannot be read either.
        let folder = tempdir().unwrap();
        std::fs::create_dir(folder.path().join("reminders")).unwrap();
        let files = HouseholdFileProvider::new(folder.path());
        assert!(files.read_reminders_file().is_err());
        assert!(files.remove_reminders_file().is_err());
        // What can be removed goes anyway.
        let folder = tempdir().unwrap();
        let store = self::store(&folder);
        store.change(at(1), full).unwrap();
        std::fs::create_dir(folder.path().join("reminders.new")).unwrap();
        assert!(store.remove().is_err());
        assert!(!folder.path().join("reminders").exists());
    }

    #[test]
    fn a_failed_write_is_reported() {
        let folder = tempdir().unwrap();
        let store = store(&folder);
        std::fs::create_dir(folder.path().join("reminders.new")).unwrap();
        assert!(store.change(at(1), full).is_err());
        assert_eq!(store.load(at(1)).unwrap(), ReminderHistory::begin(at(1)));
    }

    #[test]
    fn another_layout_counts_as_missing() {
        let folder = tempdir().unwrap();
        let store = store(&folder);
        for bytes in [vec![], vec![FORMAT], vec![FORMAT + 1, 0, 0, 0, 0]] {
            let blob = store.protector.protect_bytes(&bytes).unwrap();
            store.files.write_reminders_file(&blob).unwrap();
            assert_eq!(store.load(at(4)).unwrap(), ReminderHistory::begin(at(4)));
        }
    }

    #[test]
    fn nothing_is_left_after_it_was_removed() {
        let folder = tempdir().unwrap();
        let store = store(&folder);
        store.change(at(1), full).unwrap();
        std::fs::write(folder.path().join("reminders.new"), []).unwrap();
        store.remove().unwrap();
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
        store.remove().unwrap();
        assert_eq!(store.load(at(2)).unwrap(), ReminderHistory::begin(at(2)));
    }
}
