//! Loading what a subscribed calendar has now.

use mentalibra_core::{
    feed::ImportStep, feed_batch_factory::FeedBatchFactory, feed_rules::FeedRules,
    household::FeedId, job::JobOutcome, server_problem::ServerProblem,
};
use mentalibra_dav::feed_file::FeedFile;
use tracing::warn;

use crate::{
    clock_provider::ClockProvider, household_feeds::HouseholdFeeds, imported_events::ImportedEvents,
};

/// Brings the events of a feed into the household.
#[derive(Debug)]
pub struct FeedSync {
    feeds: HouseholdFeeds,
    file: FeedFile,
    events: ImportedEvents,
}

impl FeedSync {
    pub const fn new(feeds: HouseholdFeeds, file: FeedFile, events: ImportedEvents) -> Self {
        Self {
            feeds,
            file,
            events,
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
        let imported = match FeedRules::check_batch(&feed, &batch) {
            ImportStep::TooLarge => return Some(JobOutcome::Failed(ServerProblem::TooLarge)),
            ImportStep::WaitAndSee => Ok(false),
            ImportStep::Import => self.events.save(batch, ClockProvider::read_clock()),
        };
        let noted = imported.and_then(|_| self.feeds.note_loaded(feed_id, was_empty));
        if let Err(error) = noted {
            warn!("the events of a subscribed calendar were not saved: {error}");
            return None;
        }
        Some(JobOutcome::Succeeded(unreadable_count))
    }
}
