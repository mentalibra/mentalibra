//! Loading what a subscribed calendar has now.

use mentalibra_core::{
    feed::{Feed, ImportBatch, ImportStep},
    feed_batch_factory::FeedBatchFactory,
    feed_rules::FeedRules,
    household::{AreaId, FeedId},
    job::JobOutcome,
    server_problem::ServerProblem,
    visibility::Visibility,
};
use mentalibra_dav::feed_file::FeedFile;
use mentalibra_store::save_error::SaveError;
use tracing::warn;

use crate::{
    clock_provider::ClockProvider, household_feeds::HouseholdFeeds,
    imported_events::ImportedEvents, private_import::PrivateImport,
};

/// Brings the events of a feed into the household.
#[derive(Debug)]
pub struct FeedSync {
    feeds: HouseholdFeeds,
    file: FeedFile,
    events: ImportedEvents,
    private_import: PrivateImport,
}

impl FeedSync {
    pub const fn new(
        feeds: HouseholdFeeds,
        file: FeedFile,
        events: ImportedEvents,
        private_import: PrivateImport,
    ) -> Self {
        Self {
            feeds,
            file,
            events,
            private_import,
        }
    }

    /// If anything goes wrong, the events stay as they are. `None` if the run
    /// does not count and has to be repeated.
    pub fn run(&self, feed_id: FeedId, area_id: AreaId) -> Option<JobOutcome> {
        let Some(feed) = self.feeds.find_in_area(feed_id, area_id) else {
            return Some(JobOutcome::Cancelled);
        };
        // Takes up to half a minute.
        let content = match self.file.load(&feed.url) {
            Ok(content) => content,
            Err(problem) => return Some(JobOutcome::Failed(problem)),
        };
        let unreadable_count = content.unreadable_count;
        let today = ClockProvider::read_local_time().today;
        let batch = FeedBatchFactory::create(&feed, content, today);
        match self.feeds.find_in_area(feed_id, area_id) {
            None => return Some(JobOutcome::Cancelled),
            // Somebody changed it. What was loaded may be the wrong calendar.
            Some(current) if current != feed => return None,
            Some(_) => {}
        }
        let was_empty = batch.events.is_empty();
        let loaded = Feed {
            was_empty,
            ..feed.clone()
        };
        let is_saved = match FeedRules::check_batch(&feed, &batch) {
            ImportStep::TooLarge => return Some(JobOutcome::Failed(ServerProblem::TooLarge)),
            ImportStep::WaitAndSee => self.feeds.note_loaded(&feed, &loaded),
            ImportStep::Import => self.import(&feed, loaded, batch),
        };
        match is_saved {
            Ok(is_saved) => is_saved.then_some(JobOutcome::Succeeded(unreadable_count)),
            Err(error) => {
                warn!("the events of a subscribed calendar were not saved: {error}");
                None
            }
        }
    }

    /// Returns whether the feed still was as in `before`.
    fn import(&self, before: &Feed, loaded: Feed, batch: ImportBatch) -> Result<bool, SaveError> {
        match before.visibility {
            Visibility::Shared => {
                self.events.save(batch, ClockProvider::read_clock())?;
                self.feeds.note_loaded(before, &loaded)
            }
            Visibility::Private => self.private_import.save(before, loaded, &batch),
        }
    }
}
