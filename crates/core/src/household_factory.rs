//! Founding a household.

use crate::{
    device_log::EntryId,
    household::{Area, Device, Household, HouseholdDraft, Member, NewHouseholdIds, Timestamp},
    log_identifiers::LogIdentifiers,
};

/// Creates a household. Whoever founds it becomes its first member, with this
/// device and a private area.
#[derive(Debug)]
pub struct HouseholdFactory;

impl HouseholdFactory {
    /// The household as it is right after founding. `anchor` is its founding
    /// entry in the device log.
    pub fn create(
        draft: &HouseholdDraft,
        ids: &NewHouseholdIds,
        anchor: EntryId,
        now: Timestamp,
    ) -> Household {
        Household {
            household_id: LogIdentifiers::household_id(anchor),
            name: draft.household_name.clone(),
            founded_at: now,
            members: vec![Member {
                member_id: ids.member_id,
                name: draft.member_name.clone(),
            }],
            devices: vec![Device {
                device_id: ids.device_id,
                member_id: ids.member_id,
                name: draft.device_name.clone(),
                removal: None,
                joined_with_sheet: None,
                public_keys: ids.device_public_keys,
            }],
            areas: vec![Area {
                area_id: ids.private_area_id,
                member_id: ids.member_id,
            }],
            relay_urls: Vec::new(),
            recovery: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        household::{Device, Household, Member},
        household_document_mapper::test_data::{ANCHOR, NOW, draft, ids},
    };

    #[test]
    fn founder_is_the_first_member_with_device_and_private_area() {
        let ids = ids();
        assert_eq!(
            HouseholdFactory::create(&draft(), &ids, ANCHOR, NOW),
            Household {
                household_id: LogIdentifiers::household_id(ANCHOR),
                name: "Sample household".into(),
                founded_at: NOW,
                members: vec![Member {
                    member_id: ids.member_id,
                    name: "Alex".into(),
                }],
                devices: vec![Device {
                    device_id: ids.device_id,
                    member_id: ids.member_id,
                    name: "Test phone".into(),
                    removal: None,
                    joined_with_sheet: None,
                    public_keys: ids.device_public_keys,
                }],
                areas: vec![Area {
                    area_id: ids.private_area_id,
                    member_id: ids.member_id,
                }],
                relay_urls: Vec::new(),
                recovery: None,
            }
        );
    }
}
