//! Decides from the device log who belongs to the household.
//!
//! An entry is *admissible* if its author was active in the state its parents
//! describe. That state is always smaller than the whole, so there is no
//! circle. A removal is *disputed* if another one, written without knowing it,
//! takes away the ground its author stands on. Then only the person can tell
//! who is right. New entries alone never make a device active again.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::{
    device_log::{
        DeviceAccess, DeviceLog, DeviceState, DisputedRemoval, EntryId, HouseholdAccess, LogChange,
        LogEntry, Ownership, RemovalDecisions, ValidSheet,
    },
    device_log_order::DeviceLogOrder,
    household::{DeviceId, DevicePublicKeys, DeviceRemoval, MemberId, SheetJoin},
    log_identifiers::LogIdentifiers,
};

/// The change is not possible right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unavailable;

#[derive(Debug)]
pub struct DeviceLogRules;

impl DeviceLogRules {
    /// Works out everything from the beginning, so that the order in which
    /// entries arrived never matters.
    pub fn decide_access(log: &DeviceLog, decisions: &RemovalDecisions) -> HouseholdAccess {
        let history = History::read(log, decisions);
        let all = Entries::all(history.entries.len());
        let state = history.evaluate(&all);
        HouseholdAccess {
            devices: history.list_devices(&state),
            valid_sheet: history.find_valid_sheet(&all, &state),
            disputed: history.list_disputed(&state),
            blocked_by: history
                .entries
                .iter()
                .filter(|entry| entry.is_blocking)
                .filter(|entry| state.of(entry.author) != Some(DeviceState::Removed))
                .map(|entry| history.device_ids[entry.author])
                .collect(),
        }
    }

    /// Whether this device may write the change now. A suspended device may
    /// still remove others: a stolen one must not get time from a dispute.
    pub fn check_change(
        access: &HouseholdAccess,
        this_device: DeviceId,
        change: &LogChange,
    ) -> Result<(), Unavailable> {
        let state_of = |device_id| {
            let mut devices = access.devices.iter();
            devices
                .find(|device| device.device_id == device_id)
                .map(|device| device.state)
        };
        let own_state = state_of(this_device);
        let is_active = own_state == Some(DeviceState::Active);
        let is_possible = match change {
            LogChange::Founded { .. } | LogChange::Unknown { .. } => false,
            LogChange::EntriesCombined => true,
            LogChange::SheetReplaced(_) => is_active,
            LogChange::DeviceAdded {
                public_keys,
                ownership,
                ..
            } => {
                let is_new = state_of(LogIdentifiers::device_id(&public_keys.endpoint)).is_none();
                let is_let_in = match ownership {
                    Ownership::OwnDevice | Ownership::NewPerson => true,
                    Ownership::WithSheet(sheet_id) => access
                        .valid_sheet
                        .is_some_and(|valid| valid.sheet.sheet_id == *sheet_id),
                };
                is_active && is_new && is_let_in
            }
            LogChange::DevicesRemoved { device_ids } => {
                let may_write = is_active || own_state == Some(DeviceState::Suspended);
                let is_there = |device_id: &DeviceId| {
                    *device_id != this_device
                        && matches!(
                            state_of(*device_id),
                            Some(DeviceState::Active | DeviceState::Suspended)
                        )
                };
                may_write && !device_ids.is_empty() && device_ids.iter().all(is_there)
            }
        };
        if is_possible {
            Ok(())
        } else {
            Err(Unavailable)
        }
    }
}

/// A set of entries, by their position in [`History`]. It grows as needed, so
/// two equal sets may differ in length.
#[derive(Debug, Clone, Default)]
struct Entries(Vec<u64>);

impl Entries {
    fn all(count: usize) -> Self {
        let mut entries = Self::default();
        (0..count).for_each(|index| entries.insert(index));
        entries
    }

    fn insert(&mut self, index: usize) {
        self.grow((index + 1).div_ceil(64));
        self.0[index / 64] |= 1 << (index % 64);
    }

    fn contains(&self, index: usize) -> bool {
        self.word(index / 64) & (1 << (index % 64)) != 0
    }

    fn extend(&mut self, other: &Self) {
        self.grow(other.0.len());
        for (word, more) in self.0.iter_mut().zip(&other.0) {
            *word |= more;
        }
    }

    fn remove(&mut self, other: &Self) {
        for (word, less) in self.0.iter_mut().zip(&other.0) {
            *word &= !less;
        }
    }

    fn len(&self) -> u32 {
        self.0.iter().map(|word| word.count_ones()).sum()
    }

    fn is_empty(&self) -> bool {
        self.has_none_outside([])
    }

    /// Whether each of these entries is in one of the other sets.
    fn has_none_outside<const N: usize>(&self, others: [&Self; N]) -> bool {
        self.0.iter().enumerate().all(|(at, word)| {
            let covered = others.iter().fold(0, |all, set| all | set.word(at));
            word & !covered == 0
        })
    }

    fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.0.len() * 64).filter(|index| self.contains(*index))
    }

    fn word(&self, at: usize) -> u64 {
        self.0.get(at).copied().unwrap_or(0)
    }

    fn grow(&mut self, words: usize) {
        self.0.resize(words.max(self.0.len()), 0);
    }
}

/// An entry with everything that follows from its parents alone.
#[derive(Debug)]
struct Entry<'a> {
    entry_id: EntryId,
    entry: &'a LogEntry,
    /// The position of the device that wrote it.
    author: usize,
    /// Everything the author knew.
    before: Entries,
    /// The entry itself and everything read so far whose author knew it.
    from_here: Entries,
    is_admissible: bool,
    /// The devices a removal names, as far as the author knew them.
    removed: Vec<usize>,
    /// The author was suspended. Such a removal is always disputed.
    is_by_suspended: bool,
    /// The device an entry adds, and whose it is.
    added: Option<(usize, MemberId)>,
    /// A newer app wrote something about access, rightfully as far as we know.
    is_blocking: bool,
}

/// The log in an order in which parents come first.
#[derive(Debug)]
struct History<'a> {
    entries: Vec<Entry<'a>>,
    device_ids: Vec<DeviceId>,
    decisions: &'a RemovalDecisions,
}

/// The household as a set of entries describes it. Devices are given by their
/// position in [`History`].
#[derive(Debug)]
struct State {
    /// `None` for a device that was not added there.
    devices: Vec<Option<DeviceState>>,
    /// The entries that add a device, the first one first.
    added_by: Vec<Vec<usize>>,
    /// The removals that name a device, disregarding those that do not count.
    removed_by: Vec<Entries>,
    /// Entries that add a device but do not count.
    void: Entries,
    disputed: Vec<usize>,
}

impl State {
    fn of(&self, device: usize) -> Option<DeviceState> {
        self.devices[device]
    }
}

impl<'a> History<'a> {
    fn read(log: &'a DeviceLog, decisions: &'a RemovalDecisions) -> Self {
        let mut history = Self {
            entries: Vec::with_capacity(log.entries.len()),
            device_ids: Vec::new(),
            decisions,
        };
        let mut devices: HashMap<DeviceId, usize> = HashMap::new();
        let order = DeviceLogOrder::sort(log);
        let positions: HashMap<EntryId, usize> =
            order.iter().enumerate().map(|(at, id)| (*id, at)).collect();
        for entry_id in &order {
            let entry = &log.entries[entry_id].entry;
            let mut before = Entries::default();
            for parent in &entry.parents {
                let parent = positions[parent];
                before.extend(&history.entries[parent].before);
                before.insert(parent);
            }
            let mut position_of = |device_id| {
                *devices.entry(device_id).or_insert_with(|| {
                    history.device_ids.push(device_id);
                    history.device_ids.len() - 1
                })
            };
            let author = position_of(LogIdentifiers::device_id(&entry.author));
            let added = match &entry.change {
                LogChange::Founded { public_keys, .. }
                | LogChange::DeviceAdded { public_keys, .. } => Some(position_of(
                    LogIdentifiers::device_id(&public_keys.endpoint),
                )),
                _ => None,
            };
            let named = match &entry.change {
                LogChange::DevicesRemoved { device_ids } => {
                    device_ids.iter().map(|id| position_of(*id)).collect()
                }
                _ => Vec::new(),
            };
            let entry = Entry {
                entry_id: *entry_id,
                entry,
                author,
                before,
                from_here: Entries::default(),
                is_admissible: false,
                removed: Vec::new(),
                is_by_suspended: false,
                added: None,
                is_blocking: false,
            };
            let entry = history.judge(entry, added, named);
            history.append(entry);
        }
        history
    }

    fn append(&mut self, entry: Entry<'a>) {
        let index = self.entries.len();
        for known in entry.before.iter() {
            self.entries[known].from_here.insert(index);
        }
        self.entries.push(entry);
        self.entries[index].from_here.insert(index);
    }

    /// Looks at what the author knew and may do.
    fn judge(&self, mut entry: Entry<'a>, added: Option<usize>, named: Vec<usize>) -> Entry<'a> {
        if let LogChange::EntriesCombined = entry.entry.change {
            return entry;
        }
        let state = self.evaluate(&entry.before);
        let author = state.of(entry.author);
        let is_active = author == Some(DeviceState::Active);
        let may_remove = is_active || author == Some(DeviceState::Suspended);
        match &entry.entry.change {
            LogChange::Founded { public_keys, .. } => {
                entry.is_admissible = true;
                let member_id = LogIdentifiers::member_id(&public_keys.endpoint);
                entry.added = added.map(|device| (device, member_id));
            }
            LogChange::DeviceAdded {
                public_keys,
                ownership,
                ..
            } => {
                let new_member = LogIdentifiers::member_id(&public_keys.endpoint);
                let member_id = match ownership {
                    Ownership::OwnDevice => self.find_member(entry.author, &state),
                    Ownership::NewPerson => Some(new_member),
                    Ownership::WithSheet(sheet_id) => self
                        .find_valid_sheet(&entry.before, &state)
                        .filter(|valid| valid.sheet.sheet_id == *sheet_id)
                        .map(|_| new_member),
                };
                entry.added = added.zip(member_id);
                entry.is_admissible = is_active && entry.added.is_some();
            }
            LogChange::DevicesRemoved { .. } => {
                entry.removed = named
                    .into_iter()
                    .filter(|device| *device != entry.author && state.of(*device).is_some())
                    .collect();
                entry.is_admissible = may_remove && !entry.removed.is_empty();
                entry.is_by_suspended = !is_active;
            }
            LogChange::SheetReplaced(_) => entry.is_admissible = is_active,
            LogChange::Unknown { .. } => {
                entry.is_blocking = entry.entry.affects_access && may_remove;
            }
            LogChange::EntriesCombined => {}
        }
        entry
    }

    /// The state after exactly these entries.
    fn evaluate(&self, known: &Entries) -> State {
        let mut state = State {
            devices: vec![None; self.device_ids.len()],
            added_by: vec![Vec::new(); self.device_ids.len()],
            removed_by: vec![Entries::default(); self.device_ids.len()],
            void: Entries::default(),
            disputed: Vec::new(),
        };
        let mut removals = Vec::new();
        for (index, entry) in self.entries.iter().enumerate() {
            if !entry.is_admissible || !known.contains(index) {
                continue;
            }
            if let Some((device, _)) = entry.added {
                state.added_by[device].push(index);
            }
            if !entry.removed.is_empty() {
                removals.push(index);
                for device in &entry.removed {
                    state.removed_by[*device].insert(index);
                }
            }
        }
        // The same for every removal of a device, so it is worked out once.
        let mut against: HashMap<usize, Entries> = HashMap::new();
        for removal in removals {
            let entry = &self.entries[removal];
            let find = || self.find_removals_against(entry.author, &state);
            let others = against.entry(entry.author).or_insert_with(find);
            // Whatever neither knew the other was written in parallel.
            let known = [&entry.before, &entry.from_here];
            if entry.is_by_suspended || !others.has_none_outside(known) {
                state.disputed.push(removal);
            }
        }
        let decision = |removal: usize| {
            let entry_id = &self.entries[removal].entry_id;
            self.decisions.decisions.get(entry_id).copied()
        };
        let mut rejected = Entries::default();
        let mut open = Entries::default();
        for removal in &state.disputed {
            match decision(*removal) {
                Some(true) => {}
                Some(false) => rejected.insert(*removal),
                None => open.insert(*removal),
            }
        }

        // Once with everything that is still open, and once without.
        for removals in &mut state.removed_by {
            removals.remove(&rejected);
        }
        let mut certain = state.removed_by.clone();
        for removals in &mut certain {
            removals.remove(&open);
        }
        state.void = self.find_void(&state.added_by, &state.removed_by);
        let void_for_certain = self.find_void(&state.added_by, &certain);
        for (device, added_by) in state.added_by.iter().enumerate() {
            if added_by.is_empty() {
                continue;
            }
            let counts = |void: &Entries, removals: &Entries| {
                removals.is_empty() && added_by.iter().any(|entry| !void.contains(*entry))
            };
            let is_in = counts(&state.void, &state.removed_by[device]);
            let is_in_for_certain = counts(&void_for_certain, &certain[device]);
            state.devices[device] = Some(if is_in && !self.is_contradictory(added_by) {
                DeviceState::Active
            } else if is_in_for_certain {
                DeviceState::Suspended
            } else {
                DeviceState::Removed
            });
        }
        // Whoever takes part in an open dispute waits for its end.
        for removal in open.iter() {
            let author = &mut state.devices[self.entries[removal].author];
            if *author == Some(DeviceState::Active) {
                *author = Some(DeviceState::Suspended);
            }
        }
        state
    }

    /// The removals that take away the ground a device stands on: those that
    /// name it, and those that name a device through which it came in without
    /// knowing that. A removal is disputed if one of these was written against
    /// its author and neither knew the other.
    fn find_removals_against(&self, device: usize, state: &State) -> Entries {
        let mut against = state.removed_by[device].clone();
        let mut open = vec![device];
        let mut seen = BTreeSet::new();
        while let Some(device) = open.pop() {
            if !seen.insert(device) {
                continue;
            }
            for added in &state.added_by[device] {
                let addition = &self.entries[*added];
                let mut removals = state.removed_by[addition.author].clone();
                removals.remove(&addition.from_here);
                against.extend(&removals);
                open.push(addition.author);
            }
        }
        against
    }

    /// Additions that do not count.
    fn find_void(&self, added_by: &[Vec<usize>], removed_by: &[Entries]) -> Entries {
        let mut void = Entries::default();
        // In the order of the log, so that what an entry rests on comes first.
        let additions: BTreeSet<usize> = added_by.iter().flatten().copied().collect();
        for added in additions {
            if self.is_void(added, added_by, removed_by, &void) {
                void.insert(added);
            }
        }
        void
    }

    /// An addition or a new sheet does not count if a removal of its author did
    /// not know it, or if no addition of its author counts that the author knew
    /// then. A later one does not help: otherwise two devices could keep each
    /// other in.
    fn is_void(
        &self,
        index: usize,
        added_by: &[Vec<usize>],
        removed_by: &[Entries],
        void: &Entries,
    ) -> bool {
        let entry = &self.entries[index];
        if let LogChange::Founded { .. } = entry.entry.change {
            return false;
        }
        let is_ground = |added: &usize| entry.before.contains(*added) && !void.contains(*added);
        !removed_by[entry.author].has_none_outside([&entry.from_here])
            || !added_by[entry.author].iter().any(is_ground)
    }

    /// The device agreed to belong to different people, or with different keys.
    /// Additions that do not count matter too: otherwise a removal could make
    /// the device active again.
    fn is_contradictory(&self, added_by: &[usize]) -> bool {
        let agreed = |entry: &usize| {
            let entry = &self.entries[*entry];
            let member_id = entry.added.map(|(_, member_id)| member_id);
            (member_id, public_keys_in(entry.entry))
        };
        let first = added_by.first().map(agreed);
        added_by.iter().any(|entry| Some(agreed(entry)) != first)
    }

    fn find_member(&self, device: usize, state: &State) -> Option<MemberId> {
        let entry = &self.entries[self.find_addition(device, state)?];
        entry.added.map(|(_, member_id)| member_id)
    }

    /// The first addition that counts, or the first one if none does.
    fn find_addition(&self, device: usize, state: &State) -> Option<usize> {
        let added_by = &state.added_by[device];
        let counting = added_by.iter().find(|entry| !state.void.contains(**entry));
        counting.or(added_by.first()).copied()
    }

    /// The counting sheet whose author knew the most, or none if that device
    /// is no longer active.
    fn find_valid_sheet(&self, known: &Entries, state: &State) -> Option<ValidSheet> {
        let (entry, sheet) = self
            .entries
            .iter()
            .enumerate()
            .filter(|(index, entry)| entry.is_admissible && known.contains(*index))
            .filter_map(|(index, entry)| match entry.entry.change {
                LogChange::SheetReplaced(sheet) => Some((index, entry, sheet)),
                _ => None,
            })
            .filter(|(index, ..)| {
                !self.is_void(*index, &state.added_by, &state.removed_by, &state.void)
            })
            .map(|(_, entry, sheet)| (entry, sheet))
            .min_by_key(|(entry, _)| (std::cmp::Reverse(entry.before.len()), entry.entry_id))?;
        (state.of(entry.author) == Some(DeviceState::Active)).then_some(ValidSheet {
            sheet,
            created_by: self.device_ids[entry.author],
            created_at: entry.entry.written_at,
        })
    }

    fn list_devices(&self, state: &State) -> Vec<DeviceAccess> {
        let devices: BTreeMap<DeviceId, DeviceAccess> = self
            .device_ids
            .iter()
            .enumerate()
            .filter_map(|(device, device_id)| {
                let entry = &self.entries[self.find_addition(device, state)?];
                let (name, public_keys, added_by) = match &entry.entry.change {
                    LogChange::Founded {
                        device_name,
                        public_keys,
                        ..
                    } => (device_name, public_keys, None),
                    LogChange::DeviceAdded {
                        device_name,
                        public_keys,
                        ..
                    } => (
                        device_name,
                        public_keys,
                        Some(self.device_ids[entry.author]),
                    ),
                    _ => return None,
                };
                let added_at = entry.entry.written_at;
                let state_now = state.of(device)?;
                let access = DeviceAccess {
                    device_id: *device_id,
                    member_id: entry.added?.1,
                    name: name.clone(),
                    public_keys: *public_keys,
                    added_by,
                    added_at,
                    joined_with_sheet: match entry.entry.change {
                        LogChange::DeviceAdded {
                            ownership: Ownership::WithSheet(sheet_id),
                            ..
                        } => Some(SheetJoin {
                            sheet_id,
                            joined_at: added_at,
                        }),
                        _ => None,
                    },
                    state: state_now,
                    removal: (state_now == DeviceState::Removed)
                        .then(|| self.find_removal(device, state))
                        .flatten(),
                };
                Some((*device_id, access))
            })
            .collect();
        devices.into_values().collect()
    }

    /// The first removal that names the device, or else one that took away the
    /// ground on which it was added.
    fn find_removal(&self, device: usize, state: &State) -> Option<DeviceRemoval> {
        // Each device with the addition it wrote on the way to the first one.
        let mut open = vec![(device, None)];
        let mut seen = BTreeSet::new();
        while let Some((device, added)) = open.pop() {
            if !seen.insert(device) {
                continue;
            }
            let takes_ground = |removal: &usize| {
                added.is_none_or(|added| !self.entries[*removal].before.contains(added))
            };
            if let Some(removal) = state.removed_by[device].iter().find(takes_ground) {
                let entry = &self.entries[removal];
                return Some(DeviceRemoval {
                    removed_at: entry.entry.written_at,
                    removed_by: self.find_member(entry.author, state)?,
                });
            }
            let added_by = state.added_by[device].iter();
            open.extend(added_by.map(|added| (self.entries[*added].author, Some(*added))));
        }
        None
    }

    fn list_disputed(&self, state: &State) -> Vec<DisputedRemoval> {
        let disputed = state.disputed.iter().map(|removal| {
            let entry = &self.entries[*removal];
            let removed = entry.removed.iter();
            DisputedRemoval {
                entry_id: entry.entry_id,
                removed_devices: removed.map(|device| self.device_ids[*device]).collect(),
                removed_by_device: self.device_ids[entry.author],
                counts: self.decisions.decisions.get(&entry.entry_id).copied(),
            }
        });
        disputed.collect()
    }
}

fn public_keys_in(entry: &LogEntry) -> Option<&DevicePublicKeys> {
    match &entry.change {
        LogChange::Founded { public_keys, .. } | LogChange::DeviceAdded { public_keys, .. } => {
            Some(public_keys)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_log::LogSheet;
    use crate::household::Timestamp;
    use crate::log_test_data::{
        Dice, TestLog, adding, device_id, endpoint, founding, removing, sheet, state_of,
    };

    const ACTIVE: Option<DeviceState> = Some(DeviceState::Active);
    const SUSPENDED: Option<DeviceState> = Some(DeviceState::Suspended);
    const REMOVED: Option<DeviceState> = Some(DeviceState::Removed);

    fn states(access: &HouseholdAccess, count: u8) -> Vec<Option<DeviceState>> {
        (0..count).map(|device| state_of(access, device)).collect()
    }

    fn valid_sheet(access: &HouseholdAccess) -> Option<LogSheet> {
        access.valid_sheet.map(|valid| valid.sheet)
    }

    #[test]
    fn hidden_devices_cannot_keep_each_other_in() {
        // Device 1 is stolen and removed. It hid that it had added device 2,
        // which added device 3, which added device 2 once more.
        let mut log = TestLog::with_devices(2);
        let one = log.write(1, &[1], adding(2, Ownership::OwnDevice));
        let two = log.write(2, &[one], adding(3, Ownership::OwnDevice));
        log.write(3, &[two], adding(2, Ownership::OwnDevice));
        log.write(0, &[1], removing(&[1]));
        assert_eq!(
            states(&log.access(), 4),
            [ACTIVE, REMOVED, REMOVED, REMOVED]
        );
    }

    #[test]
    fn founder_and_added_devices_are_active() {
        let mut log = TestLog::with_devices(2);
        log.write(1, &[1], adding(2, Ownership::OwnDevice));
        let access = log.access();
        assert_eq!(states(&access, 3), [ACTIVE; 3]);
        let find = |device| {
            let mut devices = access.devices.iter();
            devices
                .find(|access| access.device_id == device_id(device))
                .expect("it was added")
        };
        let member = |device| LogIdentifiers::member_id(&endpoint(device));
        assert_eq!(find(0).member_id, member(0));
        assert_eq!(find(0).added_by, None);
        assert_eq!(find(1).member_id, member(1));
        assert_eq!(find(1).added_by, Some(device_id(0)));
        // It belongs to the person of the device that added it.
        assert_eq!(find(2).member_id, member(1));
        assert_eq!(find(2).added_by, Some(device_id(1)));
        assert_eq!(find(2).name, "Device 2");
        assert_eq!(find(2).public_keys.endpoint, endpoint(2));
        assert!(access.devices.is_sorted_by_key(|device| device.device_id));
        assert!(access.disputed.is_empty());
        assert!(access.blocked_by.is_empty());
        assert_eq!(access.valid_sheet, None);
    }

    #[test]
    fn devices_come_with_when_and_how_they_joined_and_left() {
        let mut log = TestLog::with_devices(3);
        let made = log.write(0, &[2], LogChange::SheetReplaced(sheet(1)));
        let added = log.write(
            1,
            &[made],
            adding(3, Ownership::WithSheet(sheet(1).sheet_id)),
        );
        let own = log.write(3, &[added], adding(4, Ownership::OwnDevice));
        let first = log.write(2, &[own], removing(&[0]));
        // Does not know what the device 3 added.
        let second = log.write(1, &[added], removing(&[3]));
        log.write(1, &[first, second], removing(&[3]));
        let access = log.access();
        let find = |device| {
            let mut devices = access.devices.iter();
            devices
                .find(|found| found.device_id == device_id(device))
                .unwrap()
        };
        let time = |at: usize| Timestamp {
            unix_millis: at as i64,
        };
        let removal = |at: usize, author: u8| {
            Some(DeviceRemoval {
                removed_at: time(at),
                removed_by: LogIdentifiers::member_id(&endpoint(author)),
            })
        };
        assert_eq!(find(0).added_at, time(0));
        assert_eq!(find(1).removal, None);
        assert_eq!(find(1).joined_with_sheet, None);
        assert_eq!(
            find(3).joined_with_sheet,
            Some(SheetJoin {
                sheet_id: sheet(1).sheet_id,
                joined_at: time(added),
            })
        );
        assert_eq!(find(4).added_at, time(own));
        assert_eq!(find(4).joined_with_sheet, None);
        assert_eq!(find(0).removal, removal(first, 2));
        assert_eq!(find(3).removal, removal(second, 1));
        assert_eq!(find(4).state, DeviceState::Removed, "nobody knew it");
        assert_eq!(find(4).removal, removal(second, 1));
    }

    #[test]
    fn a_device_that_waits_for_an_answer_has_no_removal() {
        let mut log = TestLog::with_devices(3);
        log.write(1, &[2], removing(&[2]));
        log.write(2, &[2], removing(&[1]));
        let access = log.access();
        assert!(access.devices.iter().all(|device| device.removal.is_none()));
    }

    #[test]
    fn a_removal_that_knew_the_addition_is_not_why_a_device_left() {
        let mut log = TestLog::with_devices(3);
        let added = log.write(1, &[2], adding(3, Ownership::NewPerson));
        let known = log.write(2, &[added], removing(&[1]));
        log.write(0, &[known], removing(&[1]));
        let hiding = log.write(0, &[2], removing(&[1]));
        let access = log.access();
        let device = access.devices.iter();
        let left = device
            .clone()
            .find(|d| d.device_id == device_id(3))
            .unwrap();
        assert_eq!(left.state, DeviceState::Removed);
        let removed_at = left.removal.unwrap().removed_at.unix_millis;
        assert_eq!(removed_at, hiding as i64);
    }

    #[test]
    fn removed_device_stays_removed_and_can_do_nothing() {
        let mut log = TestLog::with_devices(3);
        let removal = log.write(0, &[2], removing(&[1]));
        // It knows of its removal and writes on.
        let added = log.write(1, &[removal], adding(3, Ownership::OwnDevice));
        log.write(1, &[added], removing(&[0]));
        // Nor does adding it again help.
        log.write(2, &[removal], adding(1, Ownership::NewPerson));
        let access = log.access();
        assert_eq!(states(&access, 4), [ACTIVE, REMOVED, ACTIVE, None]);
        assert!(access.disputed.is_empty());
    }

    #[test]
    fn what_a_removed_device_did_before_stays() {
        let mut log = TestLog::with_devices(2);
        let known = log.write(1, &[1], adding(2, Ownership::NewPerson));
        log.write(0, &[known], removing(&[1]));
        // Written at the same time as the removal.
        let hidden = log.write(1, &[known], adding(3, Ownership::NewPerson));
        let below = log.write(3, &[hidden], adding(4, Ownership::NewPerson));
        log.write(3, &[below], removing(&[2]));
        let access = log.access();
        // A removal lasts, even if its author drops out.
        assert_eq!(
            states(&access, 5),
            [ACTIVE, REMOVED, SUSPENDED, REMOVED, REMOVED]
        );
        assert_eq!(access.disputed.len(), 1);
    }

    #[test]
    fn strangers_and_unknown_targets_change_nothing() {
        let mut log = TestLog::with_devices(2);
        log.write(7, &[1], adding(8, Ownership::OwnDevice));
        log.write(7, &[1], removing(&[0]));
        log.write(7, &[1], LogChange::SheetReplaced(sheet(1)));
        // Neither itself nor a device that joins later.
        log.write(1, &[1], removing(&[1]));
        log.write(1, &[1], removing(&[2]));
        log.write(0, &[1], adding(2, Ownership::NewPerson));
        let access = log.access();
        assert_eq!(states(&access, 3), [ACTIVE; 3]);
        assert_eq!(access.devices.len(), 3);
        assert_eq!(access.valid_sheet, None);
    }

    #[test]
    fn mutual_removal_waits_for_the_person() {
        let mut log = TestLog::with_devices(4);
        let one = log.write(1, &[3], removing(&[2]));
        let two = log.write(2, &[3], removing(&[1]));
        let access = log.access();
        assert_eq!(states(&access, 4), [ACTIVE, SUSPENDED, SUSPENDED, ACTIVE]);
        let find = |at| {
            let mut disputed = access.disputed.iter();
            disputed
                .find(|removal| removal.entry_id == log.id(at))
                .cloned()
        };
        assert_eq!(access.disputed.len(), 2);
        assert_eq!(
            find(one),
            Some(DisputedRemoval {
                entry_id: log.id(one),
                removed_devices: vec![device_id(2)],
                removed_by_device: device_id(1),
                counts: None,
            })
        );
        assert!(find(two).is_some());

        let decided = |one_counts, two_counts| {
            let access = log.access_with(&[(one, one_counts), (two, two_counts)]);
            assert_eq!(access.disputed.len(), 2);
            assert!(
                access
                    .disputed
                    .iter()
                    .all(|removal| removal.counts.is_some())
            );
            [state_of(&access, 1), state_of(&access, 2)]
        };
        assert_eq!(decided(true, false), [ACTIVE, REMOVED]);
        assert_eq!(decided(false, true), [REMOVED, ACTIVE]);
        assert_eq!(decided(true, true), [REMOVED, REMOVED]);
        assert_eq!(decided(false, false), [ACTIVE, ACTIVE]);
        // Half an answer: the other removal is still open.
        let half = log.access_with(&[(one, true)]);
        assert_eq!(states(&half, 4), [ACTIVE, SUSPENDED, REMOVED, ACTIVE]);
    }

    #[test]
    fn answer_about_an_undisputed_removal_is_ignored() {
        let mut log = TestLog::with_devices(3);
        let removal = log.write(0, &[2], removing(&[1]));
        let access = log.access_with(&[(removal, false)]);
        assert_eq!(states(&access, 3), [ACTIVE, REMOVED, ACTIVE]);
    }

    #[test]
    fn removals_in_a_ring_are_all_disputed() {
        let mut log = TestLog::with_devices(4);
        for (author, target) in [(1, 2), (2, 3), (3, 1)] {
            log.write(author, &[3], removing(&[target]));
        }
        let access = log.access();
        assert_eq!(
            states(&access, 4),
            [ACTIVE, SUSPENDED, SUSPENDED, SUSPENDED]
        );
        assert_eq!(access.disputed.len(), 3);
    }

    #[test]
    fn one_sided_dispute_suspends_both() {
        // Device 1 removes device 2 while device 0 removes device 1.
        let mut log = TestLog::with_devices(4);
        let one = log.write(1, &[3], removing(&[2]));
        log.write(0, &[3], removing(&[1]));
        let access = log.access();
        assert_eq!(states(&access, 4), [ACTIVE, REMOVED, SUSPENDED, ACTIVE]);
        let disputed: Vec<EntryId> = access.disputed.iter().map(|one| one.entry_id).collect();
        assert_eq!(disputed, [log.id(one)]);
    }

    #[test]
    fn removal_that_knows_the_other_is_not_disputed() {
        let mut log = TestLog::with_devices(3);
        let one = log.write(1, &[2], removing(&[2]));
        log.write(0, &[one], removing(&[1]));
        let access = log.access();
        assert_eq!(states(&access, 3), [ACTIVE, REMOVED, REMOVED]);
        assert!(access.disputed.is_empty());
    }

    #[test]
    fn removal_of_the_inviter_never_brings_a_device_back() {
        // Device 3 removed device 2. Then the removal of the device arrives
        // that had added device 3, written without knowing about that.
        let mut log = TestLog::with_devices(4);
        let removal = log.write(3, &[3], removing(&[2]));
        assert_eq!(state_of(&log.access(), 2), REMOVED);
        log.write(1, &[2], removing(&[0]));
        let access = log.access();
        assert_eq!(state_of(&access, 2), SUSPENDED);
        let access = log.access_with(&[(removal, true)]);
        assert_eq!(state_of(&access, 2), REMOVED);
    }

    #[test]
    fn removal_that_knew_the_addition_leaves_no_dispute() {
        let mut log = TestLog::with_devices(4);
        log.write(3, &[3], removing(&[2]));
        log.write(1, &[3], removing(&[0]));
        assert!(log.access().disputed.is_empty());
    }

    #[test]
    fn answers_decide_what_the_loser_wrote_later() {
        let mut log = TestLog::with_devices(4);
        let last = log.write(0, &[3], adding(4, Ownership::NewPerson));
        let one = log.write(1, &[last], removing(&[2]));
        let two = log.write(2, &[last], removing(&[1]));
        let three = log.write(1, &[one, two], removing(&[3]));
        let access = log.access();
        assert_eq!(state_of(&access, 3), SUSPENDED);
        // The later one stays disputed as well: its author was suspended.
        assert_eq!(access.disputed.len(), 3);
        let access = log.access_with(&[(one, true), (two, false), (three, true)]);
        assert_eq!(
            states(&access, 5),
            [ACTIVE, ACTIVE, REMOVED, REMOVED, ACTIVE]
        );
    }

    #[test]
    fn suspended_device_can_remove_but_not_add() {
        let mut log = TestLog::with_devices(5);
        let one = log.write(1, &[4], removing(&[2]));
        let two = log.write(2, &[4], removing(&[1]));
        log.write(1, &[one, two], adding(5, Ownership::OwnDevice));
        log.write(1, &[one, two], LogChange::SheetReplaced(sheet(1)));
        assert_eq!(state_of(&log.access(), 5), None);
        assert_eq!(log.access().valid_sheet, None);
        // Once the person agrees with the device, it was never suspended.
        let access = log.access_with(&[(one, true), (two, false)]);
        assert_eq!(state_of(&access, 5), ACTIVE);
        assert_eq!(valid_sheet(&access), Some(sheet(1)));
    }

    #[test]
    fn two_equal_additions_are_one() {
        let mut log = TestLog::with_devices(3);
        log.write(1, &[2], adding(3, Ownership::NewPerson));
        log.write(2, &[2], adding(3, Ownership::NewPerson));
        assert_eq!(state_of(&log.access(), 3), ACTIVE);
        // One of them is enough.
        log.write(0, &[2], removing(&[1]));
        let access = log.access();
        assert_eq!(state_of(&access, 3), ACTIVE);
        let device = access
            .devices
            .iter()
            .find(|device| device.device_id == device_id(3));
        assert_eq!(
            device.and_then(|device| device.added_by),
            Some(device_id(2))
        );
        log.write(0, &[2], removing(&[2]));
        assert_eq!(state_of(&log.access(), 3), REMOVED);
    }

    #[test]
    fn contradicting_additions_suspend_for_good() {
        let mut log = TestLog::with_devices(3);
        log.write(1, &[2], adding(3, Ownership::NewPerson));
        log.write(2, &[2], adding(3, Ownership::OwnDevice));
        assert_eq!(state_of(&log.access(), 3), SUSPENDED);
        // One addition drops out. That must not make the device active.
        log.write(0, &[2], removing(&[1]));
        assert_eq!(state_of(&log.access(), 3), SUSPENDED);

        let mut log = TestLog::with_devices(3);
        log.write(1, &[2], adding(3, Ownership::NewPerson));
        let mut other_key = adding(3, Ownership::NewPerson);
        if let LogChange::DeviceAdded { public_keys, .. } = &mut other_key {
            public_keys.sealing = [0; 32];
        }
        log.write(2, &[2], other_key);
        assert_eq!(state_of(&log.access(), 3), SUSPENDED);
    }

    #[test]
    fn adding_a_device_again_does_not_revive_what_it_added() {
        let mut log = TestLog::with_devices(3);
        let one = log.write(1, &[2], adding(3, Ownership::NewPerson));
        log.write(3, &[one], adding(4, Ownership::OwnDevice));
        log.write(0, &[2], removing(&[1]));
        assert_eq!(state_of(&log.access(), 4), REMOVED);
        log.write(2, &[2], adding(3, Ownership::NewPerson));
        let access = log.access();
        assert_eq!(state_of(&access, 3), ACTIVE);
        assert_eq!(state_of(&access, 4), REMOVED);
    }

    #[test]
    fn sheet_with_the_longest_history_is_valid() {
        let mut log = TestLog::with_devices(3);
        let first = log.write(1, &[2], LogChange::SheetReplaced(sheet(1)));
        assert_eq!(valid_sheet(&log.access()), Some(sheet(1)));
        log.write(1, &[first], LogChange::SheetReplaced(sheet(2)));
        log.write(2, &[2], LogChange::SheetReplaced(sheet(3)));
        assert_eq!(valid_sheet(&log.access()), Some(sheet(2)));
    }

    #[test]
    fn smaller_name_wins_between_equal_sheets() {
        let mut log = TestLog::with_devices(3);
        let one = log.write(1, &[2], LogChange::SheetReplaced(sheet(1)));
        let two = log.write(2, &[2], LogChange::SheetReplaced(sheet(2)));
        let winner = if log.id(one) < log.id(two) { 1 } else { 2 };
        assert_eq!(valid_sheet(&log.access()), Some(sheet(winner)));
    }

    #[test]
    fn sheet_ends_with_its_creator() {
        let mut log = TestLog::with_devices(3);
        let old = log.write(0, &[2], LogChange::SheetReplaced(sheet(1)));
        let new = log.write(1, &[old], LogChange::SheetReplaced(sheet(2)));
        let mut removed = log.clone();
        removed.write(0, &[new], removing(&[1]));
        assert_eq!(removed.access().valid_sheet, None);
        // The removal did not know the sheet, so the old one is still valid.
        let mut hidden = log.clone();
        hidden.write(0, &[old], removing(&[1]));
        assert_eq!(valid_sheet(&hidden.access()), Some(sheet(1)));
        // Nor does a sheet let anybody in during a dispute about its creator.
        log.write(1, &[new], removing(&[2]));
        log.write(2, &[new], removing(&[1]));
        assert_eq!(state_of(&log.access(), 1), SUSPENDED);
        assert_eq!(log.access().valid_sheet, None);
    }

    #[test]
    fn sheet_lets_in_only_while_it_is_valid() {
        let with_sheet = |number| Ownership::WithSheet(sheet(number).sheet_id);
        let mut log = TestLog::with_devices(2);
        let old = log.write(0, &[1], LogChange::SheetReplaced(sheet(1)));
        let new = log.write(0, &[old], LogChange::SheetReplaced(sheet(2)));
        log.write(1, &[old], adding(2, with_sheet(1)));
        log.write(1, &[new], adding(3, with_sheet(1)));
        log.write(1, &[new], adding(4, with_sheet(2)));
        log.write(1, &[1], adding(5, with_sheet(1)));
        let access = log.access();
        let expected = [ACTIVE, ACTIVE, ACTIVE, None, ACTIVE, None];
        assert_eq!(states(&access, 6), expected);
        let member_id = LogIdentifiers::member_id(&endpoint(4));
        assert!(
            access
                .devices
                .iter()
                .any(|device| device.member_id == member_id)
        );
    }

    fn write_unknown(log: &mut TestLog, author: u8, parents: &[usize], affects_access: bool) {
        let at = log.write(author, parents, LogChange::EntriesCombined);
        let mut entry = log.entries.pop().expect("it was just written").entry;
        entry.change = LogChange::Unknown { kind: 99 };
        entry.affects_access = affects_access;
        assert_eq!(log.push(entry), at);
    }

    #[test]
    fn unknown_change_about_access_blocks_until_its_author_is_removed() {
        let mut log = TestLog::with_devices(3);
        write_unknown(&mut log, 1, &[2], false);
        assert!(log.access().blocked_by.is_empty());
        write_unknown(&mut log, 1, &[2], true);
        assert_eq!(log.access().blocked_by, BTreeSet::from([device_id(1)]));
        assert_eq!(states(&log.access(), 3), [ACTIVE; 3]);
        let removal = log.write(0, &[2], removing(&[1]));
        assert!(log.access().blocked_by.is_empty());
        write_unknown(&mut log, 1, &[removal], true);
        write_unknown(&mut log, 7, &[2], true);
        assert!(log.access().blocked_by.is_empty());
    }

    #[test]
    fn suspended_device_blocks_too() {
        let mut log = TestLog::with_devices(3);
        let one = log.write(1, &[2], removing(&[2]));
        let two = log.write(2, &[2], removing(&[1]));
        write_unknown(&mut log, 1, &[one, two], true);
        assert_eq!(log.access().blocked_by, BTreeSet::from([device_id(1)]));
    }

    #[test]
    fn possible_changes_are_allowed() {
        let mut log = TestLog::with_devices(4);
        let sheet_entry = log.write(0, &[3], LogChange::SheetReplaced(sheet(1)));
        let access = log.access();
        let check = |access: &HouseholdAccess, device, change| {
            DeviceLogRules::check_change(access, device_id(device), &change).is_ok()
        };
        assert!(check(&access, 0, removing(&[1, 2])));
        assert!(!check(&access, 0, removing(&[])));
        assert!(!check(&access, 0, removing(&[0, 1])));
        assert!(!check(&access, 0, removing(&[1, 9])));
        assert!(!check(&access, 9, removing(&[1])));
        assert!(check(&access, 1, adding(9, Ownership::OwnDevice)));
        assert!(check(&access, 1, adding(9, Ownership::NewPerson)));
        assert!(!check(&access, 1, adding(2, Ownership::OwnDevice)));
        assert!(!check(&access, 9, adding(8, Ownership::OwnDevice)));
        let with_sheet = |number| Ownership::WithSheet(sheet(number).sheet_id);
        assert!(check(&access, 1, adding(9, with_sheet(1))));
        assert!(!check(&access, 1, adding(9, with_sheet(2))));
        assert!(check(&access, 1, LogChange::SheetReplaced(sheet(2))));
        assert!(!check(&access, 9, LogChange::SheetReplaced(sheet(2))));
        assert!(check(&access, 1, LogChange::EntriesCombined));
        assert!(!check(&access, 0, founding(0)));
        assert!(!check(&access, 0, LogChange::Unknown { kind: 9 }));

        let one = log.write(1, &[sheet_entry], removing(&[2]));
        let two = log.write(2, &[sheet_entry], removing(&[1]));
        log.write(0, &[one, two], removing(&[3]));
        let access = log.access();
        assert!(check(&access, 1, removing(&[0])));
        assert!(check(&access, 0, removing(&[1])));
        assert!(!check(&access, 0, removing(&[3])));
        assert!(!check(&access, 3, removing(&[0])));
        assert!(!check(&access, 1, adding(9, Ownership::OwnDevice)));
        assert!(!check(&access, 1, LogChange::SheetReplaced(sheet(2))));
    }

    #[derive(Debug)]
    struct RandomHousehold {
        log: TestLog,
        /// The hostile device and everything it added.
        hostile: BTreeSet<u8>,
        /// The devices each entry adds, and the ones it removes.
        added: BTreeMap<usize, u8>,
        removed: BTreeMap<usize, Vec<u8>>,
    }

    const MOST_DEVICES: u8 = 7;

    /// Devices add and remove each other and hear of each other by chance. The
    /// honest ones follow [`DeviceLogRules::check_change`]. Device 1 may be
    /// hostile: it writes what it likes after any entries it picks.
    fn play(dice: &mut Dice, is_hostile: bool) -> RandomHousehold {
        let mut log = TestLog::with_devices(2);
        let mut hostile = BTreeSet::new();
        if is_hostile {
            hostile.insert(1);
        }
        let mut added = BTreeMap::from([(0, 0), (1, 1)]);
        let mut removed = BTreeMap::new();
        let mut known: BTreeMap<u8, BTreeSet<usize>> =
            [0, 1].map(|device| (device, BTreeSet::from([0, 1]))).into();
        for _ in 0..dice.roll(11) + 3 {
            let devices: Vec<u8> = known.keys().copied().collect();
            let author = devices[dice.roll(devices.len())];
            let is_author_hostile = hostile.contains(&author);
            let seen = if is_author_hostile {
                let picked: Vec<usize> =
                    (0..log.entries.len()).filter(|_| dice.is_true()).collect();
                log.close(picked.into_iter().chain([0]))
            } else {
                known[&author].clone()
            };
            let target = dice.roll(usize::from(MOST_DEVICES)) as u8;
            let change = match dice.roll(5) {
                0 | 1 => adding(target, Ownership::NewPerson),
                2 => LogChange::SheetReplaced(sheet(log.entries.len() as u8)),
                _ => removing(&[target]),
            };
            let access = DeviceLogRules::decide_access(
                &log.part(seen.iter().copied()),
                &RemovalDecisions::default(),
            );
            let is_allowed =
                DeviceLogRules::check_change(&access, device_id(author), &change).is_ok();
            if target != author && (is_author_hostile || is_allowed) {
                let heads = log.heads(&seen);
                let at = log.write(author, &heads, change.clone());
                match change {
                    LogChange::DeviceAdded { .. } => {
                        added.insert(at, target);
                        if is_author_hostile && !known.contains_key(&target) {
                            hostile.insert(target);
                        }
                        let knows = known.entry(target).or_default();
                        knows.extend(seen.iter().copied().chain([at]));
                    }
                    LogChange::DevicesRemoved { .. } => {
                        removed.insert(at, vec![target]);
                    }
                    _ => {}
                }
                if let Some(knows) = known.get_mut(&author) {
                    knows.insert(at);
                }
            }
            for knows in known.values_mut() {
                let heard: Vec<usize> = (0..log.entries.len())
                    .filter(|at| knows.contains(at) || dice.roll(8) == 0)
                    .collect();
                *knows = log.close(heard);
            }
        }
        RandomHousehold {
            log,
            hostile,
            added,
            removed,
        }
    }

    #[test]
    fn new_entries_alone_never_make_a_device_active_again() {
        let (mut disputes, mut lost) = (0, 0);
        for seed in 0..1000 {
            let mut dice = Dice(seed);
            let household = play(&mut dice, seed % 2 == 0);
            let log = &household.log;
            let picked: Vec<usize> = (0..log.entries.len()).filter(|_| dice.is_true()).collect();
            let part = log.close(picked.into_iter().chain([0]));
            let part_log = log.part(part.iter().copied());
            let open = DeviceLogRules::decide_access(&part_log, &RemovalDecisions::default());
            let mut decisions = RemovalDecisions::default();
            for removal in &open.disputed {
                if dice.is_true() {
                    decisions.decisions.insert(removal.entry_id, dice.is_true());
                }
            }
            let before = DeviceLogRules::decide_access(&part_log, &decisions);
            let after = DeviceLogRules::decide_access(&log.log(), &decisions);
            disputes += usize::from(!after.disputed.is_empty());
            for device in 0..MOST_DEVICES {
                let is_added_anew = household
                    .added
                    .iter()
                    .any(|(at, added)| *added == device && !part.contains(at));
                let old = state_of(&before, device);
                let new = state_of(&after, device);
                lost += usize::from(old == ACTIVE && new != ACTIVE);
                assert!(
                    old == ACTIVE || new != ACTIVE || is_added_anew,
                    "seed {seed}, device {device}: {old:?} became active"
                );
            }
        }
        assert!(disputes > 30 && lost > 100, "{disputes} {lost}");
    }

    #[test]
    fn removed_hostile_device_and_what_it_hid_never_get_in() {
        let (mut removals, mut hidden_devices) = (0, 0);
        for seed in 0..1000 {
            let household = play(&mut Dice(seed), true);
            let log = &household.log;
            let is_honest = |at: usize| {
                let author = &log.entries[at].entry.author;
                !household
                    .hostile
                    .iter()
                    .any(|device| endpoint(*device) == *author)
            };
            // The person always sides with the honest devices.
            let answers: Vec<(usize, bool)> = household
                .removed
                .keys()
                .map(|at| (*at, is_honest(*at)))
                .collect();
            let access = log.access_with(&answers);
            let removal = household.removed.iter().find(|(at, targets)| {
                let is_admissible = {
                    let before = log.close([**at]).into_iter().filter(|other| other != *at);
                    let before =
                        DeviceLogRules::decide_access(&log.part(before), &log.answers(&answers));
                    let author = log.entries[**at].entry.author;
                    let author = LogIdentifiers::device_id(&author);
                    let may_remove = before.devices.iter().any(|device| {
                        device.device_id == author && device.state != DeviceState::Removed
                    });
                    may_remove && state_of(&before, 1).is_some()
                };
                is_honest(**at) && targets.contains(&1) && is_admissible
            });
            let Some((removal, _)) = removal else {
                continue;
            };
            removals += 1;
            assert_eq!(state_of(&access, 1), REMOVED, "seed {seed}");
            let known = log.close([*removal]);
            // Devices that came in only through it, unknown to the removal.
            let is_hidden = |device: u8, hidden: &BTreeSet<u8>| {
                let additions = household.added.iter();
                let mut additions = additions.filter(|(_, added)| **added == device);
                additions.all(|(at, _)| {
                    let author = log.entries[*at].entry.author;
                    let mut sources = hidden.iter().chain([&1]);
                    !known.contains(at) && sources.any(|source| endpoint(*source) == author)
                })
            };
            let mut hidden = household.hostile.clone();
            hidden.remove(&1);
            while let Some(device) = hidden.iter().find(|one| !is_hidden(**one, &hidden)) {
                let device = *device;
                hidden.remove(&device);
            }
            for device in hidden {
                hidden_devices += 1;
                assert_ne!(state_of(&access, device), ACTIVE, "seed {seed}, {device}");
            }
        }
        assert!(
            removals > 100 && hidden_devices > 20,
            "{removals} {hidden_devices}"
        );
    }

    #[test]
    fn sets_of_entries_may_differ_in_length() {
        let set = |numbers: &[usize]| {
            let mut entries = Entries::default();
            numbers.iter().for_each(|number| entries.insert(*number));
            entries
        };
        let entries = set(&[1, 63, 64, 200]);
        assert_eq!(entries.iter().collect::<Vec<_>>(), [1, 63, 64, 200]);
        assert!(entries.has_none_outside([&set(&[1, 63, 64]), &set(&[1, 200])]));
        assert!(!entries.has_none_outside([&set(&[1, 63, 64]), &set(&[1])]));
        assert!(!entries.has_none_outside([]));
        assert!(set(&[]).is_empty() && !entries.is_empty());
    }

    #[test]
    fn many_entries_are_no_burden() {
        // About 40 and 110 ms on a computer with an optimised build. The limit
        // is generous: it only notices when the effort grows beyond all bounds.
        let harmless = |number: usize| ((number % 2) as u8, 2);
        let against_the_inviter = |_| (1, 0);
        let writers: [&dyn Fn(usize) -> (u8, u8); 2] = [&harmless, &against_the_inviter];
        for write in writers {
            let mut log = TestLog::with_devices(3);
            let mut last = 2;
            for number in 0..2000 {
                let (author, target) = write(number);
                last = log.write(author, &[last], removing(&[target]));
            }
            let log = log.log();
            let start = std::time::Instant::now();
            let access = DeviceLogRules::decide_access(&log, &RemovalDecisions::default());
            assert_eq!(states(&access, 3)[1], ACTIVE);
            assert!(start.elapsed().as_secs() < 20);
        }
    }
}
