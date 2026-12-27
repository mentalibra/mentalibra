//! Translates between jobs and the document of the area they are kept in.

use automerge::ScalarValue;
use serde::{Deserialize, Serialize};

use crate::{
    area_schema as schema,
    entry_fields::{EntryFields, Fields},
    event_time_codec::{from_json, to_json},
    household::{AreaDocument, DeviceId, FeedId, JobId, Timestamp},
    job::{
        DeviceCapability, DeviceStatus, Job, JobClaim, JobEntry, JobKind, JobOutcome, JobResult,
        StatusEntry,
    },
};

/// Writes and reads jobs and what the devices can do, each field on its own.
/// Who works on a job, how it ended and when it is due again are separate: a
/// device that stops in the middle never looks as if it had finished.
#[derive(Debug)]
pub struct JobDocumentMapper;

const MAINS_POWER: &str = "MainsPower";

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind")]
enum StoredKind {
    Feed { feed_id: String },
}

#[derive(Serialize, Deserialize)]
struct StoredClaim {
    device_id: String,
    claimed_at: Timestamp,
    until: Timestamp,
}

#[derive(Serialize, Deserialize)]
struct StoredResult {
    device_id: String,
    finished_at: Timestamp,
    outcome: JobOutcome,
    last_success_at: Option<Timestamp>,
    failed_runs: u32,
    next_run_at: Timestamp,
}

impl JobDocumentMapper {
    /// Writes what is to be done and when, only as far as it differs. Who
    /// works on it stays, and so does the last result.
    pub fn write(mut area: AreaDocument, job: &Job) -> AreaDocument {
        let prefix = schema::job_prefix(job.job_id);
        let stored = EntryFields::read(&area.document, &prefix);
        let needs: Vec<_> = job.needs.iter().map(encode_capability).collect();
        let every_minutes = i64::from(job.every_minutes);
        let wanted: [(&str, Option<ScalarValue>); 4] = [
            (schema::KIND, encode_kind(job.kind).map(Into::into)),
            (schema::NEEDS, Some(to_json(&needs).into())),
            (schema::EVERY_MINUTES, Some(every_minutes.into())),
            (
                schema::NEXT_RUN_AT,
                Some(job.next_run_at.unix_millis.into()),
            ),
        ];
        let changes = wanted
            .into_iter()
            .filter(|(field, value)| value.is_some() && stored.get(*field) != value.as_ref())
            .map(|(field, value)| (field.to_owned(), value));
        EntryFields::write(&mut area.document, &prefix, changes);
        area
    }

    /// Also if there is none.
    pub fn remove(mut area: AreaDocument, job_id: JobId) -> AreaDocument {
        EntryFields::remove(&mut area.document, &schema::job_prefix(job_id));
        area
    }

    /// Every job that says when it is due, ordered by identifier.
    pub fn list(area: &AreaDocument) -> Vec<JobEntry> {
        EntryFields::list_ids(&area.document, schema::JOB)
            .iter()
            .filter_map(|id| Self::find(area, JobId::parse(id)?))
            .collect()
    }

    pub fn find(area: &AreaDocument, job_id: JobId) -> Option<JobEntry> {
        let fields = EntryFields::read(&area.document, &schema::job_prefix(job_id));
        Some(JobEntry {
            job: decode(job_id, &fields)?,
            area_id: area.area_id,
        })
    }

    pub fn write_claim(mut area: AreaDocument, job_id: JobId, claim: &JobClaim) -> AreaDocument {
        let stored = StoredClaim {
            device_id: claim.device_id.to_string(),
            claimed_at: claim.claimed_at,
            until: claim.until,
        };
        let claim = (schema::CLAIM.to_owned(), Some(to_json(&stored).into()));
        EntryFields::write(&mut area.document, &schema::job_prefix(job_id), [claim]);
        area
    }

    /// Writes how the run ended and when the next one is due, and releases
    /// the job.
    pub fn write_result(mut area: AreaDocument, job_id: JobId, result: &JobResult) -> AreaDocument {
        let stored = StoredResult {
            device_id: result.device_id.to_string(),
            finished_at: result.finished_at,
            outcome: result.outcome,
            last_success_at: result.last_success_at,
            failed_runs: result.failed_runs,
            next_run_at: result.next_run_at,
        };
        let changes: [(String, Option<ScalarValue>); 3] = [
            (schema::CLAIM.into(), None),
            (schema::LAST_RUN.into(), Some(to_json(&stored).into())),
            (
                schema::NEXT_RUN_AT.into(),
                Some(result.next_run_at.unix_millis.into()),
            ),
        ];
        EntryFields::write(&mut area.document, &schema::job_prefix(job_id), changes);
        area
    }

    /// Forgets who worked on the job and how that ended. It is due at
    /// `next_run_at`.
    pub fn write_restart(
        mut area: AreaDocument,
        job_id: JobId,
        next_run_at: Timestamp,
    ) -> AreaDocument {
        let changes: [(String, Option<ScalarValue>); 3] = [
            (schema::CLAIM.into(), None),
            (schema::LAST_RUN.into(), None),
            (
                schema::NEXT_RUN_AT.into(),
                Some(next_run_at.unix_millis.into()),
            ),
        ];
        EntryFields::write(&mut area.document, &schema::job_prefix(job_id), changes);
        area
    }

    pub fn write_status(mut area: AreaDocument, status: &DeviceStatus) -> AreaDocument {
        let changes: [(String, Option<ScalarValue>); 2] = [
            (
                schema::HAS_MAINS_POWER.into(),
                Some(status.has_mains_power.into()),
            ),
            (
                schema::SEEN_AT.into(),
                Some(status.seen_at.unix_millis.into()),
            ),
        ];
        let prefix = schema::device_status_prefix(status.device_id);
        EntryFields::write(&mut area.document, &prefix, changes);
        area
    }

    /// What the devices said about themselves here, ordered by identifier.
    pub fn list_statuses(area: &AreaDocument) -> Vec<StatusEntry> {
        EntryFields::list_ids(&area.document, schema::DEVICE_STATUS)
            .iter()
            .filter_map(|id| {
                let device_id = DeviceId::parse(id)?;
                let prefix = schema::device_status_prefix(device_id);
                let fields = EntryFields::read(&area.document, &prefix);
                Some(StatusEntry {
                    status: DeviceStatus {
                        device_id,
                        has_mains_power: fields.get(schema::HAS_MAINS_POWER)?.as_bool()?,
                        seen_at: timestamp(&fields, schema::SEEN_AT)?,
                    },
                    area_id: area.area_id,
                })
            })
            .collect()
    }
}

/// `None` for what only a newer app knows. That is never overwritten.
fn encode_kind(kind: JobKind) -> Option<String> {
    match kind {
        JobKind::Feed(feed_id) => Some(to_json(&StoredKind::Feed {
            feed_id: feed_id.to_string(),
        })),
        JobKind::Unknown => None,
    }
}

const fn encode_capability(capability: &DeviceCapability) -> &'static str {
    match capability {
        DeviceCapability::MainsPower => MAINS_POWER,
        DeviceCapability::Unknown => "Unknown",
    }
}

/// `None` if it does not say how often it is to run, and from when on: two
/// devices may have changed and removed it at the same time.
fn decode(job_id: JobId, fields: &Fields) -> Option<Job> {
    Some(Job {
        job_id,
        kind: decode_kind(fields),
        needs: decode_needs(fields),
        every_minutes: u32::try_from(fields.get(schema::EVERY_MINUTES)?.as_i64()?).ok()?,
        next_run_at: timestamp(fields, schema::NEXT_RUN_AT)?,
        claim: decode_claim(fields),
        last_run: decode_result(fields),
    })
}

fn decode_kind(fields: &Fields) -> JobKind {
    let feed_id = json(fields, schema::KIND)
        .and_then(|StoredKind::Feed { feed_id }: StoredKind| FeedId::parse(&feed_id));
    feed_id.map_or(JobKind::Unknown, JobKind::Feed)
}

/// Whatever is unreadable is something this device cannot do.
fn decode_needs(fields: &Fields) -> Vec<DeviceCapability> {
    let Some(needs) = json::<Vec<String>>(fields, schema::NEEDS) else {
        return vec![DeviceCapability::Unknown];
    };
    let needs = needs.iter();
    needs
        .map(|need| match need.as_str() {
            MAINS_POWER => DeviceCapability::MainsPower,
            _ => DeviceCapability::Unknown,
        })
        .collect()
}

fn decode_claim(fields: &Fields) -> Option<JobClaim> {
    let stored: StoredClaim = json(fields, schema::CLAIM)?;
    Some(JobClaim {
        device_id: DeviceId::parse(&stored.device_id)?,
        claimed_at: stored.claimed_at,
        until: stored.until,
    })
}

fn decode_result(fields: &Fields) -> Option<JobResult> {
    let stored: StoredResult = json(fields, schema::LAST_RUN)?;
    Some(JobResult {
        device_id: DeviceId::parse(&stored.device_id)?,
        finished_at: stored.finished_at,
        outcome: stored.outcome,
        last_success_at: stored.last_success_at,
        failed_runs: stored.failed_runs,
        next_run_at: stored.next_run_at,
    })
}

fn json<T: serde::de::DeserializeOwned>(fields: &Fields, field: &str) -> Option<T> {
    from_json(fields.get(field)?.as_str()?)
}

fn timestamp(fields: &Fields, field: &str) -> Option<Timestamp> {
    let unix_millis = fields.get(field)?.as_i64()?;
    Some(Timestamp { unix_millis })
}

#[cfg(test)]
mod tests {
    use automerge::{AutoCommit, ROOT, ReadDoc, transaction::Transactable};

    use super::*;
    use crate::{job::test_data::*, server_problem::ServerProblem};

    fn empty_area() -> AreaDocument {
        AreaDocument {
            area_id: FAMILY,
            document: AutoCommit::new(),
        }
    }

    fn found(area: &AreaDocument) -> Job {
        let entry = JobDocumentMapper::find(area, JOB).unwrap();
        assert_eq!(entry.area_id, FAMILY);
        entry.job
    }

    fn set(area: &mut AreaDocument, field: &str, value: impl Into<ScalarValue>) {
        let key = format!("{}{field}", schema::job_prefix(JOB));
        area.document.put(ROOT, key, value).unwrap();
    }

    #[test]
    fn a_job_and_its_result_survive_storage() {
        let mut job = Job {
            needs: vec![DeviceCapability::MainsPower],
            ..new_job()
        };
        let area = JobDocumentMapper::write(empty_area(), &job);
        assert_eq!(found(&area), job);
        let listed = JobDocumentMapper::list(&area);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].job, job);

        let area = JobDocumentMapper::write_claim(area, JOB, &claim(1, NOON));
        job.claim = Some(claim(1, NOON));
        assert_eq!(found(&area), job);

        for outcome in [
            JobOutcome::Succeeded(3),
            JobOutcome::Cancelled,
            JobOutcome::Failed(ServerProblem::Refused(404)),
        ] {
            let result = JobResult {
                outcome,
                failed_runs: 2,
                last_success_at: None,
                ..success(1, after_noon(1))
            };
            let area = JobDocumentMapper::write_result(area.clone(), JOB, &result);
            let finished = Job {
                claim: None,
                next_run_at: result.next_run_at,
                last_run: Some(result),
                ..job.clone()
            };
            assert_eq!(found(&area), finished);
        }
    }

    #[test]
    fn two_results_at_the_same_time_become_the_same_one_everywhere() {
        let mut one = JobDocumentMapper::write(empty_area(), &new_job());
        let mut other = AreaDocument {
            area_id: one.area_id,
            document: one.document.fork(),
        };
        one = JobDocumentMapper::write_result(one, JOB, &success(1, after_noon(1)));
        other = JobDocumentMapper::write_result(other, JOB, &success(2, after_noon(2)));
        one.document.merge(&mut other.document).unwrap();
        other.document.merge(&mut one.document).unwrap();
        assert_eq!(found(&one), found(&other));
        assert!(found(&one).last_run.is_some());
    }

    #[test]
    fn a_job_written_again_keeps_who_works_on_it_and_how_it_ended() {
        let area = JobDocumentMapper::write(empty_area(), &new_job());
        let area = JobDocumentMapper::write_result(area, JOB, &success(1, NOON));
        let area = JobDocumentMapper::write_claim(area, JOB, &claim(1, NOON));
        let mut area = JobDocumentMapper::write(area, &new_job());
        assert_eq!(found(&area).claim, Some(claim(1, NOON)));
        assert_eq!(found(&area).last_run, Some(success(1, NOON)));
        assert_eq!(found(&area).next_run_at, NOON);
        let heads = area.document.get_heads();
        let mut area = JobDocumentMapper::write(area, &new_job());
        assert_eq!(area.document.get_heads(), heads, "nothing differs");
    }

    #[test]
    fn a_removed_job_is_gone() {
        let area = JobDocumentMapper::write(empty_area(), &new_job());
        let area = JobDocumentMapper::remove(area, JOB);
        assert_eq!(JobDocumentMapper::list(&area), []);
        assert_eq!(area.document.keys(ROOT).count(), 0);
        JobDocumentMapper::remove(area, JOB);
    }

    #[test]
    fn what_a_newer_app_wrote_is_unknown_but_stays() {
        let mut area = JobDocumentMapper::write(empty_area(), &new_job());
        set(&mut area, schema::KIND, r#"{"kind":"Mail"}"#);
        set(&mut area, schema::NEEDS, r#"["MainsPower","LargeModel"]"#);
        set(&mut area, schema::LAST_RUN, r#"{"outcome":"Better"}"#);
        let job = found(&area);
        assert_eq!(job.kind, JobKind::Unknown);
        let needs = [DeviceCapability::MainsPower, DeviceCapability::Unknown];
        assert_eq!(job.needs, needs);
        assert_eq!(job.last_run, None);
        let mut area = JobDocumentMapper::write(area, &job);
        let key = format!("{}{}", schema::job_prefix(JOB), schema::KIND);
        assert!(area.document.get(ROOT, key).unwrap().is_some());
        set(&mut area, schema::NEEDS, "nonsense");
        assert_eq!(found(&area).needs, [DeviceCapability::Unknown]);
    }

    #[test]
    fn a_job_without_a_time_or_a_rhythm_is_not_there() {
        for (field, value) in [
            (schema::NEXT_RUN_AT, ScalarValue::from("soon")),
            (schema::EVERY_MINUTES, (-1_i64).into()),
        ] {
            let mut area = JobDocumentMapper::write(empty_area(), &new_job());
            set(&mut area, field, value);
            assert_eq!(JobDocumentMapper::list(&area), []);
        }
    }

    #[test]
    fn every_device_has_a_status_of_its_own() {
        let mut area = empty_area();
        for number in [2, 1] {
            let status = status(number, number == 2, after_noon(number.into()));
            area = JobDocumentMapper::write_status(area, &status);
        }
        let area = JobDocumentMapper::write_status(area, &status(1, true, after_noon(9)));
        let expected = [
            in_family(status(1, true, after_noon(9))),
            in_family(status(2, true, after_noon(2))),
        ];
        assert_eq!(JobDocumentMapper::list_statuses(&area), expected);
    }
}
