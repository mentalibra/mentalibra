//! Taking over what waited in the inbox.

use mentalibra_core::{
    household::Timestamp, import_batch_factory::ImportBatchFactory, inbox::CurrentEntry,
    inbox_rules::InboxRules,
};
use mentalibra_store::save_error::SaveError;

use crate::{
    household_feeds::HouseholdFeeds, imported_events::ImportedEvents, sealed_inbox::SealedInbox,
    session::Session,
};

/// Brings the events of private feeds from the inbox into the private area.
/// Several devices, or several threads, may do it at the same time.
#[derive(Debug)]
pub struct InboxMerge {
    session: Session,
    feeds: HouseholdFeeds,
    inbox: SealedInbox,
    events: ImportedEvents,
}

impl InboxMerge {
    pub const fn new(
        session: Session,
        feeds: HouseholdFeeds,
        inbox: SealedInbox,
        events: ImportedEvents,
    ) -> Self {
        Self {
            session,
            feeds,
            inbox,
            events,
        }
    }

    /// Nothing happens unless the private area is open. First takes over,
    /// then removes: if it stops in between, the next time does the same
    /// again. What does not match what the server had last is fetched again.
    pub fn run(&self, now: Timestamp) -> Result<(), SaveError> {
        let Some(open) = self.session.read_syncable_household() else {
            return Ok(());
        };
        let Some(feeds) = HouseholdFeeds::list_private(&open) else {
            return Ok(());
        };
        let Some(inbox) = SealedInbox::open(open) else {
            return Ok(());
        };
        let plan = InboxRules::plan(&inbox, feeds);
        let mut taken_over = Vec::new();
        for entry in plan.current {
            let CurrentEntry {
                feed,
                version,
                opened,
            } = entry;
            let batch = ImportBatchFactory::create(&feed, opened.content);
            if self.events.save_private(batch, &version, now)? {
                taken_over.push(opened.sealed);
            }
        }
        self.inbox.remove(&taken_over)?;
        self.feeds.request_again(&plan.outdated, now)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use mentalibra_core::{
        event::EventSource,
        event_document_mapper::EventDocumentMapper,
        event_draft::EventVisibility,
        feed::{Feed, FeedDraft},
        feed_document_mapper::FeedDocumentMapper,
        household::{AreaId, FeedId, MemberId},
        inbox::{InboxContent, ObjectState, SealedEntry},
        inbox_codec::InboxCodec,
        inbox_document_mapper::InboxDocumentMapper,
        job::JobTrigger,
        job_document_mapper::JobDocumentMapper,
        job_factory::JobFactory,
        visibility::Visibility,
    };
    use mentalibra_dav::web_file_provider::test_data::MemoryFiles;
    use mentalibra_store::{
        encryptor::Encryptor, household_file_provider::HouseholdFileProvider, keys::KeyedArea,
        reminder_store::ReminderStore,
    };
    use mentalibra_sync::sync_peer_provider::test_data::loopback_peers;

    use super::*;
    use crate::{
        clock_provider::ClockProvider,
        feed_interactors::{FeedInteractors, RemoveFeedOutcome, SaveFeedOutcome, test_data::*},
        household_invitation_rules::HouseholdInvitationPurpose,
        household_reminders::HouseholdReminders,
        job_interactors::JobInteractors,
        private_reminders::PrivateReminders,
        setup_interactors::test_data::PIN,
        sync_interactors::test_data::{TestHome, robin},
    };

    fn private_feed() -> FeedDraft {
        FeedDraft {
            visibility: Visibility::Private,
            ..feed("Therapy", LINK)
        }
    }

    struct Fixture {
        home: TestHome,
        files: Arc<MemoryFiles>,
        feeds: FeedInteractors,
        jobs: JobInteractors,
        feed_id: FeedId,
    }

    /// A household with a private feed that was never loaded.
    fn subscribed(events: &[&str]) -> Fixture {
        let home = TestHome::founded(loopback_peers(1).remove(0));
        let files = Arc::new(MemoryFiles::default());
        put(&files, events);
        let feeds = feeds(&home, files.clone());
        assert_eq!(
            feeds.save_feed(private_feed()).unwrap(),
            SaveFeedOutcome::Saved
        );
        let feed_id = FeedId::parse(&feeds.show_feeds().feeds[0].feed_id).unwrap();
        Fixture {
            jobs: jobs(&home, files.clone()),
            files,
            home,
            feeds,
            feed_id,
        }
    }

    impl Fixture {
        fn lock(&self) {
            self.home.session.forget_private_area();
        }

        fn open(&self) {
            let mut app = self.home.device.launch_app(&self.home.session);
            app.start();
            app.unlock_app(PIN).unwrap();
        }

        /// Whoever opens the area does this.
        fn open_and_merge(&self) -> Vec<String> {
            self.open();
            self.jobs.merge_inbox();
            list_titles(&self.home)
        }

        fn load(&self, events: &[&str]) {
            put(&self.files, events);
            let job_id = JobFactory::find_feed_job(self.feed_id);
            self.jobs.run_due_jobs(JobTrigger::Requested(job_id));
        }

        fn loaded(&self) -> Option<Feed> {
            let area = background(&self.home).document;
            FeedDocumentMapper::find(&area, self.feed_id, Visibility::Private)
        }

        /// What another own device could write.
        fn change(&self, area_id: AreaId, change: impl FnOnce(&mut KeyedArea)) {
            let mut area = self.home.open_area(area_id);
            change(&mut area);
            self.home.changes().commit(area).unwrap();
        }

        fn add_sealed(&self, contents: &[InboxContent]) {
            let keys = self.home.session.read_locked_keyring().background.unwrap();
            let sealed: Vec<_> = contents
                .iter()
                .map(|content| {
                    Encryptor::seal_for_inbox(&keys, &InboxCodec::encode_content(content))
                })
                .collect();
            self.change(keys.area_key.area_id, |area| {
                area.document = InboxDocumentMapper::write(area.document.clone(), &sealed);
            });
        }
    }

    fn background(home: &TestHome) -> KeyedArea {
        let open = home.session.read_syncable_household().unwrap();
        open.into_background_area().unwrap()
    }

    fn waiting(home: &TestHome) -> Vec<SealedEntry> {
        let entries = InboxDocumentMapper::list(&background(home).document).into_iter();
        entries.filter_map(|entry| entry.sealed).collect()
    }

    #[test]
    fn what_a_locked_app_fetches_shows_once_the_private_area_is_open() {
        let fixture = subscribed(&["Session"]);
        fixture.lock();
        fixture.jobs.run_due_jobs(JobTrigger::Synced);
        assert_eq!(waiting(&fixture.home).len(), 1);
        assert_eq!(list_titles(&fixture.home), Vec::<String>::new());
        fixture.jobs.merge_inbox();
        assert_eq!(waiting(&fixture.home).len(), 1);

        assert_eq!(fixture.open_and_merge(), ["Session"]);
        assert_eq!(waiting(&fixture.home), []);
        let event = list_events(&fixture.home).remove(0);
        assert_eq!(event.feed_name.as_deref(), Some("Therapy"));
        assert_eq!(event.draft.visibility, EventVisibility::Private);
        assert!(!event.can_edit);

        // With the area open, one run is enough.
        fixture.load(&["Session", "Review"]);
        assert_eq!(list_titles(&fixture.home), ["Review", "Session"]);
        assert_eq!(waiting(&fixture.home), []);
        fixture.load(&["Review"]);
        assert_eq!(list_titles(&fixture.home), ["Review"]);
    }

    #[test]
    fn the_household_learns_nothing_of_a_private_feed() {
        let fixture = subscribed(&["Session"]);
        fixture.jobs.run_due_jobs(JobTrigger::Synced);
        assert_eq!(list_titles(&fixture.home), ["Session"]);
        let (mut family, _) = fixture.home.open_areas();
        let bytes = family.document.document.save_nocompress();
        let id = fixture.feed_id.to_string();
        for secret in ["Session", "Therapy", "example.org", id.as_str(), "busy:"] {
            let mut parts = bytes.windows(secret.len());
            assert!(!parts.any(|part| part == secret.as_bytes()), "{secret}");
        }
    }

    #[test]
    fn the_inbox_does_not_grow_while_nothing_changes() {
        let fixture = subscribed(&["Session"]);
        fixture.lock();
        fixture.jobs.run_due_jobs(JobTrigger::Synced);
        let before = waiting(&fixture.home);
        fixture.load(&["Session"]);
        assert_eq!(waiting(&fixture.home), before);
        fixture.load(&["Review"]);
        assert_ne!(waiting(&fixture.home), before);
        assert_eq!(fixture.open_and_merge(), ["Review"]);
        fixture.load(&["Review"]);
        assert_eq!(waiting(&fixture.home), []);
    }

    #[test]
    fn a_private_feed_is_empty_only_if_it_is_so_twice_in_a_row() {
        let fixture = subscribed(&["Session"]);
        fixture.jobs.run_due_jobs(JobTrigger::Synced);
        fixture.load(&[]);
        assert_eq!(list_titles(&fixture.home), ["Session"]);
        fixture.load(&[]);
        assert_eq!(list_titles(&fixture.home), Vec::<String>::new());
    }

    #[test]
    fn a_closed_private_area_shows_and_changes_no_private_feed() {
        let fixture = subscribed(&["Session"]);
        fixture.lock();
        let shown = fixture.feeds.show_feeds();
        assert!(!shown.is_private_area_open && shown.feeds.is_empty());
        let row = fixture.jobs.show_background_work().rows.remove(0);
        assert_eq!(row.name, None);
        let locked = SaveFeedOutcome::PrivateAreaLocked;
        assert_eq!(fixture.feeds.save_feed(private_feed()).unwrap(), locked);
        let id = fixture.feed_id.to_string();
        let locked = RemoveFeedOutcome::PrivateAreaLocked;
        assert_eq!(fixture.feeds.remove_feed(&id).unwrap(), locked);

        fixture.open();
        let shown = fixture.feeds.show_feeds();
        assert!(shown.is_private_area_open);
        assert_eq!(shown.feeds[0].visibility, Visibility::Private);
        let row = fixture.jobs.show_background_work().rows.remove(0);
        assert_eq!(row.name.as_deref(), Some("Therapy"));
    }

    #[test]
    fn who_sees_a_feed_cannot_change() {
        let fixture = subscribed(&["Session"]);
        let shared = FeedDraft {
            feed_id: Some(fixture.feed_id),
            ..feed("Therapy", LINK)
        };
        let missing = SaveFeedOutcome::Missing;
        assert_eq!(fixture.feeds.save_feed(shared).unwrap(), missing);
        assert_eq!(fixture.feeds.show_feeds().feeds.len(), 1);
    }

    #[test]
    fn a_changed_feed_changes_its_events_too() {
        let fixture = subscribed(&["Session"]);
        fixture.jobs.run_due_jobs(JobTrigger::Synced);
        let me = fixture.feeds.show_feeds().persons.remove(0);
        let draft = FeedDraft {
            feed_id: Some(fixture.feed_id),
            url: String::new(),
            person_ids: [MemberId::parse(&me.person_id).unwrap()].into(),
            ..private_feed()
        };
        fixture.feeds.save_feed(draft).unwrap();
        fixture.jobs.run_due_jobs(JobTrigger::Synced);
        let event = list_events(&fixture.home).remove(0);
        assert_eq!(event.person_names, [me.name]);
    }

    #[test]
    fn a_removed_private_feed_takes_everything_with_it() {
        let fixture = subscribed(&["Session"]);
        fixture.jobs.run_due_jobs(JobTrigger::Synced);
        let id = fixture.feed_id.to_string();
        let removed = RemoveFeedOutcome::Removed;
        assert_eq!(fixture.feeds.remove_feed(&id).unwrap(), removed);
        assert_eq!(list_titles(&fixture.home), Vec::<String>::new());
        assert_eq!(fixture.jobs.show_background_work().rows, []);
        assert_eq!(fixture.feeds.show_feeds().feeds, []);
        let (_, private) = fixture.home.open_areas();
        assert_eq!(
            FeedDocumentMapper::list_applied(&private.document),
            [].into()
        );
        let missing = RemoveFeedOutcome::Missing;
        assert_eq!(fixture.feeds.remove_feed(&id).unwrap(), missing);
    }

    #[test]
    fn what_a_feed_removed_elsewhere_left_behind_goes_as_soon_as_possible() {
        let fixture = subscribed(&["Session"]);
        fixture.jobs.run_due_jobs(JobTrigger::Synced);
        fixture.lock();
        fixture.load(&["Review"]);
        assert_eq!(waiting(&fixture.home).len(), 1);
        let area_id = background(&fixture.home).key.area_id;
        let now = ClockProvider::read_clock();
        fixture.change(area_id, |area| {
            let document = area.document.clone();
            area.document = FeedDocumentMapper::mark_removed(document, fixture.feed_id, now);
        });
        fixture.jobs.merge_inbox();
        assert_eq!(waiting(&fixture.home), []);
        assert_eq!(fixture.jobs.show_background_work().rows, []);
        assert_eq!(fixture.open_and_merge(), Vec::<String>::new());
    }

    /// The private area may arrive before the background area does.
    #[test]
    fn events_of_a_feed_that_is_not_known_yet_stay() {
        let fixture = subscribed(&["Session"]);
        fixture.jobs.run_due_jobs(JobTrigger::Synced);
        let (_, private) = fixture.home.open_areas();
        fixture.change(private.key.area_id, |area| {
            let mut entry =
                EventDocumentMapper::list(&area.document, Visibility::Private).remove(0);
            entry.event.event_id = mentalibra_core::household::EventId::from_bytes([1; 16]);
            entry.event.source = EventSource::Feed(FeedId::from_bytes([1; 16]));
            area.document = EventDocumentMapper::write(area.document.clone(), &entry);
        });
        fixture.jobs.merge_inbox();
        assert_eq!(list_titles(&fixture.home), ["Session", "Session"]);
    }

    #[test]
    fn whatever_does_not_match_is_fetched_again_in_the_same_run() {
        let damage = |fixture: &Fixture| {
            let area_id = background(&fixture.home).key.area_id;
            let mut entry = waiting(&fixture.home).remove(0);
            entry.ciphertext[0] ^= 1;
            fixture.change(area_id, |area| {
                area.document = InboxDocumentMapper::write(area.document.clone(), &[entry]);
            });
        };
        // A device that was slow put an older one there.
        let replace = |fixture: &Fixture| {
            fixture.add_sealed(&[InboxContent {
                source: EventSource::Feed(fixture.feed_id),
                href: String::new(),
                state: ObjectState::Present("older".into()),
                events: Vec::new(),
                is_complete: true,
            }]);
        };
        let changes: [&dyn Fn(&Fixture); 2] = [&damage, &replace];
        for change in changes {
            let fixture = subscribed(&["Session"]);
            fixture.lock();
            fixture.jobs.run_due_jobs(JobTrigger::Synced);
            change(&fixture);
            assert_eq!(fixture.open_and_merge(), Vec::<String>::new());
            assert_eq!(fixture.loaded().unwrap().loaded_version, None);
            jobs(&fixture.home, fixture.files.clone()).run_due_jobs(JobTrigger::Synced);
            assert_eq!(list_titles(&fixture.home), ["Session"]);
            assert_eq!(waiting(&fixture.home), []);
        }
    }

    /// Another own device took over another version at the same time, so the
    /// events of both are mixed.
    #[test]
    fn mixed_events_are_repaired() {
        let fixture = subscribed(&["Session"]);
        fixture.jobs.run_due_jobs(JobTrigger::Synced);
        let (_, private) = fixture.home.open_areas();
        let feed_id = fixture.feed_id;
        fixture.change(private.key.area_id, |area| {
            let entries = EventDocumentMapper::list(&area.document, Visibility::Private);
            let document = entries
                .into_iter()
                .fold(area.document.clone(), |area, entry| {
                    EventDocumentMapper::remove(area, entry.event.event_id)
                });
            area.document = FeedDocumentMapper::write_applied_version(document, feed_id, "older");
        });
        assert_eq!(list_titles(&fixture.home), Vec::<String>::new());
        jobs(&fixture.home, fixture.files.clone()).run_due_jobs(JobTrigger::Synced);
        assert_eq!(list_titles(&fixture.home), ["Session"]);
        let after = fixture.loaded();
        fixture.jobs.merge_inbox();
        assert_eq!(fixture.loaded(), after, "once is enough");
    }

    #[test]
    fn nothing_leaves_the_inbox_if_the_area_is_locked_in_between() {
        let fixture = subscribed(&["Session"]);
        let events = ImportedEvents::new(fixture.home.changes());
        fixture.lock();
        let batch = mentalibra_core::feed::ImportBatch {
            feed_id: fixture.feed_id,
            person_ids: [].into(),
            events: Vec::new(),
            is_complete: true,
        };
        let now = ClockProvider::read_clock();
        assert!(!events.save_private(batch.clone(), "v1", now).unwrap());
        fixture.open();
        assert!(events.save_private(batch.clone(), "v1", now).unwrap());
        assert!(events.save_private(batch, "v1", now).unwrap());
    }

    /// Anybody who has the public half of the key can seal. Another member
    /// can write anything into the family area.
    #[test]
    fn a_hostile_device_cannot_mix_private_and_shared() {
        let fixture = subscribed(&["Session"]);
        fixture.feeds.save_feed(feed("Club", LINK)).unwrap();
        fixture.jobs.run_due_jobs(JobTrigger::Synced);
        let shown = fixture.feeds.show_feeds().feeds;
        let shared = shown
            .iter()
            .find(|feed| feed.visibility == Visibility::Shared);
        let shared_id = FeedId::parse(&shared.unwrap().feed_id).unwrap();
        let before = list_titles(&fixture.home);
        assert_eq!(before, ["Session", "Session"]);
        let content = |feed_id| InboxContent {
            source: EventSource::Feed(feed_id),
            href: String::new(),
            state: ObjectState::Present("v1".into()),
            events: Vec::new(),
            is_complete: true,
        };
        fixture.add_sealed(&[content(shared_id), content(FeedId::from_bytes([1; 16]))]);
        fixture.jobs.merge_inbox();
        assert_eq!(list_titles(&fixture.home), before);
        assert_eq!(waiting(&fixture.home), []);

        // A shared feed and job with the identifier of the private one.
        let (family, _) = fixture.home.open_areas();
        fixture.change(family.key.area_id, |area| {
            let feed = Feed {
                visibility: Visibility::Shared,
                name: "Made up".into(),
                ..fixture.loaded().unwrap()
            };
            let now = mentalibra_core::household::Timestamp { unix_millis: 0 };
            let job = JobFactory::create_for_feed(feed.feed_id, now);
            let document = FeedDocumentMapper::write(area.document.clone(), &feed);
            area.document = JobDocumentMapper::write(document, &job);
        });
        fixture.load(&["Secret"]);
        let (family, _) = fixture.home.open_areas();
        let events = EventDocumentMapper::list(&family.document, Visibility::Shared);
        assert!(events.iter().all(|entry| entry.event.title != "Secret"));
    }

    #[test]
    fn own_devices_share_a_private_feed_and_nobody_else_gets_it() {
        let mut peers = loopback_peers(3).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let laptop = phone.invite(peers.next().unwrap(), HouseholdInvitationPurpose::OwnDevice);
        let partner = phone.invite(peers.next().unwrap(), robin());
        for home in [&phone, &laptop, &partner] {
            home.sync.start_answering();
        }
        let files = Arc::new(MemoryFiles::default());
        put(&files, &["Session"]);
        let on_phone = feeds(&phone, files.clone());
        on_phone.save_feed(private_feed()).unwrap();
        let has_feed = |home: &TestHome| {
            let area = background(home).document;
            !FeedDocumentMapper::list(&area, Visibility::Private).is_empty()
        };
        phone.sync_until(|| has_feed(&laptop));
        assert!(!has_feed(&partner));

        jobs(&phone, files.clone()).run_due_jobs(JobTrigger::Synced);
        phone.sync_until(|| list_titles(&laptop) == ["Session"]);
        let on_laptop = jobs(&laptop, files);
        on_laptop.merge_inbox();
        let area = background(&laptop).document;
        let feed = FeedDocumentMapper::list(&area, Visibility::Private).remove(0);
        assert!(feed.loaded_version.is_some(), "nothing to fetch again");
        assert_eq!(list_titles(&partner), Vec::<String>::new());

        // Removed on one of them.
        on_phone.remove_feed(&feed.feed_id.to_string()).unwrap();
        phone.sync_until(|| !has_feed(&laptop) && list_titles(&laptop).is_empty());
    }

    #[test]
    fn a_private_feed_reminds_only_if_it_is_to() {
        let fixture = subscribed(&["Session"]);
        let store = ReminderStore::new(
            HouseholdFileProvider::new(fixture.home.device.folder.path()),
            fixture.home.device.keystore.clone(),
        );
        let reminders = HouseholdReminders::new(
            fixture.home.session.clone(),
            fixture.home.changes(),
            PrivateReminders::new(store),
        );
        let list = || {
            let sources = reminders.collect(&ClockProvider::read_local_time());
            sources.unwrap().reminding_feeds
        };
        assert_eq!(list(), [].into());
        let reminding = FeedDraft {
            feed_id: Some(fixture.feed_id),
            is_reminding: true,
            ..private_feed()
        };
        fixture.feeds.save_feed(reminding).unwrap();
        fixture.lock();
        assert_eq!(list(), [fixture.feed_id].into());
    }
}
