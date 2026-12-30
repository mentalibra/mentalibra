//! Doing a job.

use mentalibra_core::job::{DueJob, JobKind};

use crate::{feed_sync::FeedSync, job_claims::JobClaims};

/// Does a job if no other device does it.
#[derive(Debug)]
pub struct JobExecution {
    claims: JobClaims,
    feed_sync: FeedSync,
}

impl JobExecution {
    pub const fn new(claims: JobClaims, feed_sync: FeedSync) -> Self {
        Self { claims, feed_sync }
    }

    /// Returns whether there is a result.
    pub fn run(&self, due: &DueJob) -> bool {
        let Some(claim) = self.claims.request(due) else {
            return false;
        };
        let outcome = match due.job.kind {
            JobKind::Feed(feed_id) => self.feed_sync.run(feed_id, due.area_id),
            JobKind::Unknown => None,
        };
        // Without one the claim runs out, and the job is due again.
        outcome.is_some_and(|outcome| self.claims.finish(due, &claim, outcome))
    }
}
