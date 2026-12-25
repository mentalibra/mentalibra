//! Merging two versions of an area.

use crate::{
    area_history::{AreaHistory, JoinedHistory},
    history_repair::HistoryRepair,
    household::AreaDocument,
};

/// Two versions of an area, brought together.
#[derive(Debug, Clone)]
pub struct MergedArea {
    pub document: AreaDocument,
    /// The histories contradicted each other. Only a changed app writes that.
    pub is_repaired: bool,
}

/// Why two versions of an area could not be merged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeProblem {
    /// The documents belong to different areas.
    DifferentAreas,
    /// Automerge refused the other document's changes.
    Rejected(String),
}

/// Merges two versions of the same area.
#[derive(Debug)]
pub struct AreaMerge;

impl AreaMerge {
    /// Brings the changes of both versions of an area together, also if they
    /// contradict each other.
    pub fn run(mine: AreaDocument, other: AreaDocument) -> Result<MergedArea, MergeProblem> {
        match AreaHistory::join(mine, other)? {
            JoinedHistory::Joined(merged) => Ok(*merged),
            JoinedHistory::Split(versions) => {
                let [mine, other] = *versions;
                HistoryRepair::resolve_contradictions(mine, other)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::household_document_mapper::{
        HouseholdDocumentMapper, test_data::founding_documents,
    };

    fn with_relay(area: AreaDocument, url: &str) -> AreaDocument {
        HouseholdDocumentMapper::write_relays(area, &[url.to_string()])
    }

    #[test]
    fn changes_of_both_versions_are_kept() {
        let mut mine = founding_documents().remove(0);
        let other = AreaDocument {
            area_id: mine.area_id,
            document: mine.document.fork(),
        };
        let merged = AreaMerge::run(with_relay(mine, "a"), with_relay(other, "b")).unwrap();
        assert!(!merged.is_repaired);
        let household = HouseholdDocumentMapper::read_household(&[merged.document]);
        assert_eq!(household.relay_urls, ["a", "b"]);
    }

    #[test]
    fn different_areas_do_not_merge() {
        let mut areas = founding_documents();
        let private = areas.remove(1);
        assert_eq!(
            AreaMerge::run(areas.remove(0), private).err(),
            Some(MergeProblem::DifferentAreas)
        );
    }

    #[test]
    fn contradicting_histories_are_repaired() {
        // A plain clone keeps the writer's identity, so both versions claim
        // to be the same writer's next change.
        let mut family = founding_documents().remove(0);
        family.document.commit();
        let one = with_relay(family.clone(), "a");
        let other = with_relay(family, "b");
        let merged = AreaMerge::run(one, other).unwrap();
        assert!(merged.is_repaired);
        let household = HouseholdDocumentMapper::read_household(&[merged.document]);
        assert_eq!(household.relay_urls, ["a", "b"]);
    }
}
