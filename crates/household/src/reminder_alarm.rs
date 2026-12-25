//! The one alarm that wakes the app for all reminders.

use std::sync::Arc;

use mentalibra_core::{
    local_time::LocalTime, reminder::ReminderSources, reminder_schedule::ReminderSchedule,
};

use crate::alarm_provider::AlarmProvider;

/// Sets the alarm to whatever comes next.
#[derive(Debug, Clone)]
pub struct ReminderAlarm {
    alarms: Arc<dyn AlarmProvider>,
}

impl ReminderAlarm {
    pub fn new(alarms: Arc<dyn AlarmProvider>) -> Self {
        Self { alarms }
    }

    pub fn update(&self, sources: &ReminderSources, local_time: &LocalTime) {
        match ReminderSchedule::find_next(sources, local_time) {
            Some(at) => self.alarms.set(at),
            None => self.alarms.cancel(),
        }
    }

    pub fn cancel(&self) {
        self.alarms.cancel();
    }
}
