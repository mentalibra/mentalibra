//! What this device can do for the household.

use std::sync::Arc;

use mentalibra_core::{
    device_status_factory::DeviceStatusFactory, household::Timestamp, job::DeviceStatus,
    job_document_mapper::JobDocumentMapper, job_rules::JobRules,
};
use mentalibra_store::keys::KeyedArea;
use tracing::warn;

use crate::{
    area_changes::AreaChanges,
    device_provider::DeviceProvider,
    session::{OpenHousehold, Session},
};

/// Tells the other devices what this one can do right now.
#[derive(Debug)]
pub struct DeviceCapabilities {
    session: Session,
    changes: AreaChanges,
    device: Arc<dyn DeviceProvider>,
}

impl DeviceCapabilities {
    pub fn new(session: Session, changes: AreaChanges, device: Arc<dyn DeviceProvider>) -> Self {
        Self {
            session,
            changes,
            device,
        }
    }

    /// Writes it down where it has changed, and once a day, wherever there are
    /// jobs: the background area reaches only the own devices. Returns what this
    /// device can do, or `None` without a household.
    pub fn publish(&self, now: Timestamp) -> Option<DeviceStatus> {
        let device_id = self.session.read_syncable_household()?.keyring.device_id;
        let has_mains_power = self.device.has_mains_power();
        let status = DeviceStatusFactory::create(device_id, has_mains_power, now);
        self.write(&status, |open| Some(open.into_family_area()));
        self.write(&status, OpenHousehold::into_background_area);
        Some(status)
    }

    fn write(&self, status: &DeviceStatus, choose: fn(OpenHousehold) -> Option<KeyedArea>) {
        let saved = self.changes.save_quietly(|open| {
            let KeyedArea { document, key } = choose(open)?;
            let stored = JobDocumentMapper::list_statuses(&document);
            JobRules::is_outdated(status, &stored, key.area_id).then(|| {
                let document = JobDocumentMapper::write_status(document, status);
                vec![KeyedArea { document, key }]
            })
        });
        if let Err(error) = saved {
            warn!("the other devices do not know what this one can do: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use mentalibra_sync::sync_peer_provider::test_data::loopback_peers;

    use super::*;
    use crate::{sync_interactors::test_data::TestHome, sync_queue::SyncTrigger};

    #[derive(Debug)]
    struct Plug(AtomicBool);

    impl DeviceProvider for Plug {
        fn has_mains_power(&self) -> bool {
            self.0.load(Ordering::Relaxed)
        }
    }

    const NOON: i64 = 1_798_200_000_000;

    fn at(hours: i64) -> Timestamp {
        Timestamp {
            unix_millis: NOON + hours * 3_600_000,
        }
    }

    fn stored(home: &TestHome) -> Vec<DeviceStatus> {
        let (area, _) = home.open_areas();
        let stored = JobDocumentMapper::list_statuses(&area.document).into_iter();
        stored.map(|entry| entry.status).collect()
    }

    #[test]
    fn writes_only_what_is_new_or_a_day_old() {
        let home = TestHome::founded(loopback_peers(1).remove(0));
        let plug = Arc::new(Plug(AtomicBool::new(true)));
        let capabilities =
            DeviceCapabilities::new(home.session.clone(), home.changes(), plug.clone());
        while home.requests.wait_for_next() != Some(SyncTrigger::Scheduled) {}

        let first = capabilities.publish(at(0)).unwrap();
        assert_eq!(first.device_id, home.device_id());
        assert!(first.has_mains_power);
        assert_eq!(stored(&home), [first]);

        let later = capabilities.publish(at(23)).unwrap();
        assert_eq!(later.seen_at, at(23));
        assert_eq!(stored(&home), [first]);

        plug.0.store(false, Ordering::Relaxed);
        let unplugged = capabilities.publish(at(23)).unwrap();
        assert!(!unplugged.has_mains_power);
        assert_eq!(stored(&home), [unplugged]);

        let next_day = capabilities.publish(at(47)).unwrap();
        assert_eq!(stored(&home), [next_day]);
        assert_eq!(
            home.requests.wait_for_next(),
            Some(SyncTrigger::Scheduled),
            "no sync only for this"
        );
    }

    #[test]
    fn the_own_devices_read_it_in_the_background_area() {
        let home = TestHome::founded(loopback_peers(1).remove(0));
        let plug = Arc::new(Plug(AtomicBool::new(true)));
        let capabilities = DeviceCapabilities::new(home.session.clone(), home.changes(), plug);
        let status = capabilities.publish(at(0)).unwrap();
        let open = home.session.read_syncable_household().unwrap();
        let area = open.into_background_area().unwrap();
        let stored = JobDocumentMapper::list_statuses(&area.document);
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].status, status);
    }

    #[test]
    fn says_nothing_without_a_household() {
        let home = TestHome::new(loopback_peers(1).remove(0));
        let plug = Arc::new(Plug(AtomicBool::new(true)));
        let capabilities = DeviceCapabilities::new(home.session.clone(), home.changes(), plug);
        assert_eq!(capabilities.publish(at(0)), None);
    }
}
