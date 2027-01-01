//! Gives the commands access to the interactors.

use std::{
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    thread,
};

use mentalibra_core::job::{BackgroundSummary, JobTrigger};
use mentalibra_household::{
    area_access_interactors::AreaAccessInteractors,
    backup_interactors::BackupInteractors,
    birthday_interactors::BirthdayInteractors,
    calendar_interactors::CalendarInteractors,
    dialog::SyncNoticeSummary,
    feed_interactors::FeedInteractors,
    household_interactors::HouseholdInteractors,
    list_interactors::ListInteractors,
    pairing_interactors::PairingInteractors,
    private_interactors::PrivateInteractors,
    recovery_interactors::RecoveryInteractors,
    recovery_notice_interactors::RecoveryNoticeInteractors,
    responsibility_interactors::ResponsibilityInteractors,
    restore_interactors::RestoreInteractors,
    routine_interactors::RoutineInteractors,
    run_interactors::RunInteractors,
    settings_interactors::SettingsInteractors,
    setup_interactors::{SetupInteractors, StartOutcome},
    size_interactors::SizeInteractors,
    sync_queue::SyncTrigger,
    task_interactors::TaskInteractors,
    today_interactors::TodayInteractors,
    vault_interactors::VaultInteractors,
    wake_interactors::WakeInteractors,
    week_plan_interactors::WeekPlanInteractors,
};
use mentalibra_sync::rendezvous_provider::RendezvousProvider;
use tauri::{AppHandle, Manager};

use crate::{
    android_context::{system_keystore, with_context},
    autostart_system::AutostartSystem,
    pairing::pairing_listeners,
    sync::{SyncedHousehold, announce_to_pages},
};

/// The interactors of every page, sharing one session.
#[derive(Debug)]
pub struct Interactors {
    pub setup: SetupInteractors,
    pub recovery: RecoveryInteractors,
    pub recovery_notices: RecoveryNoticeInteractors,
    pub restore: RestoreInteractors,
    pub private: PrivateInteractors,
    pub vault: VaultInteractors,
    pub pairing: PairingInteractors,
    pub household: HouseholdInteractors,
    pub calendar: CalendarInteractors,
    pub feeds: FeedInteractors,
    pub lists: ListInteractors,
    pub responsibilities: ResponsibilityInteractors,
    pub routines: RoutineInteractors,
    pub birthdays: BirthdayInteractors,
    pub sizes: SizeInteractors,
    pub week_plan: WeekPlanInteractors,
    pub runs: RunInteractors,
    pub tasks: TaskInteractors,
    pub today: TodayInteractors,
    pub settings: SettingsInteractors,
    pub wake: Arc<WakeInteractors>,
    synced: &'static SyncedHousehold,
}

impl Interactors {
    fn new(app: &AppHandle) -> Self {
        let folder = app
            .path()
            .app_local_data_dir()
            .expect("the system names a folder for app data")
            .join("household");
        let keystore = system_keystore(&app.config().identifier);
        announce_to_pages(app);
        let household = SyncedHousehold::shared(&folder, keystore.clone());
        let session = household.session.clone();
        let listeners = pairing_listeners(app);
        let on_join_answer = listeners.on_join_answer.clone();
        let pairing = PairingInteractors::new(
            &folder,
            keystore.clone(),
            session.clone(),
            RendezvousProvider::new(),
            household.sync_queue.clone(),
            household.notices.clone(),
            listeners,
        );
        Self {
            setup: SetupInteractors::new(&folder, keystore.clone(), session.clone()),
            recovery: RecoveryInteractors::new(
                &folder,
                keystore.clone(),
                session.clone(),
                household.sync_queue.clone(),
                household.notices.clone(),
                RendezvousProvider::new(),
                pairing.pending_join_approval(),
                on_join_answer,
            ),
            recovery_notices: RecoveryNoticeInteractors::new(
                &folder,
                keystore.clone(),
                session.clone(),
            ),
            restore: RestoreInteractors::new(
                &folder,
                keystore.clone(),
                session.clone(),
                household.sync_queue.clone(),
                household.notices.clone(),
            ),
            private: PrivateInteractors::new(&folder, keystore.clone(), session.clone()),
            vault: VaultInteractors::new(&folder, keystore, session),
            pairing,
            household: HouseholdInteractors::new(
                &folder,
                household.session.clone(),
                household.sync_queue.clone(),
                household.notices.clone(),
            ),
            calendar: CalendarInteractors::new(
                &folder,
                household.session.clone(),
                household.sync_queue.clone(),
                household.notices.clone(),
            ),
            feeds: FeedInteractors::new(
                &folder,
                household.session.clone(),
                household.sync_queue.clone(),
                household.notices.clone(),
                household.files.clone(),
            ),
            lists: ListInteractors::new(
                &folder,
                household.session.clone(),
                household.sync_queue.clone(),
                household.notices.clone(),
            ),
            responsibilities: ResponsibilityInteractors::new(
                &folder,
                household.session.clone(),
                household.sync_queue.clone(),
                household.notices.clone(),
            ),
            routines: RoutineInteractors::new(
                &folder,
                household.session.clone(),
                household.sync_queue.clone(),
                household.notices.clone(),
            ),
            birthdays: BirthdayInteractors::new(
                &folder,
                household.session.clone(),
                household.sync_queue.clone(),
                household.notices.clone(),
            ),
            sizes: SizeInteractors::new(
                &folder,
                household.session.clone(),
                household.sync_queue.clone(),
                household.notices.clone(),
            ),
            week_plan: WeekPlanInteractors::new(
                &folder,
                household.session.clone(),
                household.sync_queue.clone(),
                household.notices.clone(),
            ),
            runs: RunInteractors::new(
                &folder,
                household.session.clone(),
                household.sync_queue.clone(),
                household.notices.clone(),
            ),
            tasks: TaskInteractors::new(
                &folder,
                household.session.clone(),
                household.sync_queue.clone(),
                household.notices.clone(),
            ),
            today: TodayInteractors::new(
                &folder,
                household.session.clone(),
                household.sync_queue.clone(),
                household.notices.clone(),
            ),
            settings: SettingsInteractors::new(
                &folder,
                household.session.clone(),
                household.sync_queue.clone(),
                household.notices.clone(),
                household.reminder_store.clone(),
                household.reminder_system.clone(),
                household.reminder_system.clone(),
                Arc::new(AutostartSystem::new(app.clone())),
            ),
            wake: household.wake.clone(),
            synced: household,
        }
    }

    /// Looks for a household at the start of the app.
    pub fn start(&mut self) -> StartOutcome {
        self.synced.start(&mut self.setup)
    }

    /// Once this device has a household: the others reach it from now on.
    pub fn start_syncing(&self) {
        self.synced.start_syncing();
    }

    /// What keeps the devices from staying in sync right now.
    pub fn list_sync_notices(&self) -> Vec<SyncNoticeSummary> {
        self.synced.list_notices()
    }

    /// What this device and the others do in the background.
    pub fn show_background_work(&self) -> BackgroundSummary {
        self.synced.jobs.show_background_work()
    }

    /// Never waits.
    pub fn request_job(&self, trigger: JobTrigger) {
        self.synced.job_queue.add(trigger);
    }

    /// Backups take long, and so does choosing a folder. Neither may hold up
    /// the other pages.
    pub fn share_backup(&self) -> Arc<BackupInteractors> {
        self.synced.backup.clone()
    }

    /// Sets the alarm again.
    pub fn plan_reminders(&self) {
        with_context(|| self.synced.reminders.plan_reminders());
    }

    /// Removes what an earlier run left behind, once the private area is open,
    /// and gets that area ready for the backups.
    pub fn tidy_up(&self) {
        self.calendar.tidy_up();
        self.tasks.tidy_up();
        self.synced.backup.refresh_personal_key();
    }

    /// What private calendars have brought. The page does not wait for it: a
    /// sync tells it once something is new.
    pub fn merge_inbox(&self) {
        let jobs = self.synced.jobs.clone();
        thread::spawn(move || jobs.merge_inbox());
    }

    /// After unlocking there is more to sync than before.
    pub fn sync_after_unlocking(&self) {
        self.tidy_up();
        self.synced.sync_queue.add(SyncTrigger::Started);
    }
}

/// Creates the interactors on first use: only then is the app fully
/// initialized on every platform. Runs one interaction at a time.
#[derive(Debug, Default)]
pub struct SharedInteractors {
    interactors: Mutex<Option<Interactors>>,
    area_access: OnceLock<AreaAccessInteractors>,
}

impl SharedInteractors {
    pub fn run<T>(&self, app: &AppHandle, interaction: impl FnOnce(&mut Interactors) -> T) -> T {
        let mut interactors: MutexGuard<'_, _> = self
            .interactors
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let interactors = interactors.get_or_insert_with(|| Interactors::new(app));
        self.area_access
            .get_or_init(|| AreaAccessInteractors::new(interactors.synced.session.clone()));
        interaction(interactors)
    }

    /// Locks must reach the session even while an interaction is running.
    pub fn area_access(&self) -> Option<&AreaAccessInteractors> {
        self.area_access.get()
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_household::session::Session;

    use super::*;

    #[test]
    fn area_access_is_available_while_an_interaction_holds_the_mutex() {
        let session = Session::default();
        let interactors = SharedInteractors::default();
        interactors
            .area_access
            .set(AreaAccessInteractors::new(session.clone()))
            .unwrap();
        let _interaction = interactors.interactors.lock().unwrap();

        let access = interactors.area_access().unwrap();
        let before = access.lock_generation();
        access.lock_vault();
        assert_eq!(session.lock_generation(), before + 1);
        access.lock_private_area();
        assert_eq!(session.lock_generation(), before + 2);
    }
}
