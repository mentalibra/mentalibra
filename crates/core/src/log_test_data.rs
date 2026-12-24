//! Builds device logs for tests. Devices are numbers. Nothing is signed.

use std::collections::BTreeSet;

use crate::{
    device_log::{
        DeviceLog, DeviceState, EntryId, HouseholdAccess, LogChange, LogEntry, LogSheet, Ownership,
        RemovalDecisions, SignedEntry, VerifiedEntry,
    },
    device_log_codec::DeviceLogCodec,
    device_log_merge::DeviceLogMerge,
    device_log_rules::DeviceLogRules,
    household::{DeviceId, DevicePublicKeys, SheetId, Timestamp},
    log_identifiers::LogIdentifiers,
};

pub fn endpoint(device: u8) -> [u8; 32] {
    [device + 1; 32]
}

pub fn device_id(device: u8) -> DeviceId {
    LogIdentifiers::device_id(&endpoint(device))
}

pub fn founding(device: u8) -> LogChange {
    LogChange::Founded {
        device_name: format!("Device {device}"),
        public_keys: public_keys(device),
        nonce: [3; 32],
    }
}

pub fn adding(device: u8, ownership: Ownership) -> LogChange {
    LogChange::DeviceAdded {
        device_name: format!("Device {device}"),
        public_keys: public_keys(device),
        ownership,
        consent: [0; 64],
    }
}

pub fn removing(devices: &[u8]) -> LogChange {
    let mut device_ids: Vec<DeviceId> = devices.iter().map(|device| device_id(*device)).collect();
    device_ids.sort();
    LogChange::DevicesRemoved { device_ids }
}

pub fn sheet(number: u8) -> LogSheet {
    LogSheet {
        sheet_id: SheetId::from_bytes([number; 16]),
        salt: [number; 32],
        proof_public_key: [number; 32],
        sealing_public_key: [number; 32],
    }
}

fn public_keys(device: u8) -> DevicePublicKeys {
    DevicePublicKeys {
        endpoint: endpoint(device),
        sealing: [device + 101; 32],
    }
}

/// A household of which every entry stays available by its number.
#[derive(Debug, Clone)]
pub struct TestLog {
    pub entries: Vec<VerifiedEntry>,
}

impl TestLog {
    /// Device 0 founds the household.
    pub fn new() -> Self {
        let mut log = Self {
            entries: Vec::new(),
        };
        log.write(0, &[], founding(0));
        log
    }

    /// Device 0 founds the household and adds the other ones, each as somebody
    /// new, one after another.
    pub fn with_devices(count: u8) -> Self {
        let mut log = Self::new();
        for device in 1..count {
            let last = log.entries.len() - 1;
            log.write(0, &[last], adding(device, Ownership::NewPerson));
        }
        log
    }

    /// Adds an entry after the given ones and returns its number.
    pub fn write(&mut self, author: u8, parents: &[usize], change: LogChange) -> usize {
        let affects_access = !matches!(change, LogChange::EntriesCombined);
        let mut parents: Vec<EntryId> = parents.iter().map(|at| self.id(*at)).collect();
        parents.sort();
        let entry = LogEntry {
            household_anchor: self.entries.first().map(|entry| entry.entry_id),
            author: endpoint(author),
            parents,
            affects_access,
            change,
            written_at: Timestamp {
                unix_millis: self.entries.len() as i64,
            },
        };
        self.push(entry)
    }

    pub fn push(&mut self, entry: LogEntry) -> usize {
        // An unknown change cannot be encoded, so its name is made up.
        let bytes = DeviceLogCodec::encode_entry(&entry)
            .unwrap_or_else(|| format!("{entry:?}").into_bytes());
        self.entries.push(VerifiedEntry {
            entry_id: DeviceLogCodec::identify(&bytes),
            entry,
            signed: SignedEntry {
                bytes,
                signature: [0; 64],
            },
        });
        self.entries.len() - 1
    }

    pub fn id(&self, at: usize) -> EntryId {
        self.entries[at].entry_id
    }

    /// The numbers with everything before them.
    pub fn close(&self, numbers: impl IntoIterator<Item = usize>) -> BTreeSet<usize> {
        let mut open: Vec<usize> = numbers.into_iter().collect();
        let mut closed = BTreeSet::new();
        while let Some(at) = open.pop() {
            if closed.insert(at) {
                let parents = self.entries[at].entry.parents.iter();
                open.extend(parents.map(|parent| self.number_of(*parent)));
            }
        }
        closed
    }

    /// Those of the numbers that are nobody's parents.
    pub fn heads(&self, known: &BTreeSet<usize>) -> Vec<usize> {
        let parents: BTreeSet<EntryId> = known
            .iter()
            .flat_map(|at| self.entries[*at].entry.parents.iter().copied())
            .collect();
        let is_head = |at: &usize| !parents.contains(&self.id(*at));
        known.iter().copied().filter(is_head).collect()
    }

    pub fn log(&self) -> DeviceLog {
        self.part(0..self.entries.len())
    }

    pub fn part(&self, numbers: impl IntoIterator<Item = usize>) -> DeviceLog {
        let empty = DeviceLog {
            household_anchor: self.id(0),
            entries: Default::default(),
        };
        let entries = numbers.into_iter().map(|at| self.entries[at].clone());
        DeviceLogMerge::add(empty, entries)
    }

    pub fn access(&self) -> HouseholdAccess {
        self.access_with(&[])
    }

    /// With answers about the entries with these numbers.
    pub fn access_with(&self, answers: &[(usize, bool)]) -> HouseholdAccess {
        DeviceLogRules::decide_access(&self.log(), &self.answers(answers))
    }

    pub fn answers(&self, answers: &[(usize, bool)]) -> RemovalDecisions {
        let decisions = answers.iter().map(|(at, counts)| (self.id(*at), *counts));
        RemovalDecisions {
            decisions: decisions.collect(),
        }
    }

    fn number_of(&self, entry_id: EntryId) -> usize {
        let mut entries = self.entries.iter();
        entries
            .position(|entry| entry.entry_id == entry_id)
            .expect("every parent was written")
    }
}

pub fn state_of(access: &HouseholdAccess, device: u8) -> Option<DeviceState> {
    let mut devices = access.devices.iter();
    devices
        .find(|access| access.device_id == device_id(device))
        .map(|access| access.state)
}

/// Repeatable random numbers (SplitMix64).
#[derive(Debug)]
pub struct Dice(pub u64);

impl Dice {
    pub fn roll(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((value ^ (value >> 31)) % sides as u64) as usize
    }

    pub fn is_true(&mut self) -> bool {
        self.roll(2) == 0
    }

    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for at in (1..items.len()).rev() {
            items.swap(at, self.roll(at + 1));
        }
    }
}
