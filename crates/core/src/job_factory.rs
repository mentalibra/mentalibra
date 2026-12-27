//! Creating jobs.

use crate::{
    household::{FeedId, JobId, Timestamp},
    job::{Job, JobKind},
};

/// Twice a day.
const FEED_MINUTES: u32 = 12 * 60;

/// Creates the jobs that belong to what the household wants to have.
#[derive(Debug)]
pub struct JobFactory;

impl JobFactory {
    /// Loads the feed, for the first time at once.
    pub const fn create_for_feed(feed_id: FeedId, now: Timestamp) -> Job {
        Job {
            job_id: Self::find_feed_job(feed_id),
            kind: JobKind::Feed(feed_id),
            needs: Vec::new(),
            every_minutes: FEED_MINUTES,
            next_run_at: now,
            claim: None,
            last_run: None,
        }
    }

    /// The same on every device, so that there is never a second one.
    pub const fn find_feed_job(feed_id: FeedId) -> JobId {
        JobId::from_bytes(feed_id.to_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feed::test_data::FEED_ID;

    #[test]
    fn a_feed_is_loaded_at_once_and_twice_a_day_by_any_device() {
        let now = Timestamp { unix_millis: 7 };
        let job = JobFactory::create_for_feed(FEED_ID, now);
        assert_eq!(job.job_id.to_bytes(), FEED_ID.to_bytes());
        assert_eq!(job.kind, JobKind::Feed(FEED_ID));
        assert_eq!(job.next_run_at, now);
        assert_eq!(job.every_minutes, 720);
        assert_eq!(job.needs, []);
    }
}
