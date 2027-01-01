//! What only this device knows about what it reminds of.

use std::collections::BTreeSet;

use mentalibra_core::{
    household::FeedId, local_time::LocalTime, private_times::PrivateTimes,
    reminder::DeviceReminders, reminder_history::ReminderHistory, scheduled_items::ScheduledItems,
};
use mentalibra_store::{reminder_store::ReminderStore, save_error::SaveError};
use tracing::warn;

/// Keeps the times of private entries, as of the last time the area was open,
/// and when each offer got here.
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
        let now = local_time.now;
        let before = self.store.load(now)?;
        let private_times = PrivateTimes::list(items, reminding_feeds, local_time);
        let update = |device: DeviceReminders| {
            let device = ReminderHistory::see_offers(device, &items.offers, now);
            match private_times.clone() {
                Some(private_times) => DeviceReminders {
                    private_times,
                    ..device
                },
                None => device,
            }
        };
        if let Err(error) = self.store.change(now, update) {
            warn!("what this device knows is not saved: {error}");
        }
        Ok(update(before))
    }
}
