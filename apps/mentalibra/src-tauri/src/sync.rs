//! Runs the sync in the background and tells the open page about it.
//!
//! The app and Android's background job live in the same process and share
//! one household. Two of them would overwrite each other's files.

use std::{
    path::Path,
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::Duration,
};

use mentalibra_core::job::JobTrigger;
use mentalibra_dav::{
    wake_provider::HttpsWakeProvider,
    web_file_provider::{HttpsFileProvider, WebFileProvider},
};
use mentalibra_household::{
    backup_interactors::BackupInteractors,
    dialog::{DeviceSummary, HouseholdSummary, SyncNoticeSummary},
    job_interactors::JobInteractors,
    job_queue::{JobQueue, JobRequests},
    pending_join_approval::PendingJoinApproval,
    recovery_interactors::RecoveryInteractors,
    reminder_interactors::ReminderInteractors,
    session::Session,
    setup_interactors::{SetupInteractors, StartOutcome},
    sync_interactors::SyncInteractors,
    sync_notices::SyncNotices,
    sync_queue::{SyncPauses, SyncQueue, SyncRequests, SyncTrigger},
    wake_interactors::WakeInteractors,
};
use mentalibra_store::{
    household_file_provider::HouseholdFileProvider, keystore_provider::KeystoreProvider,
    reminder_store::ReminderStore,
};
use mentalibra_sync::{
    rendezvous_provider::RendezvousProvider, sync_peer_provider::SyncPeerProvider,
};
use tauri::{AppHandle, Emitter, State};
#[cfg(windows)]
use tauri::{Manager, WebviewWindow};

use crate::{
    android_context::with_context,
    backup_folder_system::{SystemFolderDialog, folder_provider},
    device_system::DeviceSystem,
    interactors::SharedInteractors,
    reminder_system::ReminderSystem,
    wake_system::WakeSystem,
};

/// Long enough for several changes at once, short enough to be done before the
/// private area is locked again.
const PLAN_PAUSE: Duration = Duration::from_millis(200);

/// How long a lock waits for the reminders at most.
const LOCK_PAUSE: Duration = Duration::from_millis(500);

static HOUSEHOLD: OnceLock<SyncedHousehold> = OnceLock::new();

/// Missing while only the background job runs.
static PAGES: OnceLock<AppHandle> = OnceLock::new();

/// The household of this process and everything that keeps it in sync.
#[derive(Debug)]
pub struct SyncedHousehold {
    pub session: Session,
    pub sync_queue: SyncQueue,
    pub notices: SyncNotices,
    pub reminders: Arc<ReminderInteractors>,
    pub reminder_store: ReminderStore,
    pub reminder_system: Arc<ReminderSystem>,
    pub jobs: Arc<JobInteractors>,
    pub job_queue: JobQueue,
    pub wake: Arc<WakeInteractors>,
    /// The calendars that others offer.
    pub files: Arc<dyn WebFileProvider>,
    pub backup: Arc<BackupInteractors>,
    sync: Arc<SyncInteractors>,
    /// Android's one-time sync lets recovering devices in by itself.
    #[cfg(target_os = "android")]
    recovery: Arc<RecoveryInteractors>,
    /// Loading locks the household, so only one may do it at a time.
    loading: Mutex<()>,
    is_answering: AtomicBool,
}

impl SyncedHousehold {
    /// The one household of this process, kept in `folder`.
    pub fn shared(folder: &Path, keystore: KeystoreProvider) -> &'static Self {
        HOUSEHOLD.get_or_init(|| Self::new(folder, keystore))
    }

    fn new(folder: &Path, keystore: KeystoreProvider) -> Self {
        let session = Session::default();
        let (mut sync_queue, requests) = SyncQueue::new(SyncPauses::default());
        let plan_requests = sync_queue.listen(SyncPauses {
            after_change: PLAN_PAUSE,
            ..SyncPauses::default()
        });
        let notices = SyncNotices::default();
        let reminder_system = Arc::new(ReminderSystem::default());
        let reminder_store =
            ReminderStore::new(HouseholdFileProvider::new(folder), keystore.clone());
        let reminders = Arc::new(ReminderInteractors::new(
            folder,
            session.clone(),
            sync_queue.clone(),
            notices.clone(),
            reminder_store.clone(),
            reminder_system.clone(),
            reminder_system.clone(),
        ));
        let (job_queue, job_requests) = JobQueue::new();
        let after_sync = reminders.clone();
        let after_answer = job_queue.clone();
        let sync = Arc::new(SyncInteractors::new(
            folder,
            keystore.clone(),
            session.clone(),
            SyncPeerProvider::new(),
            sync_queue.clone(),
            notices.clone(),
            Arc::new(move |household| {
                with_context(|| after_sync.plan_reminders());
                announce(&household);
                after_answer.add(JobTrigger::Synced);
            }),
        ));
        let files: Arc<dyn WebFileProvider> = Arc::new(HttpsFileProvider::default());
        let jobs = Arc::new(JobInteractors::new(
            folder,
            session.clone(),
            sync_queue.clone(),
            notices.clone(),
            sync.partner_sync(),
            Arc::new(DeviceSystem),
            files.clone(),
        ));
        let wake = Arc::new(WakeInteractors::new(
            folder,
            keystore.clone(),
            session.clone(),
            sync_queue.clone(),
            notices.clone(),
            sync.wake_signals(),
            Arc::new(WakeSystem),
            Arc::new(HttpsWakeProvider::default()),
        ));
        // Lets in devices that hold the recovery sheet, also while locked.
        let recovery = Arc::new(RecoveryInteractors::new(
            folder,
            keystore.clone(),
            session.clone(),
            sync_queue.clone(),
            notices.clone(),
            RendezvousProvider::new(),
            PendingJoinApproval::default(),
            Arc::new(|_| {}),
        ));
        let backup = Arc::new(BackupInteractors::new(
            folder,
            keystore.clone(),
            session.clone(),
            sync_queue.clone(),
            notices.clone(),
            Arc::new(SystemFolderDialog),
            Arc::new(folder_provider(folder)),
        ));
        let (synced, wake_requests) = mpsc::channel();
        sync_in_background(
            sync.clone(),
            recovery.clone(),
            reminders.clone(),
            backup.clone(),
            job_queue.clone(),
            synced.clone(),
            requests,
        );
        work_in_background(jobs.clone(), synced, job_requests);
        wake_in_background(wake.clone(), wake_requests);
        plan_in_background(reminders.clone(), plan_requests);
        #[cfg(not(target_os = "android"))]
        remind_in_background(reminders.clone(), reminder_system.clone());
        Self {
            session,
            sync_queue,
            notices,
            reminders,
            reminder_store,
            reminder_system,
            jobs,
            job_queue,
            wake,
            files,
            backup,
            sync,
            #[cfg(target_os = "android")]
            recovery,
            loading: Mutex::default(),
            is_answering: AtomicBool::new(false),
        }
    }

    /// Looks for a household at the start of the app.
    pub fn start(&self, setup: &mut SetupInteractors) -> StartOutcome {
        let _loading = self.loading.lock().unwrap_or_else(PoisonError::into_inner);
        let outcome = setup.start();
        if matches!(outcome, StartOutcome::Locked) {
            self.start_syncing();
        }
        outcome
    }

    /// Once this device has a household: the others reach it from now on.
    pub fn start_syncing(&self) {
        self.is_answering.store(true, Ordering::Relaxed);
        self.sync.start_answering();
        self.sync_queue.add(SyncTrigger::Started);
        #[cfg(target_os = "android")]
        self.renew_wake_registration();
    }

    /// Asks the push service for the address again. Does not wait for it.
    #[cfg(target_os = "android")]
    fn renew_wake_registration(&self) {
        let wake = self.wake.clone();
        thread::spawn(move || {
            if let Err(error) = with_context(|| wake.renew_registration()) {
                eprintln!("the address to be woken at was not saved: {error}");
            }
        });
    }

    /// The push service has a new address for this phone, or none any more.
    #[cfg(target_os = "android")]
    pub fn update_wake_endpoint(&self, url: Option<String>) {
        if let Err(error) = with_context(|| self.wake.update_wake_endpoint(url)) {
            // The next start of the app asks for it again.
            eprintln!("the address to be woken at was not saved: {error}");
        }
        if let Some(app) = PAGES.get() {
            let _ = app.emit("wake-endpoint-updated", ());
        }
    }

    /// What keeps the devices from staying in sync right now.
    pub fn list_notices(&self) -> Vec<SyncNoticeSummary> {
        self.sync.list_notices()
    }

    /// Loads the household without any page, for example when an alarm rings.
    #[cfg(target_os = "android")]
    pub fn load(&self, setup: &mut SetupInteractors) {
        let _loading = self.loading.lock().unwrap_or_else(PoisonError::into_inner);
        // Already loaded if the app ran before. Loading again would lock it.
        if self.session.read_syncable_household().is_some() {
            return;
        }
        if matches!(setup.start(), StartOutcome::NoHousehold) {
            self.reminders.stop_reminders();
        }
    }

    /// Syncs the loaded household once and waits until it is done. Returns
    /// whether this device has one.
    #[cfg(target_os = "android")]
    pub fn sync_once(&self) -> bool {
        if !self.is_answering.swap(true, Ordering::Relaxed) {
            self.sync.start_answering();
        }
        self.sync.check_network();
        let synced = self.sync.sync_changes(SyncTrigger::Scheduled).is_some();
        // Now it is known what I put off elsewhere. Whoever is asked hears of
        // it right away: Android may stop the process after this.
        if with_context(|| self.reminders.ask_for_relief()) {
            self.sync.sync_changes(SyncTrigger::Changed);
        }
        // Android may stop the process right after this.
        self.jobs.run_due_jobs(JobTrigger::Scheduled);
        // This may be the only time today that anybody hears of a change.
        self.wake.wake_devices();
        // Also in case Android has lost the alarm.
        with_context(|| self.reminders.plan_reminders());
        // A device that waits with the recovery sheet also gets in from here.
        if let Some(device) = self.recovery.approve_by_recovery_sheet() {
            announce_recovered(&device);
        }
        // Last, because the folder may take its time.
        self.backup.back_up_if_due();
        synced
    }

    /// The times of private entries can only be read before the lock. A lock
    /// does not wait long for that.
    pub fn plan_before_lock() {
        let Some(household) = HOUSEHOLD.get() else {
            return;
        };
        let (planned, plans) = mpsc::channel();
        thread::spawn(move || {
            with_context(|| household.reminders.plan_reminders());
            planned.send(())
        });
        let _ = plans.recv_timeout(LOCK_PAUSE);
    }

    /// Called whenever Android has another network.
    #[cfg(target_os = "android")]
    pub fn check_network() {
        if let Some(household) = HOUSEHOLD.get() {
            household.sync.check_network();
        }
    }
}

#[tauri::command(async)]
pub fn list_sync_notices(
    app: AppHandle,
    interactors: State<'_, SharedInteractors>,
) -> Vec<SyncNoticeSummary> {
    interactors.run(&app, |interactors| interactors.list_sync_notices())
}

/// Passes what other devices bring on to the pages.
pub fn announce_to_pages(app: &AppHandle) {
    let _ = PAGES.set(app.clone());
}

/// Syncs and backs up whenever it is time, at least every quarter of an hour, for as long as the process runs. Does not block
/// the interactions of the pages.
fn sync_in_background(
    sync: Arc<SyncInteractors>,
    recovery: Arc<RecoveryInteractors>,
    reminders: Arc<ReminderInteractors>,
    backup: Arc<BackupInteractors>,
    job_queue: JobQueue,
    synced: Sender<()>,
    requests: SyncRequests,
) {
    thread::Builder::new()
        .name("sync-queue".into())
        .spawn(move || {
            while let Some(trigger) = requests.wait_for_next() {
                if let Some(household) = sync.sync_changes(trigger) {
                    // Now it is known what I put off elsewhere. The change
                    // itself asks for the next sync.
                    with_context(|| reminders.ask_for_relief());
                    with_context(|| reminders.plan_reminders());
                    announce(&household);
                }
                let _ = synced.send(());
                approve_in_background(recovery.clone());
                // First hear what the others have done already.
                job_queue.add(match trigger {
                    SyncTrigger::Started => JobTrigger::Started,
                    _ => JobTrigger::Synced,
                });
                backup.back_up_if_due();
            }
        })
        .expect("the system can start a thread");
}

/// Does the jobs that are up to this device, for as long as the process runs.
fn work_in_background(jobs: Arc<JobInteractors>, synced: Sender<()>, requests: JobRequests) {
    thread::Builder::new()
        .name("jobs".into())
        .spawn(move || {
            while let Some(triggers) = requests.wait_for_next() {
                for trigger in triggers {
                    jobs.run_due_jobs(trigger);
                }
                let _ = synced.send(());
                if let Some(app) = PAGES.get() {
                    let _ = app.emit("background-work-done", ());
                }
            }
        })
        .expect("the system can start a thread");
}

/// Wakes the phones that a sync could not reach, for as long as the process
/// runs. A push service that takes long holds up nobody.
fn wake_in_background(wake: Arc<WakeInteractors>, requests: Receiver<()>) {
    thread::Builder::new()
        .name("wake".into())
        .spawn(move || {
            let mut next_in = None;
            loop {
                let request = match next_in {
                    Some(pause) => requests.recv_timeout(pause),
                    None => requests.recv().map_err(|_| RecvTimeoutError::Disconnected),
                };
                if request == Err(RecvTimeoutError::Disconnected) {
                    break;
                }
                next_in = wake.wake_devices();
            }
        })
        .expect("the system can start a thread");
}

/// Sets the alarm again after every change, without waiting for a sync: that
/// takes long if no other device answers.
fn plan_in_background(reminders: Arc<ReminderInteractors>, requests: SyncRequests) {
    thread::Builder::new()
        .name("reminder-plan".into())
        .spawn(move || {
            while requests.wait_for_next().is_some() {
                with_context(|| reminders.plan_reminders());
            }
        })
        .expect("the system can start a thread");
}

/// Rings for as long as the process runs. On Android the system does.
#[cfg(not(target_os = "android"))]
fn remind_in_background(reminders: Arc<ReminderInteractors>, system: Arc<ReminderSystem>) {
    thread::Builder::new()
        .name("reminders".into())
        .spawn(move || {
            loop {
                reminders.send_reminders(system.wait_for_alarm());
            }
        })
        .expect("the system can start a thread");
}

/// The window of the app, for a dialog that belongs to it.
#[cfg(windows)]
pub fn find_window() -> Option<WebviewWindow> {
    PAGES.get()?.get_webview_window("main")
}

/// For whoever does not want to wait. Without a household nothing happens.
#[cfg(windows)]
pub fn sync_now() {
    if let Some(household) = HOUSEHOLD.get() {
        household.sync_queue.add(SyncTrigger::Requested);
    }
}

/// While the computer slept, nobody could reach it.
#[cfg(windows)]
pub fn sync_after_sleep() {
    if let Some(household) = HOUSEHOLD.get() {
        household.sync.check_network();
        household.sync_queue.add(SyncTrigger::NetworkAvailable);
    }
}

/// Brings the window to the front, also if it is minimized.
#[cfg(windows)]
pub fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// For whoever clicked on a reminder. Without a page the app starts there.
#[cfg(any(windows, target_os = "android"))]
pub fn open_today() {
    let Some(app) = PAGES.get() else {
        return;
    };
    #[cfg(windows)]
    show_window(app);
    let _ = app.emit("reminder-opened", ());
}

/// The pages may show an update that is ready.
pub fn announce_update() {
    if let Some(app) = PAGES.get() {
        let _ = app.emit("update-ready", ());
    }
}

/// The same name under which the app keeps its master key.
#[cfg(any(windows, target_os = "android"))]
pub fn app_identifier() -> String {
    let config: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json"))
        .expect("the configuration was read when the app was built");
    config["identifier"]
        .as_str()
        .expect("every app has an identifier")
        .to_owned()
}

/// Calls a device that may wait with the recovery sheet, without holding up
/// the next sync. A call that still runs makes this one end at once.
fn approve_in_background(recovery: Arc<RecoveryInteractors>) {
    let started = thread::Builder::new()
        .name("recovery-call".into())
        .spawn(move || {
            if let Some(device) = recovery.approve_by_recovery_sheet() {
                announce_recovered(&device);
            }
        });
    if let Err(error) = started {
        eprintln!("no call for a recovering device: {error}");
    }
}

fn announce_recovered(device: &DeviceSummary) {
    if let Some(app) = PAGES.get() {
        let _ = app.emit("device-recovered", device);
    }
}

fn announce(household: &HouseholdSummary) {
    if let Some(app) = PAGES.get() {
        // Without a page there is nothing to refresh.
        let _ = app.emit("household-synced", household);
    }
}
