//! Decides which address of a phone counts.

use std::collections::BTreeMap;

use crate::{
    device_log::{DeviceState, EntryId, HouseholdAccess},
    household::DeviceId,
    log_identifiers::LogIdentifiers,
    wake_endpoint::{CurrentWakeEndpoint, WakeEndpoint},
};

/// The highest number this device has seen of each phone. Kept outside the
/// household, where nobody else can turn it back.
pub type WakeNumbers = BTreeMap<DeviceId, u64>;

/// Decides about endpoints whose signature was checked.
#[derive(Debug)]
pub struct WakeEndpointRules;

impl WakeEndpointRules {
    /// The latest endpoint of every active device, unless a later one was
    /// seen before: somebody has brought an old address back.
    pub fn select_current(
        endpoints: Vec<WakeEndpoint>,
        household_anchor: EntryId,
        access: &HouseholdAccess,
        seen: &WakeNumbers,
    ) -> Vec<CurrentWakeEndpoint> {
        let active = access.devices.iter();
        active
            .filter(|device| device.state == DeviceState::Active)
            .filter_map(|device| {
                let own = endpoints.iter().filter(|endpoint| {
                    endpoint.household_anchor == household_anchor
                        && LogIdentifiers::device_id(&endpoint.author) == device.device_id
                });
                let latest = own.max_by_key(|endpoint| endpoint.number)?;
                let is_old = seen.get(&device.device_id) > Some(&latest.number);
                (!is_old).then(|| CurrentWakeEndpoint {
                    device_id: device.device_id,
                    url: latest.url.clone(),
                    number: latest.number,
                })
            })
            .collect()
    }

    /// The numbers to remember, also those of devices that are gone.
    pub fn note_numbers(mut seen: WakeNumbers, current: &[CurrentWakeEndpoint]) -> WakeNumbers {
        for endpoint in current {
            seen.insert(endpoint.device_id, endpoint.number);
        }
        seen
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{device_log::Ownership, log_test_data::*};

    const NO_NUMBERS: WakeNumbers = WakeNumbers::new();

    /// Device 0 and 2 of one person, device 3 of another one, 4 was removed.
    fn household() -> (EntryId, HouseholdAccess) {
        let mut log = TestLog::new();
        let mut last = 0;
        for (device, ownership) in [
            (2, Ownership::OwnDevice),
            (3, Ownership::NewPerson),
            (4, Ownership::OwnDevice),
        ] {
            last = log.write(0, &[last], adding(device, ownership));
        }
        log.write(0, &[last], removing(&[4]));
        (log.id(0), log.access())
    }

    fn says(device: u8, number: u64) -> WakeEndpoint {
        WakeEndpoint {
            household_anchor: household().0,
            author: endpoint(device),
            url: Some(format!("https://push.example/{device}/{number}")),
            number,
        }
    }

    fn select(endpoints: Vec<WakeEndpoint>, seen: &WakeNumbers) -> Vec<(DeviceId, u64)> {
        let (anchor, access) = household();
        let current = WakeEndpointRules::select_current(endpoints, anchor, &access, seen);
        for endpoint in &current {
            let url = endpoint.url.as_ref().unwrap();
            assert!(url.ends_with(&format!("/{}", endpoint.number)));
        }
        let mut found: Vec<_> = current
            .into_iter()
            .map(|endpoint| (endpoint.device_id, endpoint.number))
            .collect();
        found.sort();
        found
    }

    #[test]
    fn the_latest_of_each_active_device_counts() {
        let endpoints = vec![says(2, 5), says(2, 9), says(2, 7), says(3, 1), says(4, 1)];
        let mut expected = [(device_id(2), 9), (device_id(3), 1)];
        expected.sort();
        assert_eq!(select(endpoints, &NO_NUMBERS), expected);
    }

    #[test]
    fn an_old_address_does_not_come_back() {
        let seen = WakeNumbers::from([(device_id(2), 6)]);
        assert_eq!(select(vec![says(2, 5)], &seen), []);
        assert_eq!(select(vec![says(2, 6)], &seen), [(device_id(2), 6)]);
        assert_eq!(select(vec![says(2, 7)], &seen), [(device_id(2), 7)]);
    }

    #[test]
    fn an_address_from_another_household_does_not_count() {
        let mut foreign = says(2, 5);
        foreign.household_anchor = EntryId([9; 32]);
        assert_eq!(select(vec![foreign], &NO_NUMBERS), []);
    }

    #[test]
    fn numbers_are_kept_for_good() {
        let seen = WakeNumbers::from([(device_id(2), 6), (device_id(4), 3)]);
        let current = [CurrentWakeEndpoint {
            device_id: device_id(2),
            url: None,
            number: 8,
        }];
        assert_eq!(
            WakeEndpointRules::note_numbers(seen, &current),
            WakeNumbers::from([(device_id(2), 8), (device_id(4), 3)])
        );
    }
}
