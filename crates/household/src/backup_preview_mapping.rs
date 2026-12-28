//! Turns an opened backup into what the page shows of it.

use mentalibra_core::household_document_mapper::HouseholdDocumentMapper;
use mentalibra_store::backup::{OpenedFamily, SealedPart};

use crate::dialog::{BackupMember, BackupPreview};

/// With the private part of the same file.
impl From<(&OpenedFamily, Option<&SealedPart>)> for BackupPreview {
    fn from((opened, private): (&OpenedFamily, Option<&SealedPart>)) -> Self {
        let documents = std::slice::from_ref(&opened.document);
        let household = HouseholdDocumentMapper::read_household(documents);
        let mut members = household.members.iter();
        let author = members.find(|member| member.member_id == opened.saved_by.device.member_id);
        Self {
            household_name: household.name.clone(),
            saved_at: opened.saved_at,
            saved_by_device: opened.saved_by.device.name.clone(),
            // Somebody's name can be missing after an old backup of a device
            // that never finished joining.
            saved_by_member: author.map_or_else(String::new, |member| member.name.clone()),
            saved_by_member_id: opened.saved_by.device.member_id.to_string(),
            has_private_part: private.is_some(),
            is_disputed: opened.saved_by.is_disputed,
            members: household
                .members
                .iter()
                .map(|member| BackupMember {
                    member_id: member.member_id.to_string(),
                    name: member.name.clone(),
                })
                .collect(),
        }
    }
}
