//! What happens in the background.

use std::{
    path::Path,
    sync::{Arc, Mutex, PoisonError},
    time::Instant,
};

use mentalibra_core::{
    background_overview::BackgroundOverview,
    household_document_mapper::HouseholdDocumentMapper,
    job::{BackgroundSummary, DeviceName, JobName, JobTrigger},
    job_factory::JobFactory,
    visibility::Visibility,
};
use mentalibra_dav::{feed_file::FeedFile, web_file_provider::WebFileProvider};
use mentalibra_store::{area_store::AreaStore, household_file_provider::HouseholdFileProvider};
use tracing::warn;

use crate::{
    area_changes::AreaChanges, clock_provider::ClockProvider,
    device_capabilities::DeviceCapabilities, device_provider::DeviceProvider,
    dropped_calendars::DroppedCalendars, feed_sync::FeedSync, household_devices::HouseholdDevices,
    household_feeds::HouseholdFeeds, household_jobs::HouseholdJobs,
    imported_events::ImportedEvents, inbox_merge::InboxMerge, job_claims::JobClaims,
    job_execution::JobExecution, partner_sync::PartnerSync, private_import::PrivateImport,
    recent_runs::RecentRuns, sealed_inbox::SealedInbox, session::Session,
    sync_notices::SyncNotices, sync_queue::SyncQueue,
};

/// Another device could add any number of jobs.
const JOBS_PER_RUN: usize = 20;

/// Does the work that nobody has to watch, and shows how it went.
#[derive(Debug)]
pub struct JobInteractors {
    session: Session,
    dropped: DroppedCalendars,
    inbox_merge: InboxMerge,
    capabilities: DeviceCapabilities,
    jobs: HouseholdJobs,
    execution: JobExecution,
    recent_runs: RecentRuns,
    partner_sync: PartnerSync,
    /// On Android the app and its background job may both begin.
    running: Mutex<()>,
}

impl JobInteractors {
    /// Works on the household in `folder` that is loaded in `session`.
    pub fn new(
        folder: &Path,
        session: Session,
        sync_queue: SyncQueue,
        notices: SyncNotices,
        partner_sync: PartnerSync,
        device: Arc<dyn DeviceProvider>,
        files: Arc<dyn WebFileProvider>,
    ) -> Self {
        let areas = AreaStore::new(HouseholdFileProvider::new(folder));
        let changes = AreaChanges::new(session.clone(), areas, sync_queue, notices);
        let feeds = HouseholdFeeds::new(session.clone(), changes.clone());
        let inbox = SealedInbox::new(changes.clone());
        let events = ImportedEvents::new(changes.clone());
        let feed_sync = FeedSync::new(
            feeds.clone(),
            FeedFile::new(files),
            events.clone(),
            PrivateImport::new(changes.clone()),
        );
        let claims = JobClaims::new(session.clone(), changes.clone(), partner_sync.clone());
        Self {
            dropped: DroppedCalendars::new(changes.clone()),
            inbox_merge: InboxMerge::new(session.clone(), feeds, inbox, events),
            capabilities: DeviceCapabilities::new(session.clone(), changes, device),
            jobs: HouseholdJobs::new(session.clone()),
            execution: JobExecution::new(claims, feed_sync),
            recent_runs: RecentRuns::default(),
            partner_sync,
            session,
            running: Mutex::default(),
        }
    }

    /// Does what is up to this device, one job after the other. Also works
    /// while the app is locked.
    pub fn run_due_jobs(&self, trigger: JobTrigger) {
        let _running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        // Before the jobs: whatever does not match is fetched right away.
        self.merge_inbox();
        let now = ClockProvider::read_clock();
        let Some(status) = self.capabilities.publish(now) else {
            return;
        };
        let mut has_results = false;
        let looked_at = Instant::now();
        let mut due_jobs = self.jobs.list_due(trigger, &status, now);
        // Before the limit: jobs that rest must not keep the others waiting.
        due_jobs.retain(|due| !self.recent_runs.is_too_soon(due, trigger, looked_at));
        for due in due_jobs.into_iter().take(JOBS_PER_RUN) {
            // Also if it comes to nothing: a claim that is lost again and
            // again must not keep this device busy.
            self.recent_runs.add(&due, Instant::now());
            has_results |= self.execution.run(&due);
        }
        self.merge_inbox();
        if has_results {
            // Otherwise the others do it again once the claim has run out.
            self.partner_sync.run();
        }
    }

    /// Takes over what private calendars have brought, and removes what is
    /// left of those that are gone. Nothing private happens unless the private
    /// area is open. Does not wait for a job that is running.
    pub fn merge_inbox(&self) {
        self.dropped.remove();
        if let Err(error) = self.inbox_merge.run(ClockProvider::read_clock()) {
            warn!("the events of private calendars have to wait: {error}");
        }
    }

    /// Private calendars have no name while their area is closed.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn show_background_work(&self) -> BackgroundSummary {
        let open = self.session.read_open_household();
        let access = self.session.read_known_devices().access;
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        let devices = access.devices.iter().filter_map(|device| {
            let device_id = device.device_id;
            let name = HouseholdDevices::find_name(&access, &household, device_id)?;
            Some(DeviceName { device_id, name })
        });
        let devices: Vec<_> = devices.collect();
        let is_private_area_open = self.session.is_private_area_open();
        let mut feeds = HouseholdFeeds::list_from(&open);
        feeds.retain(|feed| is_private_area_open || feed.visibility == Visibility::Shared);
        let feeds = feeds.into_iter();
        let names = feeds.filter_map(|feed| {
            Some(JobName {
                job_id: JobFactory::find_feed_job(feed.feed_id),
                area_id: HouseholdFeeds::find_area(&open, feed.visibility)?,
                name: feed.name,
            })
        });
        let names: Vec<_> = names.collect();
        let (jobs, statuses) = HouseholdJobs::list(open);
        let now = ClockProvider::read_clock();
        BackgroundOverview::build(&jobs, &statuses, &devices, &names, now)
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        event::{BusyReason, Event, EventSource, EventTime},
        event_document_mapper::EventDocumentMapper,
        event_draft::{EventEntry, EventVisibility},
        feed::Feed,
        feed_document_mapper::FeedDocumentMapper,
        household::{EventId, FeedId, Timestamp},
        job::{BackgroundRow, BackgroundState, DueJob, JobEntry, JobOutcome},
        job_document_mapper::JobDocumentMapper,
        server_problem::ServerProblem,
    };
    use mentalibra_dav::web_file_provider::test_data::MemoryFiles;
    use mentalibra_store::keys::KeyedArea;
    use mentalibra_sync::sync_peer_provider::test_data::{loopback_peers, try_for_a_while};

    use super::*;
    use crate::{
        feed_interactors::test_data::*, household_events::ChangeEventOutcome,
        household_invitation_rules::HouseholdInvitationPurpose,
        sync_interactors::test_data::TestHome,
    };

    struct Fixture {
        home: TestHome,
        files: Arc<MemoryFiles>,
        jobs: JobInteractors,
    }

    /// A household with a feed that was never loaded.
    fn subscribed() -> Fixture {
        let home = TestHome::founded(loopback_peers(1).remove(0));
        let files = Arc::new(MemoryFiles::default());
        feeds(&home, files.clone())
            .save_feed(feed("Club", LINK))
            .unwrap();
        Fixture {
            jobs: jobs(&home, files.clone()),
            files,
            home,
        }
    }

    impl Fixture {
        fn load_again(&self) -> BackgroundState {
            let job_id = find_job_id(&self.home);
            self.jobs.run_due_jobs(JobTrigger::Requested(job_id));
            self.show().state
        }

        fn show(&self) -> BackgroundRow {
            self.jobs.show_background_work().rows.remove(0)
        }

        fn load(&self, events: &[&str]) -> Vec<String> {
            put(&self.files, events);
            assert_eq!(self.load_again(), BackgroundState::Fine);
            list_titles(&self.home)
        }
    }

    fn change(home: &TestHome, change: impl FnOnce(&mut KeyedArea)) {
        let (mut area, _) = home.open_areas();
        change(&mut area);
        home.changes().commit(area).unwrap();
    }

    #[test]
    fn a_feed_is_loaded_when_it_is_due_and_not_before() {
        let fixture = subscribed();
        put(&fixture.files, &["Training"]);
        let before = fixture.show();
        assert_eq!(before.name.as_deref(), Some("Club"));
        assert_eq!((before.last_success_at, before.device_name), (None, None));
        fixture.jobs.run_due_jobs(JobTrigger::Scheduled);
        assert_eq!(list_titles(&fixture.home), ["Training"]);
        let after = fixture.show();
        assert!(after.last_success_at.is_some() && after.device_name.is_some());
        assert!(after.next_run_at > before.next_run_at);

        put(&fixture.files, &["Match"]);
        fixture.jobs.run_due_jobs(JobTrigger::Started);
        assert_eq!(list_titles(&fixture.home), ["Training"]);
    }

    #[test]
    fn the_calendar_shows_what_the_feed_has_now() {
        let fixture = subscribed();
        assert_eq!(
            fixture.load(&["1=Training", "2=Match"]),
            ["Match", "Training"]
        );
        assert_eq!(
            fixture.load(&["1=Practice", "3=Party"]),
            ["Party", "Practice"]
        );
        let event = list_events(&fixture.home).remove(0);
        assert_eq!(event.feed_name.as_deref(), Some("Club"));
        assert!(!event.can_edit);
        let calendar = calendar(&fixture.home);
        let missing = ChangeEventOutcome::Missing;
        assert_eq!(calendar.delete_event(&event.key).unwrap(), missing);
        assert_eq!(calendar.restore_event(&event.key).unwrap(), missing);
        assert_eq!(list_events(&fixture.home).len(), 2);
    }

    #[test]
    fn whatever_goes_wrong_the_events_stay() {
        let fixture = subscribed();
        fixture.load(&["Training"]);
        for (file, problem) in [
            (
                Err(ServerProblem::Refused(404)),
                ServerProblem::Refused(404),
            ),
            (Ok("<html>Sign in</html>"), ServerProblem::Unreadable),
        ] {
            fixture.files.put(LINK, file);
            let state = BackgroundState::Problem(JobOutcome::Failed(problem));
            assert_eq!(fixture.load_again(), state);
            assert_eq!(list_titles(&fixture.home), ["Training"]);
        }
        let many: Vec<_> = (0..2_001).map(|number| number.to_string()).collect();
        let many: Vec<_> = many.iter().map(String::as_str).collect();
        put(&fixture.files, &many);
        let too_large = JobOutcome::Failed(ServerProblem::TooLarge);
        assert_eq!(fixture.load_again(), BackgroundState::Problem(too_large));
        assert_eq!(list_titles(&fixture.home), ["Training"]);
    }

    #[test]
    fn a_feed_is_empty_only_if_it_is_so_twice_in_a_row() {
        let fixture = subscribed();
        for events in [&["Training"][..], &[], &["Training"], &[]] {
            assert_eq!(fixture.load(events), ["Training"]);
        }
        assert_eq!(fixture.load(&[]), Vec::<String>::new());
    }

    #[test]
    fn nothing_vanishes_while_parts_cannot_be_read() {
        let fixture = subscribed();
        fixture.load(&["Training", "Match"]);
        let broken = "BEGIN:VEVENT\nUID:Match\nEND:VEVENT\n".repeat(20);
        let file = file(&["Party"]).replace("END:VCAL", &format!("{broken}END:VCAL"));
        fixture.files.put(LINK, Ok(&file));
        let state = BackgroundState::Problem(JobOutcome::Succeeded(20));
        assert_eq!(fixture.load_again(), state);
        assert_eq!(list_titles(&fixture.home), ["Match", "Party", "Training"]);
    }

    /// Something happens while the file is on its way.
    #[derive(Debug)]
    struct SlowFiles {
        files: Arc<MemoryFiles>,
        feeds: crate::feed_interactors::FeedInteractors,
        /// The name it gets, or none if it is removed.
        meanwhile: Mutex<Option<Option<&'static str>>>,
    }

    impl WebFileProvider for SlowFiles {
        fn load(&self, url: &url::Url) -> Result<Vec<u8>, ServerProblem> {
            let file = self.files.load(url);
            let feed_id = self.feeds.show_feeds().feeds[0].feed_id.clone();
            match self.meanwhile.lock().unwrap().take() {
                Some(Some(name)) => {
                    let mut draft = feed(name, LINK);
                    draft.feed_id = FeedId::parse(&feed_id);
                    self.feeds.save_feed(draft).unwrap();
                }
                Some(None) => {
                    self.feeds.remove_feed(&feed_id).unwrap();
                }
                None => {}
            }
            file
        }
    }

    fn slow_jobs(fixture: &Fixture, meanwhile: Option<&'static str>) -> JobInteractors {
        let files = SlowFiles {
            files: fixture.files.clone(),
            feeds: feeds(&fixture.home, fixture.files.clone()),
            meanwhile: Mutex::new(Some(meanwhile)),
        };
        jobs(&fixture.home, Arc::new(files))
    }

    #[test]
    fn a_feed_removed_while_it_is_loaded_leaves_nothing_behind() {
        let fixture = subscribed();
        put(&fixture.files, &["Training"]);
        slow_jobs(&fixture, None).run_due_jobs(JobTrigger::Synced);
        assert_eq!(list_titles(&fixture.home), Vec::<String>::new());
        assert_eq!(fixture.jobs.show_background_work().rows, []);
    }

    #[test]
    fn a_feed_changed_while_it_is_loaded_is_loaded_once_more() {
        let fixture = subscribed();
        put(&fixture.files, &["Training"]);
        let jobs = slow_jobs(&fixture, Some("Sports"));
        jobs.run_due_jobs(JobTrigger::Synced);
        assert_eq!(list_titles(&fixture.home), Vec::<String>::new());
        jobs.run_due_jobs(JobTrigger::Synced);
        assert_eq!(list_titles(&fixture.home), ["Training"]);
    }

    /// The clock of the other device is a year ahead, or it is not honest.
    #[test]
    fn a_wrong_clock_elsewhere_does_not_keep_this_device_busy() {
        let fixture = subscribed();
        put(&fixture.files, &["Training"]);
        fixture.jobs.run_due_jobs(JobTrigger::Scheduled);
        let plan_nonsense = || {
            let (area, _) = fixture.home.open_areas();
            let job = JobDocumentMapper::list(&area.document).remove(0).job;
            let mut result = job.last_run.unwrap();
            result.finished_at.unix_millis += 1_000;
            result.next_run_at.unix_millis += 365 * 86_400_000;
            let document = JobDocumentMapper::write_result(area.document, job.job_id, &result);
            let area = KeyedArea { document, ..area };
            fixture.home.changes().commit(area).unwrap();
            result
        };
        let nonsense = plan_nonsense();
        fixture.jobs.run_due_jobs(JobTrigger::Synced);
        let last_run = || {
            let family = fixture.home.open_areas().0.document;
            JobDocumentMapper::list(&family).remove(0).job.last_run
        };
        assert_eq!(last_run(), Some(nonsense.clone()), "not again so soon");
        let feed_id =
            FeedDocumentMapper::list(&fixture.home.open_areas().0.document, Visibility::Shared)[0]
                .feed_id;
        let job_id = JobFactory::find_feed_job(feed_id);
        fixture.jobs.run_due_jobs(JobTrigger::Requested(job_id));
        assert_ne!(last_run(), Some(nonsense), "somebody waits for it");
    }

    #[test]
    fn jobs_that_rest_do_not_keep_the_others_waiting() {
        let home = TestHome::founded(loopback_peers(1).remove(0));
        let files = Arc::new(MemoryFiles::default());
        for number in 0..45 {
            let name = number.to_string();
            feeds(&home, files.clone())
                .save_feed(feed(&name, &format!("{LINK}{number}")))
                .unwrap();
        }
        let list = || {
            let family = home.open_areas().0.document;
            let mut jobs = JobDocumentMapper::list(&family);
            jobs.sort_by_key(|entry| entry.job.next_run_at);
            jobs
        };
        let count_done = || {
            let jobs = list().into_iter();
            jobs.filter(|entry| entry.job.last_run.is_some()).count()
        };
        let jobs = jobs(&home, files);
        for JobEntry { job, area_id } in list().into_iter().take(20) {
            jobs.recent_runs
                .add(&DueJob { job, area_id }, Instant::now());
        }
        for expected in [20, 25, 25] {
            jobs.run_due_jobs(JobTrigger::Scheduled);
            assert_eq!(count_done(), expected);
        }
    }

    #[test]
    fn a_locked_app_loads_feeds_too() {
        let fixture = subscribed();
        put(&fixture.files, &["Training"]);
        let mut app = fixture.home.device.launch_app(&fixture.home.session);
        app.start();
        assert!(!fixture.home.session.is_open());
        fixture.jobs.run_due_jobs(JobTrigger::Scheduled);
        let open = fixture.home.session.read_syncable_household().unwrap();
        let family = open.into_family_area().document;
        let job = JobDocumentMapper::list(&family).remove(0).job;
        assert_eq!(job.last_run.unwrap().outcome, JobOutcome::Succeeded(0));
    }

    /// A phone and a laptop of the same person, both reachable.
    #[test]
    fn what_one_device_loads_shows_on_the_other_and_is_not_loaded_again() {
        let mut peers = loopback_peers(2).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let own = HouseholdInvitationPurpose::OwnDevice;
        let laptop = phone.invite(peers.next().unwrap(), own);
        phone.sync.start_answering();
        laptop.sync.start_answering();
        let files = Arc::new(MemoryFiles::default());
        put(&files, &["Training"]);
        let on_phone = feeds(&phone, files.clone());
        on_phone.save_feed(feed("Club", LINK)).unwrap();
        phone.sync_until(|| laptop.session.is_open() && has_feed(&laptop));

        jobs(&laptop, files.clone()).run_due_jobs(JobTrigger::Synced);
        // The others hear of it at once.
        try_for_a_while(|| (list_titles(&phone) == ["Training"]).then_some(())).unwrap();
        put(&files, &["Match"]);
        jobs(&phone, files.clone()).run_due_jobs(JobTrigger::Started);
        assert_eq!(list_titles(&phone), ["Training"]);

        // Removed here, while the other one has just found something new.
        let feed_id = on_phone.show_feeds().feeds[0].feed_id.clone();
        on_phone.remove_feed(&feed_id).unwrap();
        let requested = JobTrigger::Requested(find_job_id(&laptop));
        laptop.jobs_without_partners(files.clone(), requested);
        assert_eq!(list_titles(&laptop), ["Match"]);
        phone.sync_until(|| !has_feed(&laptop) && list_titles(&phone) == ["Match"]);
        jobs(&phone, files).run_due_jobs(JobTrigger::Synced);
        assert_eq!(list_titles(&phone), Vec::<String>::new());
    }

    fn has_feed(home: &TestHome) -> bool {
        let (family, _) = home.open_areas();
        !FeedDocumentMapper::list(&family.document, Visibility::Shared).is_empty()
    }

    impl JobInteractors {
        /// Whether there is a result.
        pub(crate) fn run_job(&self, due: &DueJob) -> bool {
            self.execution.run(due)
        }
    }

    impl TestHome {
        /// As if no other device could be reached.
        pub(crate) fn jobs_without_partners(&self, files: Arc<MemoryFiles>, trigger: JobTrigger) {
            let apart = TestHome::new(loopback_peers(1).remove(0));
            let mut jobs = jobs(self, files.clone());
            jobs.partner_sync = apart.sync.partner_sync();
            jobs.execution = JobExecution::new(
                JobClaims::new(
                    self.session.clone(),
                    self.changes(),
                    apart.sync.partner_sync(),
                ),
                FeedSync::new(
                    HouseholdFeeds::new(self.session.clone(), self.changes()),
                    FeedFile::new(files),
                    ImportedEvents::new(self.changes()),
                    PrivateImport::new(self.changes()),
                ),
            );
            jobs.run_due_jobs(trigger);
        }
    }

    /// What a changed app on another device could write.
    #[test]
    fn a_hostile_device_cannot_make_this_one_call_the_router() {
        let fixture = subscribed();
        let feed_id = FeedId::from_bytes([1; 16]);
        change(&fixture.home, |area| {
            let feed = Feed {
                feed_id,
                visibility: Visibility::Shared,
                name: "Router".into(),
                url: "https://192.168.1.1/restart".into(),
                person_ids: std::collections::BTreeSet::new(),
                is_reminding: false,
                was_empty: false,
                loaded_version: None,
            };
            let job = JobFactory::create_for_feed(feed_id, Timestamp { unix_millis: 0 });
            let document = FeedDocumentMapper::write(area.document.clone(), &feed);
            area.document = JobDocumentMapper::write(document, &job);
        });
        fixture.jobs.run_due_jobs(JobTrigger::Synced);
        let rows = fixture.jobs.show_background_work().rows;
        let router = rows
            .iter()
            .find(|row| row.name.as_deref() == Some("Router"));
        let refused = JobOutcome::Failed(ServerProblem::AddressNotAllowed);
        assert_eq!(router.unwrap().state, BackgroundState::Problem(refused));
    }

    #[test]
    fn events_and_jobs_of_a_feed_that_never_was_are_cleaned_up() {
        let fixture = subscribed();
        let today = ClockProvider::read_local_time().today;
        let nowhere = FeedId::from_bytes([1; 16]);
        change(&fixture.home, |area| {
            let entry = EventEntry {
                event: Event {
                    event_id: EventId::from_bytes([1; 16]),
                    source: EventSource::Feed(nowhere),
                    title: "Cannot be deleted".into(),
                    place: None,
                    time: EventTime::AllDay {
                        first_day: today,
                        last_day: today,
                    },
                    recurrence: None,
                    excluded_days: std::collections::BTreeSet::new(),
                    series: None,
                    continues: None,
                    person_ids: std::collections::BTreeSet::new(),
                    busy_id: None,
                    busy_reason: BusyReason::BusyOnly,
                    created_at: Timestamp { unix_millis: 0 },
                    trashed_at: None,
                },
                visibility: EventVisibility::Shared,
            };
            let job = JobFactory::create_for_feed(nowhere, Timestamp { unix_millis: 0 });
            let document = EventDocumentMapper::write(area.document.clone(), &entry);
            area.document = JobDocumentMapper::write(document, &job);
        });
        let event = list_events(&fixture.home).remove(0);
        assert_eq!(event.feed_name, None);
        let deleted = calendar(&fixture.home).delete_event(&event.key).unwrap();
        assert_eq!(deleted, ChangeEventOutcome::Missing);
        assert_eq!(fixture.jobs.show_background_work().rows.len(), 2);
        put(&fixture.files, &["Training"]);
        fixture.jobs.run_due_jobs(JobTrigger::Synced);
        assert_eq!(list_titles(&fixture.home), ["Training"]);
        assert_eq!(fixture.jobs.show_background_work().rows.len(), 1);
    }

    #[test]
    fn nothing_happens_without_a_household() {
        let home = TestHome::new(loopback_peers(1).remove(0));
        let files = Arc::new(MemoryFiles::default());
        jobs(&home, files).run_due_jobs(JobTrigger::Started);
        assert!(home.session.read_syncable_household().is_none());
    }
}
