//! The stored form of who takes care of a task, in the layout that offers and
//! responsibilities need.

use serde::{Deserialize, Serialize};

use crate::{
    event_time_codec::{from_json, to_json},
    household::{AssignmentId, MemberId},
    task::Substitute,
};

/// Writes who has a task for good as one JSON text, and who has it only once
/// as another. Each makes sense only as a whole.
#[derive(Debug)]
pub(crate) struct TaskAssignmentCodec;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredAssignment {
    /// Missing if an older app chose the person.
    assignment_id: Option<String>,
    /// The occurrence it is for, if it is for one only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    number: Option<u32>,
    /// `null` for nobody.
    assignee: Option<String>,
}

impl TaskAssignmentCodec {
    pub fn encode_assignee(assignment_id: AssignmentId, assignee: Option<MemberId>) -> String {
        encode(Some(assignment_id), None, assignee)
    }

    pub fn decode_assignee(text: &str) -> Option<(AssignmentId, Option<MemberId>)> {
        let (assignment_id, number, assignee) = decode(text)?;
        let assignment_id = assignment_id.filter(|_| number.is_none())?;
        Some((assignment_id, assignee))
    }

    pub fn encode_substitute(substitute: &Substitute) -> String {
        let Substitute {
            number,
            assignee,
            assignment_id,
        } = *substitute;
        encode(assignment_id, Some(number), assignee)
    }

    /// Occurrences are counted from 1.
    pub fn decode_substitute(text: &str) -> Option<Substitute> {
        let (assignment_id, number, assignee) = decode(text)?;
        Some(Substitute {
            number: number.filter(|&number| number > 0)?,
            assignee,
            assignment_id,
        })
    }

    /// The same with another member in place of the former one.
    pub fn replace_member(text: &str, former: MemberId, new: MemberId) -> Option<String> {
        let (assignment_id, number, assignee) = decode(text)?;
        let assignee = assignee.map(|assignee| if assignee == former { new } else { assignee });
        Some(encode(assignment_id, number, assignee))
    }
}

fn encode(
    assignment_id: Option<AssignmentId>,
    number: Option<u32>,
    assignee: Option<MemberId>,
) -> String {
    to_json(&StoredAssignment {
        assignment_id: assignment_id.map(|id| id.to_string()),
        number,
        assignee: assignee.map(|id| id.to_string()),
    })
}

/// `None` if a part of it is broken: then nobody can tell who was meant.
fn decode(text: &str) -> Option<(Option<AssignmentId>, Option<u32>, Option<MemberId>)> {
    let stored: StoredAssignment = from_json(text)?;
    let assignment_id = stored.assignment_id.map(|id| AssignmentId::parse(&id));
    let assignee = stored.assignee.map(|id| MemberId::parse(&id));
    if assignment_id == Some(None) || assignee == Some(None) {
        return None;
    }
    Some((assignment_id.flatten(), stored.number, assignee.flatten()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reminder::test_data::{ME, PARTNER};

    const DRAWN: AssignmentId = AssignmentId::from_bytes([3; 16]);

    #[test]
    fn an_assignment_stays_the_same() {
        for assignee in [Some(ME), None] {
            let text = TaskAssignmentCodec::encode_assignee(DRAWN, assignee);
            let decoded = TaskAssignmentCodec::decode_assignee(&text);
            assert_eq!(decoded, Some((DRAWN, assignee)));
            assert_eq!(TaskAssignmentCodec::decode_substitute(&text), None);
            for assignment_id in [Some(DRAWN), None] {
                let substitute = Substitute {
                    number: 1,
                    assignee,
                    assignment_id,
                };
                let text = TaskAssignmentCodec::encode_substitute(&substitute);
                let decoded = TaskAssignmentCodec::decode_substitute(&text);
                assert_eq!(decoded, Some(substitute));
                assert_eq!(TaskAssignmentCodec::decode_assignee(&text), None);
            }
        }
    }

    #[test]
    fn what_makes_no_sense_is_not_read() {
        let text = TaskAssignmentCodec::encode_substitute(&Substitute {
            number: 1,
            assignee: Some(ME),
            assignment_id: Some(DRAWN),
        });
        for (part, broken) in [
            (ME.to_string(), "x"),
            (DRAWN.to_string(), "x"),
            ("\"number\":1".into(), "\"number\":0"),
            ("\"number\":1".into(), "\"urgent\":1"),
        ] {
            assert!(text.contains(&part), "{part}");
            let broken = text.replace(&part, broken);
            assert_eq!(TaskAssignmentCodec::decode_substitute(&broken), None);
        }
    }

    #[test]
    fn another_member_takes_only_their_place() {
        let text = |assignee| TaskAssignmentCodec::encode_assignee(DRAWN, assignee);
        let new = MemberId::from_bytes([0xcc; 16]);
        for (before, after) in [
            (Some(ME), Some(new)),
            (Some(PARTNER), Some(PARTNER)),
            (None, None),
        ] {
            let replaced = TaskAssignmentCodec::replace_member(&text(before), ME, new);
            assert_eq!(replaced, Some(text(after)));
        }
        assert_eq!(TaskAssignmentCodec::replace_member("?", ME, new), None);
    }
}
