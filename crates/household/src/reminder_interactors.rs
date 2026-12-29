//! What happens about reminders in the background, without any page.

use std::{
    path::Path,
    sync::{Arc, Mutex, PoisonError},
};

use mentalibra_core::{
    household::Timestamp,
    local_time::LocalTime,
    reminder::{AlarmKind, HeldReminder, ReminderKey, ReminderSources},
    reminder_history::ReminderHistory,
    reminder_schedule::ReminderSchedule,
    reminder_text::ReminderText,
};
use mentalibra_store::{
    area_store::AreaStore, household_file_provider::HouseholdFileProvider,
    reminder_store::ReminderStore,
};
use tracing::warn;

use crate::{
    alarm_provider::AlarmProvider, area_changes::AreaChanges, clock_provider::ClockProvider,
    household_follow_ups::HouseholdFollowUps, household_reminders::HouseholdReminders,
    notification_provider::NotificationProvider, private_reminders::PrivateReminders,
    reminder_alarm::ReminderAlarm, session::Session, sync_notices::SyncNotices,
    sync_queue::SyncQueue,
};

/// Sets the alarm and shows what is due when it rings. Needs no PIN: private
/// entries are known by their times only.
#[derive(Debug)]
pub struct ReminderInteractors {
    reminders: HouseholdReminders,
    follow_ups: HouseholdFollowUps,
    store: ReminderStore,
    alarm: ReminderAlarm,
    notifications: Arc<dyn NotificationProvider>,
    /// Two at once would show the same reminder twice.
    running: Mutex<()>,
}

impl ReminderInteractors {
    /// Works on the household in `folder` that is held in `session`.
    pub fn new(
        folder: &Path,
        session: Session,
        sync_queue: SyncQueue,
        notices: SyncNotices,
        store: ReminderStore,
        alarms: Arc<dyn AlarmProvider>,
        notifications: Arc<dyn NotificationProvider>,
    ) -> Self {
        let areas = AreaStore::new(HouseholdFileProvider::new(folder));
        let area_changes = AreaChanges::new(session.clone(), areas, sync_queue, notices);
        let private_reminders = PrivateReminders::new(store.clone());
        Self {
            follow_ups: HouseholdFollowUps::new(area_changes.clone()),
            reminders: HouseholdReminders::new(session, area_changes, private_reminders),
            store,
            alarm: ReminderAlarm::new(alarms),
            notifications,
            running: Mutex::default(),
        }
    }

    /// Sets the alarm again after anything has changed: entries, preferences,
    /// the clock or the time zone. The alarm stays as it is while something
    /// cannot be read.
    pub fn plan_reminders(&self) {
        let _running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        let local_time = ClockProvider::read_local_time();
        if let Some(sources) = self.collect(&local_time) {
            // Kept first: if the app is stopped in between, nothing is lost.
            let sources = self.hold(sources, &local_time);
            self.alarm.update(&sources, &local_time);
        }
    }

    /// Shows what is due once an alarm rings, and sets the next one. Returns
    /// whether there was anything to be seen.
    pub fn send_reminders(&self, kind: AlarmKind) -> bool {
        let _running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        let language = self.notifications.read_language();
        if kind == AlarmKind::Test {
            let test = ReminderText::compose_test(&language);
            return self.notifications.show(&test);
        }
        self.send_due(&ClockProvider::read_local_time(), &language)
    }

    fn send_due(&self, local_time: &LocalTime, language: &str) -> bool {
        let Some(sources) = self.collect(local_time) else {
            return false;
        };
        let mut sources = self.hold(sources, local_time);
        let (mut is_shown, mut is_refused) = (false, false);
        let mut done = Vec::new();
        for bundle in ReminderSchedule::list_due(&sources, local_time) {
            let keys = bundle.keys.clone();
            // Even if it was refused, this alarm does not ring again at once.
            sources.device = ReminderHistory::add(sources.device, &keys, local_time.now);
            // The summary of an empty day takes care of itself.
            if !bundle.items.is_empty() {
                let content = ReminderText::compose(bundle, language);
                if !self.notifications.show(&content) {
                    is_refused = true;
                    continue;
                }
                is_shown = true;
            }
            done.extend(keys);
        }
        if !done.is_empty() {
            let held = sources.device.held.clone();
            self.remember(&done, held, is_refused, local_time.now);
        }
        self.alarm.update(&sources, local_time);
        is_shown
    }

    /// Asks whoever I agreed on to relieve me of what has waited for long.
    /// Returns whether anybody is asked now, and the others should hear of it.
    ///
    /// That does not depend on the alarm: whoever wants no reminders still
    /// wants the help they agreed on.
    pub fn ask_for_relief(&self) -> bool {
        let Some(membership) = self.reminders.find_membership() else {
            return false;
        };
        let local_time = ClockProvider::read_local_time();
        let offered = self.follow_ups.offer_relief(&membership, &local_time);
        offered.unwrap_or_else(|error| {
            warn!("nobody was asked for relief: {error}");
            false
        })
    }

    /// Stops for good: this device belongs to no household any more.
    pub fn stop_reminders(&self) {
        self.alarm.cancel();
        self.notifications.hide_all();
        if let Err(error) = self.store.remove() {
            warn!("the times of private entries are still there: {error}");
        }
    }

    fn collect(&self, local_time: &LocalTime) -> Option<ReminderSources> {
        if self.reminders.is_device_removed() {
            self.stop_reminders();
            return None;
        }
        self.reminders.collect(local_time)
    }

    /// Remembers what waits for the end of a routine or of the quiet hours.
    fn hold(&self, mut sources: ReminderSources, local_time: &LocalTime) -> ReminderSources {
        let held = ReminderSchedule::list_held(&sources, local_time);
        sources.device = ReminderHistory::hold(sources.device, held.clone());
        let hold = |device| ReminderHistory::hold(device, held);
        if let Err(error) = self.store.change(local_time.now, hold) {
            warn!("what waits may come late or not at all: {error}");
        }
        sources
    }

    /// Only after it was shown: twice is better than never, and the second one
    /// replaces the first. What was refused stays due.
    ///
    /// What waits is kept in the same step: after this, it would not count as
    /// new any more.
    fn remember(
        &self,
        shown: &[ReminderKey],
        held: Vec<HeldReminder>,
        is_refused: bool,
        now: Timestamp,
    ) {
        let saved = self.store.change(now, |device| {
            let device = ReminderHistory::hold(device, held);
            match is_refused {
                true => ReminderHistory::add_some(device, shown, now),
                false => ReminderHistory::add(device, shown, now),
            }
        });
        if let Err(error) = saved {
            warn!("the same reminders may come again: {error}");
        }
    }
}

#[cfg(test)]
pub(crate) mod test_data {
    use mentalibra_core::reminder::{NotificationAccess, NotificationChannel, NotificationContent};

    use super::*;

    /// A system that only writes down what it is asked for.
    #[derive(Debug)]
    pub struct FakeSystem {
        pub access: Mutex<NotificationAccess>,
        /// Shows nothing of these.
        pub blocked: Mutex<Vec<NotificationChannel>>,
        pub alarm: Mutex<Option<Timestamp>>,
        pub test_alarm: Mutex<Option<Timestamp>>,
        pub shown: Mutex<Vec<NotificationContent>>,
    }

    impl FakeSystem {
        pub fn new() -> Arc<Self> {
            Arc::new(Self {
                access: Mutex::new(NotificationAccess::NotAllowed),
                blocked: Mutex::default(),
                alarm: Mutex::default(),
                test_alarm: Mutex::default(),
                shown: Mutex::default(),
            })
        }

        /// The titles of what was shown since the last time.
        pub fn take_titles(&self) -> Vec<String> {
            let shown = std::mem::take(&mut *self.shown.lock().unwrap());
            shown.into_iter().map(|content| content.title).collect()
        }
    }

    impl AlarmProvider for FakeSystem {
        fn set(&self, at: Timestamp) {
            *self.alarm.lock().unwrap() = Some(at);
        }

        fn cancel(&self) {
            *self.alarm.lock().unwrap() = None;
        }

        fn set_test_alarm(&self, at: Timestamp) {
            *self.test_alarm.lock().unwrap() = Some(at);
        }
    }

    impl NotificationProvider for FakeSystem {
        fn read_access(&self) -> NotificationAccess {
            *self.access.lock().unwrap()
        }

        fn request_access(&self) -> NotificationAccess {
            *self.access.lock().unwrap() = NotificationAccess::Inexact;
            NotificationAccess::Inexact
        }

        fn show(&self, content: &NotificationContent) -> bool {
            let is_shown = !self.blocked.lock().unwrap().contains(&content.channel);
            if is_shown {
                self.shown.lock().unwrap().push(content.clone());
            }
            is_shown
        }

        fn hide_all(&self) {
            self.shown.lock().unwrap().clear();
        }

        fn read_language(&self) -> String {
            "de-DE".into()
        }
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        device_log::DeviceState,
        household::MemberId,
        reminder::{
            DeviceReminders, NotificationChannel, PrivateTime, ReminderPreferences,
            USUAL_PREFERENCES,
        },
        task::DueTime,
        time_zone_conversion::TimeZoneConversion,
        visibility::Visibility,
    };

    use super::{test_data::FakeSystem, *};
    use crate::{
        dialog::{DueInput, RoutineInput, StepInput, TaskInput},
        routine_interactors::RoutineInteractors,
        setup_interactors::{SetupInteractors, test_data::*},
        task_interactors::TaskInteractors,
    };

    const HOUR: i64 = 3_600_000;

    struct Fixture {
        device: TestDevice,
        session: Session,
        setup: SetupInteractors,
        system: Arc<FakeSystem>,
        store: ReminderStore,
        interactors: ReminderInteractors,
        me: String,
    }

    /// A founded household whose reminders come at any hour.
    fn founded() -> Fixture {
        let device = TestDevice::new();
        let session = Session::default();
        let mut setup = device.launch_app(&session);
        setup.create_household(&draft(), PIN).unwrap();
        let system = FakeSystem::new();
        let folder = device.folder.path();
        let store = ReminderStore::new(HouseholdFileProvider::new(folder), device.keystore.clone());
        let interactors = ReminderInteractors::new(
            folder,
            session.clone(),
            unheard_queue(),
            SyncNotices::default(),
            store.clone(),
            system.clone(),
            system.clone(),
        );
        let me = tasks(folder, &session).show_tasks(crate::dialog::TaskFilter::All);
        let me = me.persons[0].person_id.clone();
        let preferences = ReminderPreferences {
            morning_summary_at: None,
            quiet_until: USUAL_PREFERENCES.quiet_from,
            ..USUAL_PREFERENCES
        };
        interactors
            .reminders
            .save_preferences(MemberId::parse(&me).unwrap(), &preferences)
            .unwrap();
        Fixture {
            device,
            session,
            setup,
            system,
            store,
            interactors,
            me,
        }
    }

    fn tasks(folder: &Path, session: &Session) -> TaskInteractors {
        let notices = SyncNotices::default();
        TaskInteractors::new(folder, session.clone(), unheard_queue(), notices)
    }

    fn in_hours(hours: i64) -> Timestamp {
        Timestamp {
            unix_millis: ClockProvider::read_clock().unix_millis + hours * HOUR,
        }
    }

    impl Fixture {
        fn add_task(&self, title: &str, at: Timestamp, visibility: Visibility) {
            let zone = ClockProvider::read_local_time().time_zone;
            let due = TimeZoneConversion::to_datetime(at, &zone).unwrap();
            let input = TaskInput {
                question: None,
                next_steps: Vec::new(),
                notes: String::new(),
                responsibility_id: None,
                title: title.into(),
                visibility,
                assignee: Some(self.me.clone()),
                person_ids: Vec::new(),
                due: Some(DueInput {
                    date: due.date(),
                    time: Some(due.time()),
                    rhythm: None,
                }),
            };
            let tasks = tasks(self.device.folder.path(), &self.session);
            tasks.create_task(input).unwrap();
        }

        /// Its only step began a moment ago.
        fn add_running_routine(&self, step: &str, member_id: &str) {
            let zone = ClockProvider::read_local_time().time_zone;
            let ends = Timestamp {
                unix_millis: ClockProvider::read_clock().unix_millis + 25 * 60_000,
            };
            let input = RoutineInput {
                title: "Evening".into(),
                goal_time: TimeZoneConversion::to_datetime(ends, &zone).unwrap().time(),
                time_zone: Some(zone),
                weekdays: (1..=7).collect(),
                steps: vec![StepInput {
                    step_id: None,
                    title: step.into(),
                    minutes: 30,
                    is_break: false,
                }],
                member_ids: vec![member_id.into()],
                person_ids: Vec::new(),
                lead_minutes: 15,
                holds_back: true,
                paused_until: None,
            };
            let folder = self.device.folder.path();
            let session = self.session.clone();
            let notices = SyncNotices::default();
            let routines = RoutineInteractors::new(folder, session, unheard_queue(), notices);
            routines.create_routine(input).unwrap();
        }

        /// As if this device had been off.
        fn miss(&self, hours: i64) {
            let now = in_hours(-hours);
            let begin = |_| ReminderHistory::begin(now);
            self.store.change(now, begin).unwrap();
        }

        fn alarm(&self) -> Option<Timestamp> {
            *self.system.alarm.lock().unwrap()
        }
    }

    #[test]
    fn the_alarm_is_set_to_the_next_task() {
        let fixture = founded();
        let at = in_hours(5);
        fixture.add_task("Laundry", at, Visibility::Shared);
        fixture.interactors.plan_reminders();
        let alarm = fixture.alarm().unwrap();
        assert!((alarm.unix_millis - at.unix_millis).abs() < 60_000);
        assert!(!fixture.interactors.send_reminders(AlarmKind::NextReminder));
        assert!(fixture.system.take_titles().is_empty());
        assert_eq!(fixture.alarm(), Some(alarm));
    }

    #[test]
    fn what_was_missed_comes_once_and_then_the_next_alarm() {
        let fixture = founded();
        fixture.miss(3);
        fixture.add_task("Laundry", in_hours(-1), Visibility::Shared);
        fixture.interactors.plan_reminders();
        assert!(fixture.alarm().unwrap() <= ClockProvider::read_clock());
        assert!(fixture.interactors.send_reminders(AlarmKind::NextReminder));
        assert_eq!(fixture.system.take_titles(), ["Noch offen: Laundry"]);
        assert!(fixture.alarm().unwrap() > in_hours(24));
        assert!(!fixture.interactors.send_reminders(AlarmKind::NextReminder));
        assert!(fixture.system.take_titles().is_empty());
    }

    #[test]
    fn a_task_waits_for_the_end_of_a_routine_and_is_remembered() {
        let fixture = founded();
        fixture.add_running_routine("Cook", &fixture.me);
        fixture.add_task("Laundry", in_hours(0), Visibility::Shared);
        let held = || fixture.store.load(in_hours(0)).unwrap().held.len();
        assert_eq!(held(), 0);
        fixture.interactors.plan_reminders();
        assert_eq!(held(), 1);
        fixture.interactors.send_reminders(AlarmKind::NextReminder);
        assert!(
            fixture
                .system
                .take_titles()
                .iter()
                .all(|title| !title.contains("Laundry"))
        );
        assert_eq!(held(), 1);
        assert!(fixture.alarm().unwrap() > ClockProvider::read_clock());
    }

    #[test]
    fn a_routine_reminds_whoever_carries_it_out_even_while_the_app_is_locked() {
        let partner = "5".repeat(32);
        for (carried_out_by_me, expected) in [(true, vec!["Jetzt: Cook"]), (false, vec![])] {
            let mut fixture = founded();
            fixture.miss(3);
            let who = if carried_out_by_me {
                &fixture.me
            } else {
                &partner
            };
            fixture.add_running_routine("Cook", who);
            fixture.setup.start();
            fixture.interactors.plan_reminders();
            let is_due = fixture.alarm().unwrap() <= ClockProvider::read_clock();
            assert_eq!(is_due, carried_out_by_me);
            let is_shown = fixture.interactors.send_reminders(AlarmKind::NextReminder);
            assert_eq!(is_shown, carried_out_by_me);
            assert_eq!(fixture.system.take_titles(), expected);
            // Once is enough.
            assert!(!fixture.interactors.send_reminders(AlarmKind::NextReminder));
        }
    }

    #[test]
    fn a_locked_app_reminds_of_something_private_without_its_title() {
        let mut fixture = founded();
        fixture.miss(3);
        fixture.add_task("Secret", in_hours(-1), Visibility::Private);
        fixture.add_task("Laundry", in_hours(-2), Visibility::Shared);
        fixture.interactors.plan_reminders();
        // The app starts again and nobody has typed the PIN.
        fixture.setup.start();
        assert!(fixture.interactors.send_reminders(AlarmKind::NextReminder));
        let shown = fixture.system.shown.lock().unwrap().clone();
        assert_eq!(shown[0].title, "2 Erinnerungen");
        let expected = ["Noch offen: Laundry", "Noch offen: privater Eintrag"];
        assert_eq!(shown[0].lines, expected);
    }

    #[test]
    fn an_open_private_area_does_not_show_more() {
        let fixture = founded();
        fixture.miss(3);
        fixture.add_task("Secret", in_hours(-1), Visibility::Private);
        fixture.interactors.send_reminders(AlarmKind::NextReminder);
        let titles = fixture.system.take_titles();
        assert_eq!(titles, ["Noch offen: privater Eintrag"]);
    }

    #[test]
    fn what_was_not_shown_comes_once_it_is_allowed() {
        let fixture = founded();
        fixture.miss(3);
        fixture.add_task("Laundry", in_hours(-1), Visibility::Shared);
        *fixture.system.blocked.lock().unwrap() = vec![NotificationChannel::Reminders];
        assert!(!fixture.interactors.send_reminders(AlarmKind::NextReminder));
        // It does not ring all the time meanwhile.
        assert!(fixture.alarm().unwrap() > in_hours(24));
        assert!(!fixture.interactors.send_reminders(AlarmKind::Test));
        fixture.system.blocked.lock().unwrap().clear();
        fixture.interactors.plan_reminders();
        assert!(fixture.alarm().unwrap() <= ClockProvider::read_clock());
        assert!(fixture.interactors.send_reminders(AlarmKind::NextReminder));
        assert_eq!(fixture.system.take_titles(), ["Noch offen: Laundry"]);
    }

    #[test]
    fn each_channel_is_remembered_on_its_own() {
        for blocked in [
            NotificationChannel::MorningSummary,
            NotificationChannel::Reminders,
        ] {
            let fixture = founded();
            let local_time = ClockProvider::read_local_time();
            // At any time of day it has come already.
            let preferences = ReminderPreferences {
                morning_summary_at: Some(jiff::civil::Time::midnight()),
                quiet_from: jiff::civil::Time::midnight(),
                quiet_until: jiff::civil::Time::midnight(),
                ..USUAL_PREFERENCES
            };
            let me = MemberId::parse(&fixture.me).unwrap();
            let reminders = &fixture.interactors.reminders;
            reminders.save_preferences(me, &preferences).unwrap();
            fixture.miss(25);
            fixture.add_task("Laundry", in_hours(-1), Visibility::Shared);
            *fixture.system.blocked.lock().unwrap() = vec![blocked];
            let is_summary = blocked == NotificationChannel::MorningSummary;
            let sent = fixture.interactors.send_reminders(AlarmKind::NextReminder);
            assert_eq!(sent, !is_summary);
            let sources = reminders.collect(&local_time).unwrap();
            let is_due = !ReminderSchedule::list_due(&sources, &local_time).is_empty();
            assert_eq!(is_due, is_summary);
        }
    }

    #[test]
    fn a_reminder_that_was_refused_outlasts_the_summary_beside_it() {
        let fixture = founded();
        let midnight = jiff::civil::Time::midnight();
        let preferences = ReminderPreferences {
            morning_summary_at: Some(midnight),
            quiet_from: midnight,
            quiet_until: midnight,
            event_lead_minutes: 720,
            ..USUAL_PREFERENCES
        };
        let me = MemberId::parse(&fixture.me).unwrap();
        let reminders = &fixture.interactors.reminders;
        reminders.save_preferences(me, &preferences).unwrap();
        // The evening of tomorrow, so that nothing depends on when this runs.
        let mut evening = ClockProvider::read_local_time();
        evening.today = evening.today.tomorrow().unwrap();
        let to_timestamp = |day, hour| {
            let due = DueTime {
                time: jiff::civil::time(hour, 0, 0, 0),
                time_zone: evening.time_zone.clone(),
            };
            TimeZoneConversion::to_timestamp(day, &due).unwrap()
        };
        evening.now = to_timestamp(evening.today, 20);
        // Due at noon.
        let tomorrow = evening.today.tomorrow().unwrap();
        let begins = to_timestamp(tomorrow, 0);
        let laundry = to_timestamp(evening.today, 10);
        fixture.add_task("Laundry", laundry, Visibility::Shared);
        let private = PrivateTime {
            date: tomorrow,
            at: Some(begins),
            ends: Some(Timestamp {
                unix_millis: begins.unix_millis + HOUR,
            }),
            is_event: true,
        };
        fixture
            .store
            .change(evening.now, |_| DeviceReminders {
                private_times: vec![private],
                ..ReminderHistory::begin(to_timestamp(ClockProvider::read_local_time().today, 0))
            })
            .unwrap();
        // Keeps the times from being read again.
        fixture.session.forget_private_area();
        *fixture.system.blocked.lock().unwrap() = vec![NotificationChannel::Reminders];
        let send = || fixture.interactors.send_due(&evening, "de");
        assert!(send());
        fixture.system.blocked.lock().unwrap().clear();
        assert_eq!(fixture.system.take_titles().len(), 1);
        assert!(send());
        assert_eq!(
            fixture.system.take_titles(),
            ["Privater Eintrag morgen um 00:00"]
        );
        assert!(!send());
    }

    #[test]
    fn the_alarm_stays_while_nothing_can_be_read() {
        let fixture = founded();
        fixture.interactors.plan_reminders();
        let alarm = fixture.alarm();
        assert!(alarm.is_some());
        let system = fixture.system.clone();
        let empty = TestDevice::new();
        let interactors = ReminderInteractors::new(
            empty.folder.path(),
            Session::default(),
            unheard_queue(),
            SyncNotices::default(),
            fixture.store.clone(),
            system.clone(),
            system.clone(),
        );
        interactors.plan_reminders();
        assert!(!interactors.send_reminders(AlarmKind::NextReminder));
        assert_eq!(fixture.alarm(), alarm);
        assert!(interactors.send_reminders(AlarmKind::Test));
        assert_eq!(system.take_titles(), ["Testerinnerung"]);
        // The record of this device cannot be read.
        let record = fixture.device.folder.path().join("reminders");
        std::fs::remove_file(&record).unwrap();
        std::fs::create_dir(&record).unwrap();
        fixture.interactors.plan_reminders();
        assert_eq!(fixture.alarm(), alarm);
    }

    #[test]
    fn a_removed_device_is_not_reminded_any_more() {
        let fixture = founded();
        fixture.miss(3);
        fixture.add_task("Secret", in_hours(-1), Visibility::Private);
        let record = fixture.device.folder.path().join("reminders");
        let mut known = fixture.session.read_known_devices();
        for (state, rings) in [
            (DeviceState::Suspended, true),
            (DeviceState::Removed, false),
        ] {
            known.access.devices[0].state = state;
            fixture.session.install_known_devices(known.clone());
            fixture.interactors.plan_reminders();
            assert_eq!(fixture.alarm().is_some(), rings);
            assert_eq!(record.exists(), rings);
            let sent = fixture.interactors.send_reminders(AlarmKind::NextReminder);
            assert_eq!(sent, rings);
            // What was shown before is gone, too.
            assert_eq!(fixture.system.shown.lock().unwrap().is_empty(), !rings);
        }
    }

    #[test]
    fn unreadable_preferences_count_as_the_usual_ones() {
        let fixture = founded();
        let me = MemberId::parse(&fixture.me).unwrap();
        let reminders = &fixture.interactors.reminders;
        let invalid = ReminderPreferences {
            event_lead_minutes: u16::MAX,
            ..USUAL_PREFERENCES
        };
        reminders.save_preferences(me, &invalid).unwrap();
        let usual = USUAL_PREFERENCES;
        assert_eq!(reminders.find_preferences(me), usual);
        let local_time = ClockProvider::read_local_time();
        let sources = reminders.collect(&local_time).unwrap();
        assert_eq!(sources.preferences, usual);
        assert_eq!((sources.me, sources.member_ids.len()), (me, 1));
    }
}
