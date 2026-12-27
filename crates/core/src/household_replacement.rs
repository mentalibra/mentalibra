//! Lets the content of a former household go on in a new one.

use automerge::{ROOT, ReadDoc};

use crate::{
    area_schema as schema,
    document_fields::{delete, map_in, new_map, put},
    household::{AreaDocument, HouseholdId, Timestamp},
    job_document_mapper::JobDocumentMapper,
};

/// What only the former devices are concerned with.
const OF_FORMER_DEVICES: [&str; 5] = [
    schema::FAMILY_KEY_UPDATE_OF,
    schema::BACKUP_STATUS,
    schema::SHEET_SEAL,
    schema::DEVICE_STATUS,
    schema::WAKE_ENDPOINT,
];

/// Writes another household identifier into the family area and forgets the
/// former devices.
#[derive(Debug)]
pub struct HouseholdReplacement;

impl HouseholdReplacement {
    /// Jobs stay, but nobody works on them any more, and they are due at once.
    pub fn replace(
        mut area: AreaDocument,
        household_id: HouseholdId,
        now: Timestamp,
    ) -> AreaDocument {
        let document = &mut area.document;
        let household = map_in(document, &ROOT, schema::HOUSEHOLD);
        put(document, &household, schema::ID, household_id.to_string());
        for field in document.keys(ROOT).collect::<Vec<_>>() {
            if OF_FORMER_DEVICES.iter().any(|kind| field.starts_with(kind)) {
                delete(document, &ROOT, &field);
            }
        }
        new_map(document, &ROOT, schema::DEVICE_NAMES);
        for entry in JobDocumentMapper::list(&area) {
            area = JobDocumentMapper::write_restart(area, entry.job.job_id, now);
        }
        area
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        device_log::SignedSeal,
        household::{DeviceId, FeedId, Household, JobId, SheetId, SignedKeyUpdate},
        household_document_mapper::{
            HouseholdDocumentMapper, area_id_in, test_data::founding_documents,
        },
        job::{Job, JobClaim, JobKind, JobOutcome, JobResult},
    };

    const NOW: Timestamp = Timestamp { unix_millis: 50 };

    fn household(area: &AreaDocument) -> Household {
        HouseholdDocumentMapper::read_household(std::slice::from_ref(area))
    }

    #[test]
    fn only_the_content_goes_on() {
        let device = DeviceId::from_bytes([8; 16]);
        let sheet = SheetId::from_bytes([1; 16]);
        let update = SignedKeyUpdate {
            bytes: vec![1],
            signature: [2; 64],
        };
        let area = founding_documents().remove(0);
        let area = HouseholdDocumentMapper::write_relays(area, &["https://relay.example".into()]);
        let before = household(&area);
        let area = HouseholdDocumentMapper::write_family_key_update(area, device, &update);
        let area = HouseholdDocumentMapper::write_device_name(area, device, "Old phone");
        let mut area = HouseholdDocumentMapper::write_sheet_seal(
            area,
            sheet,
            &SignedSeal {
                seal: [7; 32],
                signature: [8; 64],
            },
        );
        let status = format!("{}{device}", schema::BACKUP_STATUS);
        put(&mut area.document, &ROOT, &status, "2027-01-05");
        let seen = format!(
            "{}{}",
            schema::device_status_prefix(device),
            schema::SEEN_AT
        );
        put(&mut area.document, &ROOT, &seen, 5);
        let endpoint = format!("{}{device}", schema::WAKE_ENDPOINT);
        put(&mut area.document, &ROOT, &endpoint, vec![1]);
        let household_id = HouseholdId::from_bytes([9; 16]);
        let area = HouseholdReplacement::replace(area, household_id, NOW);
        assert_eq!(
            household(&area),
            Household {
                household_id,
                device_names: Vec::new(),
                ..before
            }
        );
        let kept: Vec<_> = area
            .document
            .keys(ROOT)
            .filter(|key| key.contains(':'))
            .collect();
        assert_eq!(kept, Vec::<String>::new());
        assert_eq!(area_id_in(&area.document), Some(area.area_id));
    }

    /// A former device had reserved the job far into the future.
    #[test]
    fn jobs_start_again_from_the_beginning() {
        let later = Timestamp { unix_millis: 9000 };
        let device_id = DeviceId::from_bytes([8; 16]);
        let job = Job {
            job_id: JobId::from_bytes([1; 16]),
            kind: JobKind::Feed(FeedId::from_bytes([2; 16])),
            needs: Vec::new(),
            every_minutes: 60,
            next_run_at: later,
            claim: None,
            last_run: None,
        };
        let result = JobResult {
            device_id,
            finished_at: NOW,
            outcome: JobOutcome::Succeeded(1),
            last_success_at: Some(NOW),
            failed_runs: 0,
            next_run_at: later,
        };
        let claim = JobClaim {
            device_id,
            claimed_at: NOW,
            until: later,
        };
        let area = JobDocumentMapper::write(founding_documents().remove(0), &job);
        let area = JobDocumentMapper::write_result(area, job.job_id, &result);
        let area = JobDocumentMapper::write_claim(area, job.job_id, &claim);
        let area = HouseholdReplacement::replace(area, HouseholdId::from_bytes([9; 16]), NOW);
        let jobs: Vec<_> = JobDocumentMapper::list(&area)
            .into_iter()
            .map(|entry| entry.job)
            .collect();
        assert_eq!(
            jobs,
            [Job {
                next_run_at: NOW,
                ..job
            }]
        );
    }
}
