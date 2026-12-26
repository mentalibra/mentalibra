//! Creating the result of a run.

use crate::{
    household::{DeviceId, Timestamp},
    job::{Job, JobOutcome, JobResult},
    job_rules::JobRules,
};

/// Creates the record of how a run ended and when the next one is due.
#[derive(Debug)]
pub struct JobResultFactory;

impl JobResultFactory {
    pub fn create(
        job: &Job,
        device_id: DeviceId,
        outcome: JobOutcome,
        now: Timestamp,
    ) -> JobResult {
        let last_run = job.last_run.as_ref();
        let has_failed = matches!(outcome, JobOutcome::Failed(_));
        let failed_runs = if has_failed {
            let before = last_run.map_or(0, |last_run| last_run.failed_runs);
            before.saturating_add(1)
        } else {
            0
        };
        let last_success_at = if matches!(outcome, JobOutcome::Succeeded(_)) {
            Some(now)
        } else {
            last_run.and_then(|last_run| last_run.last_success_at)
        };
        let pause = JobRules::find_pause(job.every_minutes, failed_runs);
        JobResult {
            device_id,
            finished_at: now,
            outcome,
            last_success_at,
            failed_runs,
            next_run_at: Timestamp {
                unix_millis: now.unix_millis.saturating_add(pause),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{job::test_data::*, server_problem::ServerProblem};

    const FAILED: JobOutcome = JobOutcome::Failed(ServerProblem::NotReachable);

    fn run(job: &Job, outcome: JobOutcome, now: Timestamp) -> JobResult {
        JobResultFactory::create(job, device(1), outcome, now)
    }

    fn after(last_run: JobResult) -> Job {
        Job {
            last_run: Some(last_run),
            ..new_job()
        }
    }

    #[test]
    fn a_success_is_followed_by_the_next_run_in_the_rhythm() {
        let result = run(&new_job(), JobOutcome::Succeeded(0), NOON);
        assert_eq!(result, success(1, NOON));
    }

    #[test]
    fn a_failure_counts_and_keeps_the_last_success() {
        let mut last_run = success(2, NOON);
        for (failed_runs, now) in [(1, after_noon(15)), (2, after_noon(30))] {
            last_run = run(&after(last_run), FAILED, now);
            assert_eq!(last_run.failed_runs, failed_runs);
            assert_eq!(last_run.last_success_at, Some(NOON));
            assert_eq!(last_run.finished_at, now);
        }
        assert_eq!(last_run.next_run_at, after_noon(60));
        let last_run = run(&after(last_run), JobOutcome::Succeeded(1), after_noon(60));
        assert_eq!(last_run.failed_runs, 0);
        assert_eq!(last_run.last_success_at, Some(after_noon(60)));
        let last_run = run(&after(last_run), JobOutcome::Cancelled, after_noon(75));
        assert_eq!(last_run.last_success_at, Some(after_noon(60)));
        assert_eq!(last_run.failed_runs, 0);
    }
}
