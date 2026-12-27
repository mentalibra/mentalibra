//! What this device has done lately.

use std::{
    collections::BTreeMap,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use mentalibra_core::{
    household::{AreaId, JobId, Timestamp},
    job::{DueJob, JobTrigger},
};

/// Shorter than the pause after a failure, which must not be missed.
const SHORTEST_PAUSE: Duration = Duration::from_mins(10);

/// Remembers when this device last tried which job, whatever the clocks say.
/// Two devices whose clocks are far apart both think that the other one is
/// late, or that its plan makes no sense, and would take turns without end.
#[derive(Debug, Default)]
pub struct RecentRuns {
    runs: Mutex<BTreeMap<(AreaId, JobId), RecentRun>>,
}

#[derive(Debug)]
struct RecentRun {
    began_at: Instant,
    /// What it was planned for then.
    planned_for: Timestamp,
}

impl RecentRuns {
    /// Whatever became of it.
    pub fn add(&self, DueJob { job, area_id }: &DueJob, now: Instant) {
        let run = RecentRun {
            began_at: now,
            planned_for: job.next_run_at,
        };
        let mut runs = self.runs.lock().unwrap_or_else(PoisonError::into_inner);
        runs.insert((*area_id, job.job_id), run);
    }

    /// Whether the job is up again too soon. Not if somebody waits for it, or
    /// has planned it anew because of a change.
    pub fn is_too_soon(&self, due: &DueJob, trigger: JobTrigger, now: Instant) -> bool {
        let job = &due.job;
        if trigger == JobTrigger::Requested(job.job_id) {
            return false;
        }
        let planned_by_result = job.last_run.as_ref().map(|run| run.next_run_at);
        let runs = self.runs.lock().unwrap_or_else(PoisonError::into_inner);
        runs.get(&(due.area_id, job.job_id)).is_some_and(|last| {
            let is_known =
                [Some(last.planned_for), planned_by_result].contains(&Some(job.next_run_at));
            is_known && now.saturating_duration_since(last.began_at) < SHORTEST_PAUSE
        })
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        household::{DeviceId, Timestamp},
        job::{Job, JobKind, JobOutcome, JobResult},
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
        let in_area = |job: &Job, area| DueJob {
            job: job.clone(),
            area_id: AreaId::from_bytes([area; 16]),
        };
        let is_too_soon = |job: &Job, trigger, after| {
            runs.is_too_soon(
                &in_area(job, 1),
                trigger,
                start + Duration::from_mins(after),
            )
        };
        let synced = JobTrigger::Synced;
        assert!(!is_too_soon(&job(1), synced, 0));
        runs.add(&in_area(&job(1), 1), start);
        assert!(!runs.is_too_soon(&in_area(&job(1), 2), synced, start));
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
        // Tried without a result: nothing says when it is due again.
        let never_done = Job {
            last_run: None,
            ..job(3)
        };
        runs.add(&in_area(&never_done, 1), start);
        assert!(is_too_soon(&never_done, synced, 9));
        let changed = Job {
            next_run_at: Timestamp { unix_millis: 1 },
            ..never_done
        };
        assert!(!is_too_soon(&changed, synced, 9));
    }
}
