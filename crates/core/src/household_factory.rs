//! Founding a household.

use crate::{
    device_log::EntryId,
    household::{Area, Household, HouseholdDraft, Member, NewHouseholdIds, Timestamp},
    log_identifiers::LogIdentifiers,
};

/// Creates a household. Whoever founds it becomes its first member, with a
/// private area.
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
            device_names: Vec::new(),
            areas: vec![Area {
                area_id: ids.private_area_id,
                member_id: ids.member_id,
            }],
            relay_urls: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        household::{Household, Member},
        household_document_mapper::test_data::{ANCHOR, NOW, draft, ids},
    };

    #[test]
    fn founder_is_the_first_member_with_a_private_area() {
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
                device_names: Vec::new(),
                areas: vec![Area {
                    area_id: ids.private_area_id,
                    member_id: ids.member_id,
                }],
                relay_urls: Vec::new(),
            }
        );
    }
}
