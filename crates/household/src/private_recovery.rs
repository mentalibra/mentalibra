//! Fetches the private entries of a member who came back from a backup.

use mentalibra_core::{
    device_log::HouseholdAccess, household_document_mapper::HouseholdDocumentMapper,
    member_replacement::MemberReplacement,
    member_succession_document_mapper::MemberSuccessionDocumentMapper,
    private_entry_copy::PrivateEntryCopy,
};
use mentalibra_store::{backup::OpenedPrivate, keys::KeyedArea};

use crate::{
    household_devices::HouseholdDevices, member_succession_rules::MemberSuccessionRules,
    restore_interactors::RecoverEntriesOutcome, restored_household::remove_fetched_events,
    session::OpenHousehold,
};

/// Works out what the private area looks like afterwards.
#[derive(Debug)]
pub struct PrivateRecovery;

impl PrivateRecovery {
    /// The outcome, and the private area if anything was missing there.
    pub fn run(
        open: OpenHousehold,
        access: &HouseholdAccess,
        part: &OpenedPrivate,
    ) -> (RecoverEntriesOutcome, Option<KeyedArea>) {
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        let device_id = open.keyring.device_id;
        let family_id = open.keyring.family_key.area_id;
        let mut documents = open.documents.iter();
        let family = documents.find(|area| area.area_id == family_id).cloned();
        let Some((family, own)) = family.zip(open.into_private_area()) else {
            return (RecoverEntriesOutcome::Locked, None);
        };
        let successions = MemberSuccessionDocumentMapper::list(&family);
        let me = HouseholdDevices::find_active(access, device_id).map(|device| device.member_id);
        let today = MemberSuccessionRules::find_present_member(
            &successions,
            &household,
            access,
            part.member_id,
        );
        // Somebody who never lost a device is who they always were.
        let today = today.map_or(part.member_id, |member| member.member_id);
        if me != Some(today) {
            return (RecoverEntriesOutcome::OtherPerson, None);
        }
        let steps = MemberSuccessionRules::find_valid(&successions, &household, access);
        // Private feeds are in no backup, so neither is what they brought.
        let former = remove_fetched_events(part.document.clone());
        let former = steps.iter().fold(former, |former, step| {
            MemberReplacement::replace(former, step.former_member_id, &step.member)
        });
        let copied = PrivateEntryCopy::copy(&former, own.document, &family);
        let private = (copied.entry_count > 0).then_some(KeyedArea {
            document: copied.private,
            key: own.key,
        });
        (
            RecoverEntriesOutcome::Recovered(copied.entry_count),
            private,
        )
    }
}
