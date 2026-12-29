//! What the household says about reminders.

use mentalibra_core::{
    device_log::{DeviceAccess, DeviceState},
    household::MemberId,
    household_document_mapper::HouseholdDocumentMapper,
    local_time::LocalTime,
    reminder::{ReminderPreferences, ReminderSources, USUAL_PREFERENCES},
    reminder_document_mapper::ReminderDocumentMapper,
    reminder_rules::ReminderRules,
};
use mentalibra_store::save_error::SaveError;
use tracing::warn;

use crate::{
    area_changes::AreaChanges, household_feeds::HouseholdFeeds,
    household_schedule::HouseholdSchedule, private_reminders::PrivateReminders, session::Session,
};

/// Collects what to remind of, and keeps how each member wants it.
#[derive(Debug, Clone)]
pub struct HouseholdReminders {
    session: Session,
    area_changes: AreaChanges,
    private_reminders: PrivateReminders,
}

impl HouseholdReminders {
    pub const fn new(
        session: Session,
        area_changes: AreaChanges,
        private_reminders: PrivateReminders,
    ) -> Self {
        Self {
            session,
            area_changes,
            private_reminders,
        }
    }

    /// Whether the household has removed this device.
    pub fn is_device_removed(&self) -> bool {
        let state = self.find_this_device().map(|device| device.state);
        state == Some(DeviceState::Removed)
    }

    fn find_this_device(&self) -> Option<DeviceAccess> {
        let device_id = self.session.read_syncable_household()?.keyring.device_id;
        let devices = self.session.read_known_devices().access.devices;
        let mut devices = devices.into_iter();
        devices.find(|device| device.device_id == device_id)
    }

    /// Also works while the app is locked. `None` if something cannot be read
    /// right now.
    pub fn collect(&self, local_time: &LocalTime) -> Option<ReminderSources> {
        let open = self.session.read_syncable_household()?;
        let me = self.find_this_device()?.member_id;
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        let members = household.members.iter();
        let member_ids = members.map(|member| member.member_id).collect();
        let mut documents = open.documents.iter();
        let family = documents.find(|area| area.area_id == open.keyring.family_key.area_id)?;
        let preferences = ReminderDocumentMapper::find(family, me);
        let feeds = HouseholdFeeds::list_from(&open).into_iter();
        let reminding_feeds = feeds.filter(|feed| feed.is_reminding);
        let reminding_feeds = reminding_feeds.map(|feed| feed.feed_id).collect();
        let items = HouseholdSchedule::list(open, me, local_time);
        let device = self
            .private_reminders
            .update(&items, &reminding_feeds, local_time);
        let device = device
            .inspect_err(|error| warn!("reminders have to wait: {error}"))
            .ok()?;
        Some(ReminderSources {
            me,
            member_ids,
            occurrences: items.occurrences,
            entries: items.entries,
            routines: items.routines,
            preferences: choose_valid(preferences),
            device,
            reminding_feeds,
        })
    }

    /// # Panics
    /// If the household is locked.
    pub fn find_preferences(&self, member_id: MemberId) -> ReminderPreferences {
        let family = self.session.read_open_household().into_family_area();
        choose_valid(ReminderDocumentMapper::find(&family.document, member_id))
    }

    /// Does nothing if they are the same as before. Returns whether anything
    /// changed.
    pub fn save_preferences(
        &self,
        member_id: MemberId,
        preferences: &ReminderPreferences,
    ) -> Result<bool, SaveError> {
        self.area_changes.save_and_commit(|open| {
            let mut family = open.into_family_area();
            let before = ReminderDocumentMapper::find(&family.document, member_id);
            if before.as_ref() == Some(preferences) {
                return None;
            }
            family.document =
                ReminderDocumentMapper::write(family.document, member_id, preferences);
            Some(family)
        })
    }
}

/// Another device can write anything.
fn choose_valid(preferences: Option<ReminderPreferences>) -> ReminderPreferences {
    preferences
        .filter(|preferences| ReminderRules::check(preferences).is_ok())
        .unwrap_or(USUAL_PREFERENCES)
}
