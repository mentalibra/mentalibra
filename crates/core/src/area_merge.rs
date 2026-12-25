//! Merging two versions of an area.

use automerge::AutomergeError;

use crate::household::AreaDocument;

/// Why two versions of an area could not be merged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeProblem {
    /// The documents belong to different areas.
    DifferentAreas,
    /// One device wrote two different changes in the same place of its
    /// history. The versions can never be merged again.
    Split,
    /// Automerge refused the other document's changes.
    Rejected(String),
}

/// Merges two versions of the same area.
#[derive(Debug)]
pub struct AreaMerge;

impl AreaMerge {
    /// Brings the changes of both versions of an area together.
    pub fn run(
        mut mine: AreaDocument,
        mut other: AreaDocument,
    ) -> Result<AreaDocument, MergeProblem> {
        if mine.area_id != other.area_id {
            return Err(MergeProblem::DifferentAreas);
        }
        mine.document
            .merge(&mut other.document)
            .map_err(|error| match error {
                AutomergeError::DuplicateSeqNumber(..) => MergeProblem::Split,
                other => MergeProblem::Rejected(other.to_string()),
            })?;
        Ok(mine)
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
        let household = HouseholdDocumentMapper::read_household(&[merged]);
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
    fn contradicting_histories_do_not_merge() {
        // A plain clone keeps the writer's identity, so both versions claim
        // to be the same writer's next change.
        let family = founding_documents().remove(0);
        let one = with_relay(family.clone(), "a");
        let other = with_relay(family, "b");
        assert_eq!(AreaMerge::run(one, other).err(), Some(MergeProblem::Split));
    }
}
