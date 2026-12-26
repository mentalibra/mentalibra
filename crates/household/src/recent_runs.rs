//! What this device has done lately.

use std::{
    collections::BTreeMap,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use mentalibra_core::{
    household::JobId,
    job::{Job, JobTrigger},
};

/// Shorter than the pause after a failure, which must not be missed.
const SHORTEST_PAUSE: Duration = Duration::from_mins(10);

/// Remembers when this device last did which job, whatever the clocks say.
/// Two devices whose clocks are far apart both think that the other one is
/// late, or that its plan makes no sense, and would take turns without end.
#[derive(Debug, Default)]
pub struct RecentRuns {
    runs: Mutex<BTreeMap<JobId, Instant>>,
}

impl RecentRuns {
    pub fn add(&self, job_id: JobId, now: Instant) {
        let mut runs = self.runs.lock().unwrap_or_else(PoisonError::into_inner);
        runs.insert(job_id, now);
    }

    /// Whether the job is up again too soon. Not if somebody waits for it, or
    /// has planned it anew because of a change.
    pub fn is_too_soon(&self, job: &Job, trigger: JobTrigger, now: Instant) -> bool {
        let planned_at = job.last_run.as_ref().map(|run| run.next_run_at);
        let is_changed = planned_at != Some(job.next_run_at);
        if trigger == JobTrigger::Requested(job.job_id) || is_changed {
            return false;
        }
        let runs = self.runs.lock().unwrap_or_else(PoisonError::into_inner);
        let last = runs.get(&job.job_id);
        last.is_some_and(|last| now.saturating_duration_since(*last) < SHORTEST_PAUSE)
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        household::{DeviceId, Timestamp},
        job::{JobKind, JobOutcome, JobResult},
    };

    use super::*;

    fn job(number: u8) -> Job {
        let zero = Timestamp { unix_millis: 0 };
        Job {
            job_id: JobId::from_bytes([number; 16]),
            kind: JobKind::Unknown,
            needs: Vec::new(),
            every_minutes: 720,
            next_run_at: zero,
            claim: None,
            last_run: Some(JobResult {
                device_id: DeviceId::from_bytes([1; 16]),
                finished_at: zero,
                outcome: JobOutcome::Succeeded(0),
                last_success_at: Some(zero),
                failed_runs: 0,
                next_run_at: zero,
            }),
        }
    }

    #[test]
    fn a_job_has_a_pause_unless_somebody_waits() {
        let runs = RecentRuns::default();
        let start = Instant::now();
        let is_too_soon = |job: &Job, trigger, after| {
            runs.is_too_soon(job, trigger, start + Duration::from_mins(after))
        };
        let synced = JobTrigger::Synced;
        assert!(!is_too_soon(&job(1), synced, 0));
        runs.add(job(1).job_id, start);
        assert!(is_too_soon(&job(1), synced, 0));
        assert!(is_too_soon(
            &job(1),
            JobTrigger::Requested(job(2).job_id),
            9
        ));
        assert!(!is_too_soon(&job(1), synced, 10));
        assert!(!is_too_soon(&job(2), synced, 0));
        let requested = JobTrigger::Requested(job(1).job_id);
        assert!(!is_too_soon(&job(1), requested, 0));
        let changed = Job {
            next_run_at: Timestamp { unix_millis: 1 },
            ..job(1)
        };
        assert!(!is_too_soon(&changed, synced, 0));
    }
}
