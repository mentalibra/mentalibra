//! Joining two versions of an area the way Automerge does.

use automerge::AutomergeError;

use crate::{
    area_merge::{MergeProblem, MergedArea},
    household::AreaDocument,
};

/// What became of two versions of an area.
#[derive(Debug)]
pub enum JoinedHistory {
    Joined(Box<MergedArea>),
    /// Somebody wrote two different changes in the same place. Together the
    /// two versions still have every change.
    Split(Box<[AreaDocument; 2]>),
}

/// Joins histories that belong together.
#[derive(Debug)]
pub struct AreaHistory;

impl AreaHistory {
    /// Brings the changes of both versions together, unless they contradict
    /// each other.
    pub fn join(
        mut mine: AreaDocument,
        mut other: AreaDocument,
    ) -> Result<JoinedHistory, MergeProblem> {
        if mine.area_id != other.area_id {
            return Err(MergeProblem::DifferentAreas);
        }
        match mine.document.merge(&mut other.document) {
            Ok(_) => Ok(JoinedHistory::Joined(Box::new(MergedArea {
                document: mine,
                is_repaired: false,
            }))),
            Err(AutomergeError::DuplicateSeqNumber(..)) => {
                Ok(JoinedHistory::Split(Box::new([mine, other])))
            }
            Err(error) => Err(MergeProblem::Rejected(error.to_string())),
        }
    }
}
