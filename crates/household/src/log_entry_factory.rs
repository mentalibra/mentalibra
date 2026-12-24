//! Creates the entries this device adds to the device log.

use std::collections::BTreeSet;

use mentalibra_core::{
    device_log::{DeviceLog, EntryId, LogChange, LogEntry, LogSheet, Ownership, Signature},
    device_log_codec::{DeviceLogCodec, MAX_PARENTS, MAX_REMOVED_DEVICES},
    household::{DeviceId, DevicePublicKeys, RecoveryWrap, Timestamp},
};

/// More than anybody types, and never too much for an entry.
const MAX_NAME_CHARS: usize = 100;

/// Creates entries. Whether they are allowed is decided elsewhere.
#[derive(Debug)]
pub struct LogEntryFactory;

impl LogEntryFactory {
    /// The first entry of a new household.
    pub fn create_founding(
        device_name: &str,
        public_keys: DevicePublicKeys,
        nonce: [u8; 32],
        now: Timestamp,
    ) -> LogEntry {
        LogEntry {
            household_anchor: None,
            author: public_keys.endpoint,
            parents: Vec::new(),
            affects_access: true,
            change: LogChange::Founded {
                device_name: shorten(device_name),
                public_keys,
                nonce,
            },
            written_at: now,
        }
    }

    /// One entry for each change, one after another. If the log has more last
    /// entries than fit into one, others come before that combine them.
    pub fn create(
        log: &DeviceLog,
        changes: Vec<LogChange>,
        author: [u8; 32],
        now: Timestamp,
    ) -> Vec<LogEntry> {
        let write = |change: LogChange, mut parents: Vec<EntryId>| {
            parents.sort();
            LogEntry {
                household_anchor: Some(log.household_anchor),
                author,
                parents,
                affects_access: !matches!(change, LogChange::EntriesCombined),
                change,
                written_at: now,
            }
        };
        let mut entries = Vec::new();
        if changes.is_empty() {
            return entries;
        }
        let mut last = find_last_entries(log);
        while last.len() > MAX_PARENTS {
            let mut combined = Vec::new();
            for parents in last.chunks(MAX_PARENTS) {
                let entry = write(LogChange::EntriesCombined, parents.to_vec());
                combined.push(identify(&entry));
                entries.push(entry);
            }
            last = combined;
        }
        for change in changes {
            let entry = write(change, last);
            last = vec![identify(&entry)];
            entries.push(entry);
        }
        entries
    }

    /// Adds a device that agreed to it.
    pub fn create_addition(
        device_name: &str,
        public_keys: DevicePublicKeys,
        ownership: Ownership,
        consent: Signature,
    ) -> LogChange {
        LogChange::DeviceAdded {
            device_name: shorten(device_name),
            public_keys,
            ownership,
            consent,
        }
    }

    /// Makes a sheet the valid one. `None` for a sheet from before it had a
    /// sealing key.
    pub fn create_sheet(sheet: &RecoveryWrap) -> Option<LogChange> {
        Some(LogChange::SheetReplaced(LogSheet {
            sheet_id: sheet.sheet_id,
            salt: sheet.salt,
            proof_public_key: sheet.proof_public_key,
            sealing_public_key: sheet.sealing_public_key?,
        }))
    }

    /// Removes the devices, in as few entries as possible.
    pub fn create_removal(device_ids: &[DeviceId]) -> Vec<LogChange> {
        let device_ids: BTreeSet<DeviceId> = device_ids.iter().copied().collect();
        let device_ids: Vec<DeviceId> = device_ids.into_iter().collect();
        device_ids
            .chunks(MAX_REMOVED_DEVICES)
            .map(|some| LogChange::DevicesRemoved {
                device_ids: some.to_vec(),
            })
            .collect()
    }
}

fn shorten(name: &str) -> String {
    name.chars().take(MAX_NAME_CHARS).collect()
}

/// The entries nobody named as a parent yet.
fn find_last_entries(log: &DeviceLog) -> Vec<EntryId> {
    let entries = log.entries.values();
    let parents: BTreeSet<EntryId> = entries
        .flat_map(|entry| entry.entry.parents.iter().copied())
        .collect();
    let ids = log.entries.keys().copied();
    ids.filter(|entry_id| !parents.contains(entry_id)).collect()
}

/// # Panics
/// For a change of a newer app. This device never writes one.
fn identify(entry: &LogEntry) -> EntryId {
    let bytes = DeviceLogCodec::encode_entry(entry).expect("this app knows its own changes");
    DeviceLogCodec::identify(&bytes)
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        device_log::{DeviceState, JoinOffer, RemovalDecisions},
        device_log_merge::DeviceLogMerge,
        device_log_rules::DeviceLogRules,
        log_identifiers::LogIdentifiers,
    };
    use mentalibra_store::{
        key_wrapper::KeyWrapper, keys::DeviceSecrets, message_signer::MessageSigner,
        secret_provider::SecretProvider,
    };

    use super::*;
    use crate::recovery_code_factory::RecoveryCodeFactory;

    const NOW: Timestamp = Timestamp { unix_millis: 5 };

    fn founded(secrets: &DeviceSecrets) -> DeviceLog {
        let entry = LogEntryFactory::create_founding("Phone", secrets.public_keys(), [4; 32], NOW);
        let entry = MessageSigner::sign_entry(&entry, &secrets.endpoint).unwrap();
        let log = DeviceLog {
            household_anchor: entry.entry_id,
            entries: Default::default(),
        };
        DeviceLogMerge::add(log, [entry])
    }

    fn write(log: DeviceLog, secrets: &DeviceSecrets, changes: Vec<LogChange>) -> DeviceLog {
        let author = secrets.public_keys().endpoint;
        let entries = LogEntryFactory::create(&log, changes, author, NOW);
        let signed = entries
            .iter()
            .map(|entry| MessageSigner::sign_entry(entry, &secrets.endpoint).unwrap());
        let count = log.entries.len() + entries.len();
        let log = DeviceLogMerge::add(log, signed);
        assert_eq!(log.entries.len(), count, "every parent is there");
        log
    }

    fn adding(log: &DeviceLog, inviting: &DeviceSecrets, new: &DeviceSecrets) -> LogChange {
        let offer = JoinOffer {
            household_anchor: log.household_anchor,
            added_by: inviting.public_keys().endpoint,
            ownership: Ownership::OwnDevice,
        };
        let consent = MessageSigner::sign_consent(&offer, new);
        LogEntryFactory::create_addition("Tablet", new.public_keys(), offer.ownership, consent)
    }

    fn id_of(secrets: &DeviceSecrets) -> DeviceId {
        LogIdentifiers::device_id(&secrets.public_keys().endpoint)
    }

    fn states(log: &DeviceLog, state: DeviceState) -> usize {
        let access = DeviceLogRules::decide_access(log, &RemovalDecisions::default());
        let devices = access.devices.iter();
        devices.filter(|device| device.state == state).count()
    }

    #[test]
    fn nothing_to_change_writes_nothing() {
        let phone = SecretProvider::draw_device_secrets();
        let log = founded(&phone);
        let author = phone.public_keys().endpoint;
        assert_eq!(LogEntryFactory::create(&log, Vec::new(), author, NOW), []);
        assert_eq!(LogEntryFactory::create_removal(&[]), []);
    }

    #[test]
    fn a_hundred_devices_are_removed_in_few_entries() {
        let phone = SecretProvider::draw_device_secrets();
        let mut log = founded(&phone);
        let devices: Vec<DeviceSecrets> = (0..100)
            .map(|_| SecretProvider::draw_device_secrets())
            .collect();
        let added = devices
            .iter()
            .map(|new| adding(&log, &phone, new))
            .collect();
        log = write(log, &phone, added);
        assert_eq!(states(&log, DeviceState::Active), 101);
        let ids: Vec<DeviceId> = devices.iter().chain(&devices).map(id_of).collect();
        let removal = LogEntryFactory::create_removal(&ids);
        assert_eq!(removal.len(), 4, "32 at a time, each device once");
        log = write(log, &phone, removal);
        assert_eq!(states(&log, DeviceState::Active), 1);
        assert_eq!(states(&log, DeviceState::Removed), 100);
    }

    #[test]
    fn many_last_entries_do_not_prevent_a_removal() {
        // 16 last entries fit; one more needs combining, 300 need two rounds.
        for (count, combined) in [(16, 0), (17, 2), (300, 19 + 2)] {
            let phone = SecretProvider::draw_device_secrets();
            let tablet = SecretProvider::draw_device_secrets();
            let mut log = founded(&phone);
            let change = adding(&log, &phone, &tablet);
            log = write(log, &phone, vec![change]);
            let before = log.clone();
            for number in 0..count {
                let author = tablet.public_keys().endpoint;
                let change = LogEntryFactory::create_removal(&[id_of(&phone)]);
                let now = Timestamp {
                    unix_millis: number,
                };
                let entries = LogEntryFactory::create(&before, change, author, now);
                let entry = MessageSigner::sign_entry(&entries[0], &tablet.endpoint).unwrap();
                log = DeviceLogMerge::add(log, [entry]);
            }
            let known = log.entries.len();
            let removal = LogEntryFactory::create_removal(&[id_of(&tablet)]);
            log = write(log, &phone, removal);
            assert_eq!(log.entries.len(), known + combined + 1);
            assert_eq!(find_last_entries(&log).len(), 1);
        }
    }

    #[test]
    fn a_sheet_is_logged_with_its_public_part() {
        let household = SecretProvider::draw_new_household_keys();
        let digits = SecretProvider::draw_recovery_digits();
        let code = RecoveryCodeFactory::create(&digits);
        let mut sheet = KeyWrapper::wrap_with_recovery_code(&code, &household.family_key, NOW);
        let expected = LogSheet {
            sheet_id: sheet.sheet_id,
            salt: sheet.salt,
            proof_public_key: sheet.proof_public_key,
            sealing_public_key: sheet.sealing_public_key.unwrap(),
        };
        let logged = LogEntryFactory::create_sheet(&sheet);
        assert_eq!(logged, Some(LogChange::SheetReplaced(expected)));
        sheet.sealing_public_key = None;
        assert_eq!(LogEntryFactory::create_sheet(&sheet), None);
    }

    #[test]
    fn a_long_name_is_cut_and_a_short_one_kept() {
        assert_eq!(shorten("Phone"), "Phone");
        assert_eq!(shorten(&"é".repeat(101)), "é".repeat(100));
    }
}
