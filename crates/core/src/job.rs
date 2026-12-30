//! Data types of the work in the background: plain data without behaviour.

use serde::{Deserialize, Serialize};

use crate::{
    household::{AreaId, DeviceId, FeedId, JobId, Timestamp},
    server_problem::ServerProblem,
};

/// Work that one device does for all others that can see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub job_id: JobId,
    pub kind: JobKind,
    /// A device without all of these leaves the job alone.
    pub needs: Vec<DeviceCapability>,
    pub every_minutes: u32,
    pub next_run_at: Timestamp,
    /// Who works on it right now.
    pub claim: Option<JobClaim>,
    /// Only the latest result is kept.
    pub last_run: Option<JobResult>,
}

/// What there is to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobKind {
    Feed(FeedId),
    /// Written by a newer app.
    Unknown,
}

/// What a device must be able to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum DeviceCapability {
    MainsPower,
    /// Written by a newer app.
    Unknown,
}

/// That a device works on a job, for a limited time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobClaim {
    pub device_id: DeviceId,
    pub claimed_at: Timestamp,
    pub until: Timestamp,
}

/// How a run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobResult {
    pub device_id: DeviceId,
    pub finished_at: Timestamp,
    pub outcome: JobOutcome,
    pub last_success_at: Option<Timestamp>,
    /// In a row, up to now.
    pub failed_runs: u32,
    pub next_run_at: Timestamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value")]
pub enum JobOutcome {
    /// Holds how many entries could not be read.
    Succeeded(u32),
    /// What the job was for is gone.
    Cancelled,
    Failed(ServerProblem),
}

/// A job and the area it is kept in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobEntry {
    pub job: Job,
    pub area_id: AreaId,
}

/// A job that this device should run now, as it was when that was decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueJob {
    pub job: Job,
    pub area_id: AreaId,
}

/// What a device can do right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceStatus {
    pub device_id: DeviceId,
    pub has_mains_power: bool,
    pub seen_at: Timestamp,
}

/// A status and the area it is kept in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusEntry {
    pub status: DeviceStatus,
    pub area_id: AreaId,
}

/// Why this device looks for due jobs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobTrigger {
    /// The devices have synced.
    Synced,
    /// Somebody uses the app.
    Started,
    /// Nothing else happened for some time.
    Scheduled,
    /// Somebody wants this job to run now.
    Requested(JobId),
}

/// What a device is called.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceName {
    pub device_id: DeviceId,
    pub name: String,
}

/// What a job is called on the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobName {
    pub job_id: JobId,
    /// Two areas may have a job with the same identifier.
    pub area_id: AreaId,
    pub name: String,
}

/// Everything that happens in the background.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackgroundSummary {
    pub rows: Vec<BackgroundRow>,
}

/// A job as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackgroundRow {
    pub job_id: String,
    /// Missing for a job this app does not know.
    pub name: Option<String>,
    /// When it last worked.
    pub last_success_at: Option<Timestamp>,
    /// Which device tried it last, if it is still known.
    pub device_name: Option<String>,
    pub next_run_at: Timestamp,
    pub state: BackgroundState,
}

/// Whether somebody should know something about a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum BackgroundState {
    Fine,
    /// No device can do it at the moment.
    Waiting(DeviceCapability),
    Problem(JobOutcome),
    UnknownKind,
}

#[cfg(test)]
pub(crate) mod test_data {
    use super::*;

    pub const FEED: FeedId = FeedId::from_bytes([7; 16]);
    pub const JOB: JobId = JobId::from_bytes([7; 16]);
    pub const FAMILY: AreaId = AreaId::from_bytes([1; 16]);
    pub const MINUTE: i64 = 60_000;
    /// The job is due then.
    pub const NOON: Timestamp = Timestamp {
        unix_millis: 1_798_286_400_000,
    };

    pub const fn device(number: u8) -> DeviceId {
        DeviceId::from_bytes([number; 16])
    }

    pub fn after_noon(minutes: i64) -> Timestamp {
        Timestamp {
            unix_millis: NOON.unix_millis + minutes * MINUTE,
        }
    }

    /// Every quarter of an hour, never run so far.
    pub fn new_job() -> Job {
        Job {
            job_id: JOB,
            kind: JobKind::Feed(FEED),
            needs: Vec::new(),
            every_minutes: 15,
            next_run_at: NOON,
            claim: None,
            last_run: None,
        }
    }

    /// For ten minutes.
    pub fn claim(number: u8, claimed_at: Timestamp) -> JobClaim {
        JobClaim {
            device_id: device(number),
            claimed_at,
            until: Timestamp {
                unix_millis: claimed_at.unix_millis + 10 * MINUTE,
            },
        }
    }

    pub fn success(number: u8, finished_at: Timestamp) -> JobResult {
        JobResult {
            device_id: device(number),
            finished_at,
            outcome: JobOutcome::Succeeded(0),
            last_success_at: Some(finished_at),
            failed_runs: 0,
            next_run_at: Timestamp {
                unix_millis: finished_at.unix_millis + 15 * MINUTE,
            },
        }
    }

    pub fn status(number: u8, has_mains_power: bool, seen_at: Timestamp) -> DeviceStatus {
        DeviceStatus {
            device_id: device(number),
            has_mains_power,
            seen_at,
        }
    }

    pub fn in_family(status: DeviceStatus) -> StatusEntry {
        StatusEntry {
            status,
            area_id: FAMILY,
        }
    }
}
