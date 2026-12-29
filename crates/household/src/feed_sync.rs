//! Loading what a subscribed calendar has now.

use mentalibra_core::{
    feed::{Feed, ImportBatch, ImportStep},
    feed_batch_factory::FeedBatchFactory,
    feed_rules::FeedRules,
    household::FeedId,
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
    pub fn run(&self, feed_id: FeedId) -> Option<JobOutcome> {
        let Some(feed) = self.feeds.find(feed_id) else {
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
        match self.feeds.find(feed_id) {
            None => return Some(JobOutcome::Cancelled),
            // Somebody changed it. What was loaded may be the wrong calendar.
            Some(current) if current != feed => return None,
            Some(_) => {}
        }
        let was_empty = batch.events.is_empty();
        let loaded_version = match FeedRules::check_batch(&feed, &batch) {
            ImportStep::TooLarge => return Some(JobOutcome::Failed(ServerProblem::TooLarge)),
            ImportStep::WaitAndSee => Ok(feed.loaded_version.clone()),
            ImportStep::Import => self.import(&feed, batch),
        };
        let noted = loaded_version.and_then(|loaded_version| {
            let loaded = Feed {
                was_empty,
                loaded_version,
                ..feed.clone()
            };
            self.feeds.note_loaded(&feed, &loaded)
        });
        match noted {
            Ok(is_noted) => is_noted.then_some(JobOutcome::Succeeded(unreadable_count)),
            Err(error) => {
                warn!("the events of a subscribed calendar were not saved: {error}");
                None
            }
        }
    }

    /// Returns which version waits for the private area now, if the feed is
    /// private.
    fn import(&self, feed: &Feed, batch: ImportBatch) -> Result<Option<String>, SaveError> {
        match feed.visibility {
            Visibility::Shared => {
                self.events.save(batch, ClockProvider::read_clock())?;
                Ok(None)
            }
            Visibility::Private => self.private_import.save(feed, &batch),
        }
    }
}
