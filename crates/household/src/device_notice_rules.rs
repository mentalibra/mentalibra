//! What the device log itself has to tell about syncing.

use std::collections::BTreeMap;

use mentalibra_core::{
    device_log::DeviceState, household::DeviceId, log_identifiers::LogIdentifiers,
};

use crate::{session::KnownDevices, sync_notices::SyncNotice};

/// Far more than a household needs in years.
const MOST_USUAL_ENTRIES: usize = 200;

/// Finds notices that last as long as the device log says so.
#[derive(Debug)]
pub struct DeviceNoticeRules;

impl DeviceNoticeRules {
    /// Whether this device was removed, whose newer app stops the sync, and
    /// which devices fill the log.
    pub fn find_notices(known: &KnownDevices, this_device: DeviceId) -> Vec<SyncNotice> {
        let states: BTreeMap<DeviceId, DeviceState> = known
            .access
            .devices
            .iter()
            .map(|device| (device.device_id, device.state))
            .collect();
        if states.get(&this_device) == Some(&DeviceState::Removed) {
            return vec![SyncNotice::ThisDeviceRemoved];
        }
        let mut counts: BTreeMap<DeviceId, usize> = BTreeMap::new();
        for entry in known.log.entries.values() {
            let author = LogIdentifiers::device_id(&entry.entry.author);
            *counts.entry(author).or_default() += 1;
        }
        let blocking = known.access.blocked_by.iter().copied();
        let busy = counts
            .into_iter()
            .filter(|(_, count)| *count > MOST_USUAL_ENTRIES)
            .map(|(device_id, _)| device_id)
            .filter(|device_id| states.get(device_id) == Some(&DeviceState::Active));
        blocking
            .map(SyncNotice::NewerEntries)
            .chain(busy.map(SyncNotice::ManyEntries))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::device_log::{LogChange, Ownership};

    use super::*;
    use crate::{
        session::Session,
        setup_interactors::test_data::{PIN, TestDevice, draft, known_devices},
    };

    #[test]
    fn only_a_device_with_very_many_entries_is_named() {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        let other = device.add_device(&session, Ownership::NewPerson);
        let this_device = session.read_locked_keyring().device_id;
        let other = LogIdentifiers::device_id(&other.public_keys().endpoint);
        let written = session.read_known_devices().log.entries.len();
        let changes = vec![LogChange::EntriesCombined; MOST_USUAL_ENTRIES - written];
        device.log_changes(&session).write(changes).unwrap();
        let find = |this_device| {
            DeviceNoticeRules::find_notices(&session.read_known_devices(), this_device)
        };
        assert_eq!(MOST_USUAL_ENTRIES, 200);
        assert_eq!(find(other), []);
        let one_more = vec![LogChange::EntriesCombined];
        device.log_changes(&session).write(one_more).unwrap();
        assert_eq!(find(other), [SyncNotice::ManyEntries(this_device)]);

        // It stops once that device is removed.
        let mut known = session.read_known_devices();
        for device in &mut known.access.devices {
            if device.device_id == this_device {
                device.state = DeviceState::Removed;
            }
        }
        assert_eq!(DeviceNoticeRules::find_notices(&known, other), []);
        assert_eq!(
            DeviceNoticeRules::find_notices(&known, this_device),
            [SyncNotice::ThisDeviceRemoved]
        );
    }

    #[test]
    fn a_device_with_a_newer_app_is_named() {
        let mut known = known_devices();
        let device_id = known.access.devices[0].device_id;
        assert_eq!(DeviceNoticeRules::find_notices(&known, device_id), []);
        known.access.blocked_by.insert(device_id);
        assert_eq!(
            DeviceNoticeRules::find_notices(&known, device_id),
            [SyncNotice::NewerEntries(device_id)]
        );
    }
}
