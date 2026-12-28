//! What the settings page can do.

use std::{path::Path, sync::Arc};

use mentalibra_core::{
    reminder::NotificationAccess, reminder_history::ReminderHistory, reminder_rules::ReminderRules,
    reminder_schedule::ReminderSchedule,
};
use mentalibra_store::{
    area_store::AreaStore, household_file_provider::HouseholdFileProvider,
    reminder_store::ReminderStore, save_error::SaveError,
};

use crate::{
    alarm_provider::AlarmProvider,
    area_changes::AreaChanges,
    autostart_provider::{AutostartProvider, AutostartState},
    clock_provider::ClockProvider,
    dialog::{
        BackgroundSettings, ReminderSettings, ReminderSettingsEdit, SaveAutostartOutcome,
        SaveSettingsOutcome, TestReminderOutcome,
    },
    household_persons::HouseholdPersons,
    household_reminders::HouseholdReminders,
    notification_provider::NotificationProvider,
    private_reminders::PrivateReminders,
    session::Session,
    sync_notices::SyncNotices,
    sync_queue::SyncQueue,
};

/// Lets a member choose when and how to be reminded.
#[derive(Debug, Clone)]
pub struct SettingsInteractors {
    persons: HouseholdPersons,
    reminders: HouseholdReminders,
    store: ReminderStore,
    alarms: Arc<dyn AlarmProvider>,
    notifications: Arc<dyn NotificationProvider>,
    autostart: Arc<dyn AutostartProvider>,
}

impl SettingsInteractors {
    /// Works on the household in `folder` that is open in `session`.
    #[expect(clippy::too_many_arguments, reason = "everything it works with")]
    pub fn new(
        folder: &Path,
        session: Session,
        sync_queue: SyncQueue,
        notices: SyncNotices,
        store: ReminderStore,
        alarms: Arc<dyn AlarmProvider>,
        notifications: Arc<dyn NotificationProvider>,
        autostart: Arc<dyn AutostartProvider>,
    ) -> Self {
        let areas = AreaStore::new(HouseholdFileProvider::new(folder));
        let area_changes = AreaChanges::new(session.clone(), areas, sync_queue, notices);
        let private_reminders = PrivateReminders::new(store.clone());
        Self {
            persons: HouseholdPersons::new(session.clone(), area_changes.clone()),
            reminders: HouseholdReminders::new(session, area_changes, private_reminders),
            store,
            alarms,
            notifications,
            autostart,
        }
    }

    /// # Panics
    /// If the household is locked.
    pub fn show_reminder_settings(&self) -> Result<ReminderSettings, SaveError> {
        let device = self.store.load(ClockProvider::read_clock())?;
        Ok(ReminderSettings {
            preferences: self.reminders.find_preferences(self.persons.find_own()),
            is_silent: device.is_silent,
            access: self.notifications.read_access(),
        })
    }

    /// # Panics
    /// If the household is locked.
    pub fn save_reminder_settings(
        &self,
        edit: &ReminderSettingsEdit,
    ) -> Result<SaveSettingsOutcome, SaveError> {
        if let Err(problem) = ReminderRules::check(&edit.preferences) {
            return Ok(SaveSettingsOutcome::Invalid(problem));
        }
        let me = self.persons.find_own();
        let is_new = self.reminders.save_preferences(me, &edit.preferences)?;
        let now = ClockProvider::read_clock();
        self.store.change(now, |mut device| {
            if !is_new && device.is_silent == edit.is_silent {
                return device;
            }
            device.is_silent = edit.is_silent;
            ReminderHistory::restart(device, now)
        })?;
        Ok(SaveSettingsOutcome::Saved)
    }

    /// Also while the household is locked.
    pub fn show_background_settings(&self) -> BackgroundSettings {
        BackgroundSettings {
            autostart: self.autostart.read_state(),
        }
    }

    /// Believes only what the system says afterwards.
    pub fn save_autostart(&self, is_on: bool) -> SaveAutostartOutcome {
        self.autostart.switch(is_on);
        let expected = if is_on {
            AutostartState::On
        } else {
            AutostartState::Off
        };
        if self.autostart.read_state() == expected {
            SaveAutostartOutcome::Saved
        } else {
            SaveAutostartOutcome::NotAllowed
        }
    }

    /// Asks whoever uses the device and waits for the answer.
    pub fn allow_notifications(&self) -> NotificationAccess {
        self.notifications.request_access()
    }

    /// Shows in a minute whether reminders arrive on this device.
    pub fn schedule_test_reminder(&self) -> TestReminderOutcome {
        let access = self.notifications.read_access();
        if !ReminderRules::may_notify(access) {
            return TestReminderOutcome::NotAllowed;
        }
        let local_time = ClockProvider::read_local_time();
        self.alarms
            .set_test_alarm(ReminderSchedule::find_test_time(&local_time));
        TestReminderOutcome::Scheduled
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

    use mentalibra_core::{
        household::Timestamp,
        reminder::{ReminderPreferences, ReminderProblem, USUAL_PREFERENCES},
    };

    use super::*;
    use crate::{
        reminder_interactors::test_data::FakeSystem,
        setup_interactors::test_data::*,
        sync_queue::{SyncPauses, SyncTrigger},
    };

    #[derive(Debug, Default)]
    struct FakeAutostart {
        is_on: AtomicBool,
        is_refused: AtomicBool,
    }

    impl AutostartProvider for FakeAutostart {
        fn read_state(&self) -> AutostartState {
            match self.is_on.load(SeqCst) {
                true => AutostartState::On,
                false => AutostartState::Off,
            }
        }

        fn switch(&self, is_on: bool) {
            if !self.is_refused.load(SeqCst) {
                self.is_on.store(is_on, SeqCst);
            }
        }
    }

    #[test]
    fn autostart_is_what_the_system_says() {
        let device = TestDevice::new();
        let (mut settings, _) = settings(&device, &Session::default());
        let system = Arc::new(FakeAutostart::default());
        settings.autostart = system.clone();
        let shown = || settings.show_background_settings().autostart;
        assert_eq!(shown(), AutostartState::Off);
        assert_eq!(settings.save_autostart(true), SaveAutostartOutcome::Saved);
        assert_eq!(shown(), AutostartState::On);
        system.is_refused.store(true, SeqCst);
        let refused = SaveAutostartOutcome::NotAllowed;
        assert_eq!(settings.save_autostart(false), refused);
        assert_eq!(shown(), AutostartState::On);
        system.is_refused.store(false, SeqCst);
        assert_eq!(settings.save_autostart(false), SaveAutostartOutcome::Saved);
        assert_eq!(shown(), AutostartState::Off);
    }

    fn settings(device: &TestDevice, session: &Session) -> (SettingsInteractors, Arc<FakeSystem>) {
        let folder = device.folder.path();
        let system = FakeSystem::new();
        let store = ReminderStore::new(HouseholdFileProvider::new(folder), device.keystore.clone());
        let settings = SettingsInteractors::new(
            folder,
            session.clone(),
            unheard_queue(),
            SyncNotices::default(),
            store,
            system.clone(),
            system.clone(),
            Arc::new(FakeAutostart::default()),
        );
        (settings, system)
    }

    #[test]
    fn preferences_belong_to_the_member_and_the_switch_to_the_device() {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        let (settings, _) = settings(&device, &session);
        let usual = USUAL_PREFERENCES;
        let expected = ReminderSettings {
            preferences: usual,
            is_silent: false,
            access: NotificationAccess::NotAllowed,
        };
        assert_eq!(settings.show_reminder_settings().unwrap(), expected);
        let mut edit = ReminderSettingsEdit {
            preferences: ReminderPreferences {
                event_lead_minutes: 60,
                ..usual
            },
            is_silent: true,
        };
        let saved = settings.save_reminder_settings(&edit).unwrap();
        assert_eq!(saved, SaveSettingsOutcome::Saved);
        // Still there after a restart.
        app.start();
        app.unlock_app(PIN).unwrap();
        let shown = settings.show_reminder_settings().unwrap();
        assert_eq!(shown.preferences, edit.preferences);
        assert!(shown.is_silent);
        edit.preferences.event_lead_minutes = 5_000;
        let problem = SaveSettingsOutcome::Invalid(ReminderProblem::LeadTimeOutOfRange);
        assert_eq!(settings.save_reminder_settings(&edit).unwrap(), problem);
        let unchanged = settings.show_reminder_settings().unwrap().preferences;
        assert_eq!(unchanged.event_lead_minutes, 60);
    }

    #[test]
    fn the_same_preferences_are_not_written_again() {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        let folder = device.folder.path();
        let (queue, requests) = SyncQueue::new(SyncPauses {
            after_change: std::time::Duration::ZERO,
            without_trigger: std::time::Duration::ZERO,
        });
        let system = FakeSystem::new();
        let store = ReminderStore::new(HouseholdFileProvider::new(folder), device.keystore.clone());
        let notices = SyncNotices::default();
        let settings = SettingsInteractors::new(
            folder,
            session,
            queue,
            notices,
            store,
            system.clone(),
            system,
            Arc::new(FakeAutostart::default()),
        );
        let edit = ReminderSettingsEdit {
            preferences: USUAL_PREFERENCES,
            is_silent: false,
        };
        for trigger in [SyncTrigger::Changed, SyncTrigger::Scheduled] {
            settings.save_reminder_settings(&edit).unwrap();
            assert_eq!(requests.wait_for_next(), Some(trigger));
        }
    }

    #[test]
    fn only_other_settings_make_reminders_start_again() {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        let (settings, _) = settings(&device, &session);
        let mut edit = ReminderSettingsEdit {
            preferences: USUAL_PREFERENCES,
            is_silent: false,
        };
        settings.save_reminder_settings(&edit).unwrap();
        let long_ago = Timestamp { unix_millis: 1 };
        let starts_again = |edit: &ReminderSettingsEdit| {
            let begin = |device| ReminderHistory::restart(device, long_ago);
            let now = ClockProvider::read_clock();
            settings.store.change(now, begin).unwrap();
            settings.save_reminder_settings(edit).unwrap();
            settings.store.load(now).unwrap().starts_at > long_ago
        };
        assert!(!starts_again(&edit));
        edit.is_silent = true;
        assert!(starts_again(&edit));
        assert!(!starts_again(&edit));
        edit.preferences.event_lead_minutes = 60;
        assert!(starts_again(&edit));
    }

    #[test]
    fn a_test_reminder_needs_the_permission() {
        let device = TestDevice::new();
        let (settings, system) = settings(&device, &Session::default());
        let outcome = settings.schedule_test_reminder();
        assert_eq!(outcome, TestReminderOutcome::NotAllowed);
        assert_eq!(*system.test_alarm.lock().unwrap(), None);
        assert_eq!(settings.allow_notifications(), NotificationAccess::Inexact);
        let before = ClockProvider::read_clock();
        let outcome = settings.schedule_test_reminder();
        assert_eq!(outcome, TestReminderOutcome::Scheduled);
        assert!(system.test_alarm.lock().unwrap().unwrap() > before);
        assert_eq!(*system.alarm.lock().unwrap(), None);
    }
}
