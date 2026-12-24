//! The order in which entries of the device log are read and sent.

use std::collections::{BTreeSet, HashMap};

use crate::device_log::{DeviceLog, EntryId};

#[derive(Debug)]
pub struct DeviceLogOrder;

impl DeviceLogOrder {
    /// Every entry after its parents. Where that leaves a choice, the smaller
    /// identifier comes first, so that every device gets the same order.
    pub fn sort(log: &DeviceLog) -> Vec<EntryId> {
        let mut children: HashMap<EntryId, Vec<EntryId>> = HashMap::new();
        let mut missing: HashMap<EntryId, usize> = HashMap::new();
        let mut ready = BTreeSet::new();
        for (entry_id, entry) in &log.entries {
            let parents = &entry.entry.parents;
            missing.insert(*entry_id, parents.len());
            for parent in parents {
                children.entry(*parent).or_default().push(*entry_id);
            }
            if parents.is_empty() {
                ready.insert(*entry_id);
            }
        }
        let mut order = Vec::with_capacity(log.entries.len());
        while !ready.is_empty() {
            for entry_id in std::mem::take(&mut ready) {
                order.push(entry_id);
                for child in children.remove(&entry_id).unwrap_or_default() {
                    let count = missing.get_mut(&child).expect("every entry was counted");
                    *count -= 1;
                    if *count == 0 {
                        ready.insert(child);
                    }
                }
            }
        }
        order
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log_test_data::{TestLog, removing};

    #[test]
    fn parents_come_first_and_then_smaller_identifiers() {
        let mut log = TestLog::with_devices(4);
        let sides: Vec<usize> = (1..4)
            .map(|device| log.write(device, &[3], removing(&[0])))
            .collect();
        log.write(1, &sides, crate::device_log::LogChange::EntriesCombined);
        let mut expected: Vec<EntryId> = (0..8).map(|at| log.id(at)).collect();
        expected[4..7].sort();
        assert_eq!(DeviceLogOrder::sort(&log.log()), expected);
    }
}
