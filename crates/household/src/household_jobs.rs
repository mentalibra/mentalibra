//! The jobs that this device can see.

use mentalibra_core::{
    household::Timestamp,
    job::{DeviceStatus, DueJob, JobEntry, JobTrigger, StatusEntry},
    job_document_mapper::JobDocumentMapper,
    job_rules::JobRules,
};

use crate::{
    area_selection::AreaSelection,
    session::{OpenHousehold, Session},
};

/// Lists the jobs of the household.
#[derive(Debug)]
pub struct HouseholdJobs {
    session: Session,
}

impl HouseholdJobs {
    pub const fn new(session: Session) -> Self {
        Self { session }
    }

    /// The jobs and what the devices say they can do, of every open area.
    pub fn list(open: OpenHousehold) -> (Vec<JobEntry>, Vec<StatusEntry>) {
        let areas = AreaSelection::list(open);
        let documents = areas.iter().map(|visible| &visible.area.document);
        (
            documents
                .clone()
                .flat_map(JobDocumentMapper::list)
                .collect(),
            documents
                .flat_map(JobDocumentMapper::list_statuses)
                .collect(),
        )
    }

    /// The jobs this device should run now. None without a household.
    pub fn list_due(&self, trigger: JobTrigger, own: &DeviceStatus, now: Timestamp) -> Vec<DueJob> {
        let Some(open) = self.session.read_syncable_household() else {
            return Vec::new();
        };
        let family_area = open.keyring.family_key.area_id;
        let (jobs, statuses) = Self::list(open);
        JobRules::select_due(jobs, &statuses, trigger, own, family_area, now)
    }
}
