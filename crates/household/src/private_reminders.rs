//! What reminders know about private entries while their area is closed.

use std::collections::BTreeSet;

use mentalibra_core::{
    household::FeedId, local_time::LocalTime, private_times::PrivateTimes,
    reminder::DeviceReminders, scheduled_items::ScheduledItems,
};
use mentalibra_store::{reminder_store::ReminderStore, save_error::SaveError};
use tracing::warn;

/// Keeps the times of private entries, as of the last time the area was open.
#[derive(Debug, Clone)]
pub struct PrivateReminders {
    store: ReminderStore,
}

impl PrivateReminders {
    pub const fn new(store: ReminderStore) -> Self {
        Self { store }
    }

    /// Replaces the times if the private area is open. An error may pass.
    pub fn update(
        &self,
        items: &ScheduledItems,
        reminding_feeds: &BTreeSet<FeedId>,
        local_time: &LocalTime,
    ) -> Result<DeviceReminders, SaveError> {
        let mut device = self.store.load(local_time.now)?;
        if let Some(private_times) = PrivateTimes::list(items, reminding_feeds, local_time) {
            device.private_times.clone_from(&private_times);
            let saved = self.store.change(local_time.now, |device| DeviceReminders {
                private_times,
                ..device
            });
            if let Err(error) = saved {
                warn!("the times of private entries are not saved: {error}");
            }
        }
        Ok(device)
    }
}
