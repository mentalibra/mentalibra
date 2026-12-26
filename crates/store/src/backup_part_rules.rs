//! Decides whether what is in a backup belongs together.

use mentalibra_core::{
    device_log::{DeviceAccess, DeviceLog, DeviceState, RemovalDecisions},
    device_log_rules::DeviceLogRules,
    disputed_removals::DisputedRemovals,
    household::AreaDocument,
    household_document_mapper::HouseholdDocumentMapper,
};

use crate::backup::FamilyBackup;

/// Checks the family part of a backup.
#[derive(Debug)]
pub struct BackupPartRules;

impl BackupPartRules {
    /// The device that says it made the backup, if it belonged to that person
    /// and to the household then. Answers count only where the log itself
    /// shows a dispute.
    pub fn find_author(
        family: &FamilyBackup,
        log: &DeviceLog,
        decisions: &RemovalDecisions,
    ) -> Option<DeviceAccess> {
        let undecided = DeviceLogRules::decide_access(log, &RemovalDecisions::default());
        let decisions = DisputedRemovals::take_over(decisions, &undecided);
        let access = DeviceLogRules::decide_access(log, &decisions);
        access.devices.into_iter().find(|device| {
            device.device_id == family.device_id
                && device.member_id == family.member_id
                && device.state == DeviceState::Active
        })
    }

    /// The document, if it is the family area the backup names and somebody
    /// is in it.
    pub fn check_family(family: &FamilyBackup, document: AreaDocument) -> Option<AreaDocument> {
        let documents = [document];
        let area_id = HouseholdDocumentMapper::find_family_area(&documents)?;
        let household = HouseholdDocumentMapper::read_household(&documents);
        let [document] = documents;
        (area_id == family.area_id && !household.members.is_empty()).then_some(document)
    }
}
