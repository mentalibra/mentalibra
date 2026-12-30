//! What the page about subscribed calendars can do.

use std::{path::Path, sync::Arc};

use mentalibra_core::{
    feed::{FeedDraft, FeedPreview, FeedProblem},
    feed_factory::FeedFactory,
    feed_preview_factory::FeedPreviewFactory,
    feed_rules::FeedRules,
    household::FeedId,
    server_problem::ServerProblem,
    visibility::Visibility,
};
use mentalibra_dav::{
    feed_file::FeedFile, server_address_rules::ServerAddressRules,
    web_file_provider::WebFileProvider,
};
use mentalibra_store::{
    area_store::AreaStore, household_file_provider::HouseholdFileProvider, save_error::SaveError,
    secret_provider::SecretProvider,
};
use serde::Serialize;

use crate::{
    area_changes::AreaChanges,
    clock_provider::ClockProvider,
    dialog::{FeedSummary, FeedsSummary},
    dropped_calendars::DroppedCalendars,
    household_feeds::HouseholdFeeds,
    household_persons::HouseholdPersons,
    session::Session,
    sync_notices::SyncNotices,
    sync_queue::SyncQueue,
};

/// What a link leads to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum PreviewFeedOutcome {
    Readable(FeedPreview),
    Problem(ServerProblem),
}

/// How saving a feed ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum SaveFeedOutcome {
    Saved,
    Invalid(FeedProblem),
    /// Somebody removed it in the meantime.
    Missing,
    /// The page asks for the app PIN and tries again.
    PrivateAreaLocked,
}

/// How removing a feed ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum RemoveFeedOutcome {
    Removed,
    Missing,
    PrivateAreaLocked,
}

/// Shows, adds, changes and removes the calendars of others that the
/// household wants to see.
#[derive(Debug, Clone)]
pub struct FeedInteractors {
    session: Session,
    feeds: HouseholdFeeds,
    dropped: DroppedCalendars,
    persons: HouseholdPersons,
    file: FeedFile,
}

impl FeedInteractors {
    /// Works on the household in `folder` that is open in `session`.
    pub fn new(
        folder: &Path,
        session: Session,
        sync_queue: SyncQueue,
        notices: SyncNotices,
        files: Arc<dyn WebFileProvider>,
    ) -> Self {
        let areas = AreaStore::new(HouseholdFileProvider::new(folder));
        let area_changes = AreaChanges::new(session.clone(), areas, sync_queue, notices);
        Self {
            feeds: HouseholdFeeds::new(session.clone(), area_changes.clone()),
            dropped: DroppedCalendars::new(area_changes.clone()),
            persons: HouseholdPersons::new(session.clone(), area_changes),
            file: FeedFile::new(files),
            session,
        }
    }

    /// Private ones only while the private area is open: their names could
    /// tell something.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn show_feeds(&self) -> FeedsSummary {
        let is_private_area_open = self.session.is_private_area_open();
        let mut feeds = HouseholdFeeds::list_from(&self.session.read_open_household());
        feeds.retain(|feed| is_private_area_open || feed.visibility == Visibility::Shared);
        feeds.sort_by_cached_key(|feed| feed.name.to_lowercase());
        FeedsSummary {
            feeds: feeds.into_iter().map(FeedSummary::from).collect(),
            persons: self.persons.list_names(),
            is_private_area_open,
        }
    }

    /// Loads the calendar once, so that a wrong link shows at once. Takes up
    /// to half a minute, and works without a household.
    pub fn preview_feed(&self, address: &str) -> PreviewFeedOutcome {
        let content = match self.file.load(address) {
            Ok(content) => content,
            Err(problem) => return PreviewFeedOutcome::Problem(problem),
        };
        let today = ClockProvider::read_local_time().today;
        PreviewFeedOutcome::Readable(FeedPreviewFactory::create(content, today))
    }

    /// Adds a feed or changes one. An existing one without a link keeps the
    /// one it has: the page does not know it.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn save_feed(&self, mut draft: FeedDraft) -> Result<SaveFeedOutcome, SaveError> {
        let mut feeds = HouseholdFeeds::list_from(&self.session.read_open_household());
        feeds.retain(|feed| feed.visibility == draft.visibility);
        if draft.visibility == Visibility::Private && !self.session.is_private_area_open() {
            return Ok(SaveFeedOutcome::PrivateAreaLocked);
        }
        if let Some(feed_id) = draft.feed_id {
            let mut feeds = feeds.iter();
            let Some(stored) = feeds.find(|feed| feed.feed_id == feed_id) else {
                return Ok(SaveFeedOutcome::Missing);
            };
            if draft.url.trim().is_empty() {
                draft.url.clone_from(&stored.url);
            }
        }
        if let Err(problem) = FeedRules::check(&draft, &feeds) {
            return Ok(SaveFeedOutcome::Invalid(problem));
        }
        if ServerAddressRules::check(&draft.url).is_err() {
            let problem = FeedProblem::AddressNotAllowed;
            return Ok(SaveFeedOutcome::Invalid(problem));
        }
        let feed = FeedFactory::create(draft, SecretProvider::draw_feed_id());
        let is_saved = self.feeds.save(&feed, ClockProvider::read_clock())?;
        Ok(if is_saved {
            SaveFeedOutcome::Saved
        } else {
            SaveFeedOutcome::Missing
        })
    }

    /// Its events go with it.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn remove_feed(&self, feed_id: &str) -> Result<RemoveFeedOutcome, SaveError> {
        self.session.read_open_household();
        let Some(feed_id) = FeedId::parse(feed_id) else {
            return Ok(RemoveFeedOutcome::Missing);
        };
        let Some(feed) = self.feeds.find(feed_id) else {
            return Ok(RemoveFeedOutcome::Missing);
        };
        if feed.visibility == Visibility::Private && !self.session.is_private_area_open() {
            return Ok(RemoveFeedOutcome::PrivateAreaLocked);
        }
        let now = ClockProvider::read_clock();
        let is_removed = self.feeds.remove(feed_id, feed.visibility, now)?;
        // The events of a private one are in another area.
        self.dropped.remove();
        Ok(if is_removed {
            RemoveFeedOutcome::Removed
        } else {
            RemoveFeedOutcome::Missing
        })
    }
}

#[cfg(test)]
pub(crate) mod test_data {
    use mentalibra_core::{feed_document_mapper::FeedDocumentMapper, household::JobId};
    use mentalibra_dav::web_file_provider::test_data::MemoryFiles;

    use super::*;
    use crate::{
        calendar_interactors::CalendarInteractors,
        device_provider::DeviceProvider,
        dialog::{CalendarPeriod, CalendarRowSubject, CalendarView, EventSummary},
        job_interactors::JobInteractors,
        sync_interactors::test_data::TestHome,
    };

    pub(crate) const LINK: &str = "https://example.org/club.ics?key=very-secret";

    #[derive(Debug)]
    struct Computer;

    impl DeviceProvider for Computer {
        fn has_mains_power(&self) -> bool {
            true
        }
    }

    pub(crate) fn feeds(home: &TestHome, files: Arc<dyn WebFileProvider>) -> FeedInteractors {
        let folder = home.device.folder.path();
        let (session, queue) = (home.session.clone(), home.queue.clone());
        FeedInteractors::new(folder, session, queue, home.notices.clone(), files)
    }

    pub(crate) fn jobs(home: &TestHome, files: Arc<dyn WebFileProvider>) -> JobInteractors {
        JobInteractors::new(
            home.device.folder.path(),
            home.session.clone(),
            home.queue.clone(),
            home.notices.clone(),
            home.sync.partner_sync(),
            Arc::new(Computer),
            files,
        )
    }

    pub(crate) fn feed(name: &str, address: &str) -> FeedDraft {
        FeedDraft {
            feed_id: None,
            visibility: Visibility::Shared,
            name: name.into(),
            url: address.into(),
            person_ids: std::collections::BTreeSet::new(),
            is_reminding: false,
        }
    }

    /// Events of today, each with its title as the identifier.
    pub(crate) fn file(events: &[&str]) -> String {
        let today = ClockProvider::read_local_time().today.strftime("%Y%m%d");
        let events: String = events
            .iter()
            .map(|event| {
                let (uid, title) = event.split_once('=').unwrap_or((event, event));
                format!(
                    "BEGIN:VEVENT\nUID:{uid}\nSUMMARY:{title}\nDTSTART;VALUE=DATE:{today}\nEND:VEVENT\n"
                )
            })
            .collect();
        format!("BEGIN:VCALENDAR\n{events}END:VCALENDAR\n")
    }

    pub(crate) fn put(files: &MemoryFiles, events: &[&str]) {
        files.put(LINK, Ok(&file(events)));
    }

    /// The events of today, by title.
    pub(crate) fn list_events(home: &TestHome) -> Vec<EventSummary> {
        let days = calendar(home)
            .show_calendar(CalendarPeriod {
                view: CalendarView::Week,
                date: None,
            })
            .days;
        let rows = days.into_iter().flat_map(|day| day.rows);
        rows.filter_map(|row| match row.subject {
            CalendarRowSubject::Event(event) => Some(*event),
            CalendarRowSubject::Busy { .. } => None,
        })
        .collect()
    }

    pub(crate) fn list_titles(home: &TestHome) -> Vec<String> {
        let events = list_events(home).into_iter();
        events.map(|event| event.draft.title).collect()
    }

    pub(crate) fn calendar(home: &TestHome) -> CalendarInteractors {
        CalendarInteractors::new(
            home.device.folder.path(),
            home.session.clone(),
            home.queue.clone(),
            home.notices.clone(),
        )
    }

    pub(crate) fn find_job_id(home: &TestHome) -> JobId {
        let (family, _) = home.open_areas();
        let feed = FeedDocumentMapper::list(&family.document, Visibility::Shared).remove(0);
        mentalibra_core::job_factory::JobFactory::find_feed_job(feed.feed_id)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use mentalibra_core::{household::MemberId, job::JobTrigger};
    use mentalibra_dav::web_file_provider::test_data::MemoryFiles;
    use mentalibra_sync::sync_peer_provider::test_data::loopback_peers;

    use super::{test_data::*, *};
    use crate::sync_interactors::test_data::TestHome;

    fn founded() -> (TestHome, Arc<MemoryFiles>, FeedInteractors) {
        let home = TestHome::founded(loopback_peers(1).remove(0));
        let files = Arc::new(MemoryFiles::default());
        let feeds = feeds(&home, files.clone());
        (home, files, feeds)
    }

    #[test]
    fn a_link_is_tried_out_before_it_is_added() {
        let (_home, files, feeds) = founded();
        put(&files, &["Training"]);
        let PreviewFeedOutcome::Readable(preview) = feeds.preview_feed(LINK) else {
            panic!("it can be read");
        };
        assert_eq!(preview.event_count, 1);
        assert_eq!(preview.next_title.as_deref(), Some("Training"));
        for (address, problem) in [
            ("https://example.org/other", ServerProblem::NotReachable),
            ("http://example.org/club.ics", ServerProblem::NotSecure),
        ] {
            let outcome = feeds.preview_feed(address);
            assert_eq!(outcome, PreviewFeedOutcome::Problem(problem));
        }
        assert_eq!(feeds.show_feeds().feeds, []);
    }

    #[test]
    fn an_added_feed_shows_without_its_link() {
        let (home, _files, feeds) = founded();
        let me = MemberId::from_bytes([3; 16]);
        let draft = FeedDraft {
            person_ids: [me].into(),
            is_reminding: true,
            ..feed(" club ", LINK)
        };
        assert_eq!(feeds.save_feed(draft).unwrap(), SaveFeedOutcome::Saved);
        feeds
            .save_feed(feed("Holidays", "webcal://school.example/a"))
            .unwrap();
        let shown = feeds.show_feeds().feeds;
        assert_eq!(shown[1].name, "Holidays");
        let expected = FeedSummary {
            feed_id: shown[0].feed_id.clone(),
            visibility: Visibility::Shared,
            name: "club".into(),
            host: Some("example.org".into()),
            person_ids: vec![me.to_string()],
            is_reminding: true,
        };
        assert_eq!(shown[0], expected);
        // Not on the disk either, not even in what is about to be written.
        for folder in ["", "areas"] {
            let folder = home.device.folder.path().join(folder);
            for file in fs::read_dir(folder).unwrap() {
                let content = fs::read(file.unwrap().path()).unwrap_or_default();
                let secret = b"very-secret";
                assert!(!content.windows(secret.len()).any(|part| part == secret));
            }
        }
        assert!(!format!("{feeds:?}").contains("very-secret"));
    }

    #[test]
    fn a_feed_that_makes_no_sense_is_not_added() {
        let (_home, _files, feeds) = founded();
        feeds.save_feed(feed("Club", LINK)).unwrap();
        for (draft, problem) in [
            (feed(" ", "https://example.org/b"), FeedProblem::NameMissing),
            (feed("Club", LINK), FeedProblem::AlreadyThere),
            (feed("Router", ""), FeedProblem::AddressNotAllowed),
            (
                feed("Router", "https://192.168.1.1/"),
                FeedProblem::AddressNotAllowed,
            ),
        ] {
            let outcome = feeds.save_feed(draft).unwrap();
            assert_eq!(outcome, SaveFeedOutcome::Invalid(problem));
        }
        assert_eq!(feeds.show_feeds().feeds.len(), 1);
    }

    #[test]
    fn a_change_keeps_the_link_and_loads_it_again() {
        let (home, files, feeds) = founded();
        put(&files, &["Training"]);
        feeds.save_feed(feed("Club", LINK)).unwrap();
        let jobs = jobs(&home, files.clone());
        jobs.run_due_jobs(JobTrigger::Synced);
        let feed_id = FeedId::parse(&feeds.show_feeds().feeds[0].feed_id);
        let me = calendar(&home).show_calendar(crate::dialog::CalendarPeriod {
            view: crate::dialog::CalendarView::Week,
            date: None,
        });
        let me = &me.persons[0];
        let changed = FeedDraft {
            feed_id,
            person_ids: [MemberId::parse(&me.person_id).unwrap()].into(),
            ..feed("Sports", " ")
        };
        assert_eq!(feeds.save_feed(changed).unwrap(), SaveFeedOutcome::Saved);
        jobs.run_due_jobs(JobTrigger::Synced);
        let event = list_events(&home).remove(0);
        assert_eq!(event.feed_name.as_deref(), Some("Sports"));
        assert_eq!(event.person_names, std::slice::from_ref(&me.name));
        // Only the feed itself can be in the way of its own link.
        let same = FeedDraft {
            feed_id,
            ..feed("Sports", LINK)
        };
        assert_eq!(feeds.save_feed(same).unwrap(), SaveFeedOutcome::Saved);
    }

    #[test]
    fn a_removed_feed_takes_everything_with_it() {
        let (home, files, feeds) = founded();
        put(&files, &["Training", "Match"]);
        feeds.save_feed(feed("Club", LINK)).unwrap();
        let jobs = jobs(&home, files.clone());
        jobs.run_due_jobs(JobTrigger::Synced);
        assert_eq!(list_titles(&home), ["Match", "Training"]);
        let feed_id = feeds.show_feeds().feeds[0].feed_id.clone();
        assert_eq!(
            feeds.remove_feed(&feed_id).unwrap(),
            RemoveFeedOutcome::Removed
        );
        assert_eq!(list_titles(&home), Vec::<String>::new());
        assert_eq!(calendar(&home).show_deleted_events(), []);
        assert_eq!(feeds.show_feeds().feeds, []);
        assert_eq!(jobs.show_background_work().rows, []);

        for missing in [feed_id.as_str(), "nothing"] {
            let outcome = feeds.remove_feed(missing).unwrap();
            assert_eq!(outcome, RemoveFeedOutcome::Missing);
        }
        let back = FeedDraft {
            feed_id: FeedId::parse(&feed_id),
            ..feed("Club", LINK)
        };
        assert_eq!(feeds.save_feed(back).unwrap(), SaveFeedOutcome::Missing);
    }
}
