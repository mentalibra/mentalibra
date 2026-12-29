//! What the page about the work in the background shows.

use crate::{
    household::Timestamp,
    job::{
        BackgroundRow, BackgroundState, BackgroundSummary, DeviceName, JobEntry, JobKind, JobName,
        JobOutcome, StatusEntry,
    },
    job_rules::JobRules,
};

/// Builds the overview of all jobs.
#[derive(Debug)]
pub struct BackgroundOverview;

impl BackgroundOverview {
    /// The jobs by name. Those without one come last.
    pub fn build(
        jobs: &[JobEntry],
        statuses: &[StatusEntry],
        devices: &[DeviceName],
        names: &[JobName],
        now: Timestamp,
    ) -> BackgroundSummary {
        let mut rows: Vec<_> = jobs
            .iter()
            .map(|entry| build_row(entry, statuses, devices, names, now))
            .collect();
        rows.sort_by_cached_key(|row| {
            let name = row.name.as_ref();
            (name.is_none(), name.map(|name| name.to_lowercase()))
        });
        BackgroundSummary { rows }
    }
}

fn build_row(
    entry: &JobEntry,
    statuses: &[StatusEntry],
    devices: &[DeviceName],
    names: &[JobName],
    now: Timestamp,
) -> BackgroundRow {
    let job = &entry.job;
    let last_run = job.last_run.as_ref();
    let device_name = last_run.and_then(|last_run| {
        let mut devices = devices.iter();
        devices.find(|device| device.device_id == last_run.device_id)
    });
    let mut names = names.iter();
    BackgroundRow {
        job_id: job.job_id.to_string(),
        name: names
            .find(|name| (name.job_id, name.area_id) == (job.job_id, entry.area_id))
            .map(|name| name.name.clone()),
        last_success_at: last_run.and_then(|last_run| last_run.last_success_at),
        device_name: device_name.map(|device| device.name.clone()),
        next_run_at: job.next_run_at,
        state: find_state(entry, statuses, now),
    }
}

fn find_state(entry: &JobEntry, statuses: &[StatusEntry], now: Timestamp) -> BackgroundState {
    if entry.job.kind == JobKind::Unknown {
        return BackgroundState::UnknownKind;
    }
    if let Some(missing) = JobRules::find_missing_capability(entry, statuses, now) {
        return BackgroundState::Waiting(missing);
    }
    match entry.job.last_run.as_ref().map(|last_run| last_run.outcome) {
        None | Some(JobOutcome::Succeeded(0) | JobOutcome::Cancelled) => BackgroundState::Fine,
        Some(outcome) => BackgroundState::Problem(outcome),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        household::JobId,
        job::{DeviceCapability, Job, JobResult, test_data::*},
        server_problem::ServerProblem,
    };

    fn build(job: Job, statuses: &[StatusEntry]) -> BackgroundRow {
        let entry = JobEntry {
            job,
            area_id: FAMILY,
        };
        let devices = [2, 1].map(|number| DeviceName {
            device_id: device(number),
            name: format!("Device {number}"),
        });
        let names = [JobName {
            job_id: JOB,
            area_id: FAMILY,
            name: "Holidays".into(),
        }];
        let mut summary =
            BackgroundOverview::build(&[entry], statuses, &devices, &names, after_noon(1));
        assert_eq!(summary.rows.len(), 1);
        summary.rows.remove(0)
    }

    fn after(outcome: JobOutcome) -> Job {
        Job {
            next_run_at: after_noon(20),
            last_run: Some(JobResult {
                outcome,
                last_success_at: Some(NOON),
                ..success(1, after_noon(5))
            }),
            ..new_job()
        }
    }

    #[test]
    fn a_row_says_what_worked_where_and_what_comes_next() {
        let expected = BackgroundRow {
            job_id: JOB.to_string(),
            name: Some("Holidays".into()),
            last_success_at: Some(NOON),
            device_name: Some("Device 1".into()),
            next_run_at: after_noon(20),
            state: BackgroundState::Fine,
        };
        assert_eq!(build(after(JobOutcome::Succeeded(0)), &[]), expected);
        let new = BackgroundRow {
            last_success_at: None,
            device_name: None,
            next_run_at: NOON,
            ..expected
        };
        assert_eq!(build(new_job(), &[]), new);
    }

    #[test]
    fn a_problem_shows_until_a_run_works() {
        for (outcome, state) in [
            (JobOutcome::Cancelled, BackgroundState::Fine),
            (
                JobOutcome::Succeeded(2),
                BackgroundState::Problem(JobOutcome::Succeeded(2)),
            ),
            (
                JobOutcome::Failed(ServerProblem::Unreadable),
                BackgroundState::Problem(JobOutcome::Failed(ServerProblem::Unreadable)),
            ),
        ] {
            assert_eq!(build(after(outcome), &[]).state, state);
        }
    }

    #[test]
    fn a_job_that_nobody_can_do_says_what_it_waits_for() {
        let job = Job {
            needs: vec![DeviceCapability::MainsPower],
            ..new_job()
        };
        let waiting = BackgroundState::Waiting(DeviceCapability::MainsPower);
        let power = |has_power| [in_family(status(1, has_power, NOON))];
        assert_eq!(build(job.clone(), &power(false)).state, waiting);
        assert_eq!(build(job, &power(true)).state, BackgroundState::Fine);
    }

    #[test]
    fn a_job_of_a_newer_app_comes_last() {
        let named = |number: u8, kind| JobEntry {
            job: Job {
                job_id: JobId::from_bytes([number; 16]),
                kind,
                ..new_job()
            },
            area_id: FAMILY,
        };
        let jobs = [
            named(1, JobKind::Unknown),
            named(2, JobKind::Feed(FEED)),
            named(3, JobKind::Feed(FEED)),
        ];
        let names = [(2, "school"), (3, "Club")].map(|(number, name)| JobName {
            job_id: JobId::from_bytes([number; 16]),
            area_id: FAMILY,
            name: name.into(),
        });
        let summary = BackgroundOverview::build(&jobs, &[], &[], &names, NOON);
        let rows = summary.rows.iter().map(|row| row.name.as_deref());
        assert_eq!(
            rows.collect::<Vec<_>>(),
            [Some("Club"), Some("school"), None]
        );
        assert_eq!(summary.rows[2].state, BackgroundState::UnknownKind);
    }
}
