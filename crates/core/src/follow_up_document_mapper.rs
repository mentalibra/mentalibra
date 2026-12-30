//! Translates between what only my own devices know about asking again and the
//! background document.

use automerge::{ROOT, ReadDoc};
use jiff::civil::Date;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    area_schema as schema,
    document_fields::{put, read_all},
    event_time_codec::{from_json, to_json},
    follow_up::{PrivateFollowUps, ReliefAgreement, TaskPause},
    household::{AreaDocument, DoingId, MemberId, ResponsibilityId, TaskId},
};

/// Writes and reads pauses and agreements, each as a single value at the root.
#[derive(Debug)]
pub struct FollowUpDocumentMapper;

#[derive(Serialize, Deserialize)]
struct StoredPause {
    number: u32,
    until: Date,
}

#[derive(Serialize, Deserialize)]
struct StoredAgreement {
    doing_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    member_id: Option<String>,
}

impl FollowUpDocumentMapper {
    /// Of two pauses written at the same time the longer one counts. Of two
    /// agreements none does: one of them may have taken the other one back.
    pub fn list(area: &AreaDocument) -> PrivateFollowUps {
        let pauses = list_values(area, schema::PAUSE, TaskId::parse);
        let agreements = list_values(area, schema::RELIEF, ResponsibilityId::parse);
        PrivateFollowUps {
            pauses: pauses
                .filter_map(|(task_id, pauses)| to_pause(task_id, pauses))
                .collect(),
            agreements: agreements
                .filter_map(|(responsibility_id, agreements)| match &agreements[..] {
                    [agreement] => to_agreement(responsibility_id, agreement),
                    _ => None,
                })
                .collect(),
        }
    }

    /// Never makes a pause of the same occurrence shorter.
    pub fn write_pause(mut area: AreaDocument, pause: &TaskPause) -> AreaDocument {
        let mut stored = Self::list(&area).pauses.into_iter();
        let is_covered = stored.any(|stored| {
            stored.task_id == pause.task_id
                && stored.number == pause.number
                && stored.until >= pause.until
        });
        if !is_covered {
            let key = schema::pause_key(pause.task_id);
            let pause = StoredPause {
                number: pause.number,
                until: pause.until,
            };
            put(&mut area.document, &ROOT, &key, to_json(&pause));
        }
        area
    }

    /// Without a member it is still written, so that it counts against an
    /// agreement made on another device at the same time.
    pub fn write_agreement(mut area: AreaDocument, agreement: &ReliefAgreement) -> AreaDocument {
        let key = schema::relief_key(agreement.responsibility_id);
        let member_id = agreement.relief_member_id;
        let stored = StoredAgreement {
            doing_id: agreement.doing_id.to_string(),
            member_id: member_id.map(|member_id| member_id.to_string()),
        };
        put(&mut area.document, &ROOT, &key, to_json(&stored));
        area
    }

    /// The text of an agreement with another member in place of the former
    /// one. `None` if it cannot be read.
    pub(crate) fn replace_relief(text: &str, former: MemberId, new: MemberId) -> Option<String> {
        let mut stored: StoredAgreement = from_json(text)?;
        if stored.member_id == Some(former.to_string()) {
            stored.member_id = Some(new.to_string());
        }
        Some(to_json(&stored))
    }
}

/// Every key that starts with `prefix`, with all the different texts written
/// there at the same time.
fn list_values<Id>(
    area: &AreaDocument,
    prefix: &'static str,
    parse: impl Fn(&str) -> Option<Id>,
) -> impl Iterator<Item = (Id, Vec<String>)> {
    let document = &area.document;
    document.keys(ROOT).filter_map(move |key| {
        let id = parse(key.strip_prefix(prefix)?)?;
        let (counting, others) = read_all(document, &ROOT, &key, |text| Some(text.to_owned()));
        Some((id, counting.into_iter().chain(others).collect()))
    })
}

fn to_pause(task_id: TaskId, texts: Vec<String>) -> Option<TaskPause> {
    let pauses = decode_all::<StoredPause>(&texts).map(|stored| TaskPause {
        task_id,
        number: stored.number,
        until: stored.until,
    });
    pauses.max_by_key(|pause| (pause.number, pause.until))
}

fn decode_all<T: DeserializeOwned>(texts: &[String]) -> impl Iterator<Item = T> {
    texts.iter().filter_map(|text| from_json(text))
}

fn to_agreement(responsibility_id: ResponsibilityId, text: &str) -> Option<ReliefAgreement> {
    let stored: StoredAgreement = from_json(text)?;
    let member_id = stored.member_id;
    Some(ReliefAgreement {
        responsibility_id,
        doing_id: DoingId::parse(&stored.doing_id)?,
        relief_member_id: member_id.and_then(|member_id| MemberId::parse(&member_id)),
    })
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{
        area_merge::AreaMerge, household::AreaId,
        household_document_mapper::HouseholdDocumentMapper, reminder::test_data::PARTNER,
    };

    fn background() -> AreaDocument {
        HouseholdDocumentMapper::write_background_document(AreaId::from_bytes([1; 16]))
    }

    fn pause(number: u32, day: i8) -> TaskPause {
        TaskPause {
            task_id: TaskId::from_bytes([2; 16]),
            number,
            until: date(2027, 1, day),
        }
    }

    fn agreement(doing: u8, relief_member_id: Option<MemberId>) -> ReliefAgreement {
        ReliefAgreement {
            responsibility_id: ResponsibilityId::from_bytes([3; 16]),
            doing_id: DoingId::from_bytes([doing; 16]),
            relief_member_id,
        }
    }

    fn list(area: &AreaDocument) -> PrivateFollowUps {
        FollowUpDocumentMapper::list(area)
    }

    /// What both devices see after each of them changed the same area.
    fn merge(
        change: impl FnOnce(AreaDocument) -> AreaDocument,
        other: impl FnOnce(AreaDocument) -> AreaDocument,
    ) -> PrivateFollowUps {
        let mut area = background();
        let fork = AreaDocument {
            area_id: area.area_id,
            document: area.document.fork(),
        };
        let (one, two) = (change(area), other(fork));
        let merged = AreaMerge::run(one.clone(), two.clone()).unwrap().document;
        let other_way = AreaMerge::run(two, one).unwrap().document;
        assert_eq!(list(&merged), list(&other_way));
        list(&merged)
    }

    #[test]
    fn pauses_and_agreements_come_back_as_they_were() {
        let area = FollowUpDocumentMapper::write_pause(background(), &pause(1, 10));
        let agreed = agreement(1, Some(PARTNER));
        let area = FollowUpDocumentMapper::write_agreement(area, &agreed);
        let expected = PrivateFollowUps {
            pauses: vec![pause(1, 10)],
            agreements: vec![agreed],
        };
        assert_eq!(list(&area), expected);
        let area = FollowUpDocumentMapper::write_agreement(area, &agreement(1, None));
        assert_eq!(list(&area).agreements, [agreement(1, None)]);
        assert_eq!(list(&background()), PrivateFollowUps::default());
    }

    #[test]
    fn a_pause_never_gets_shorter_for_the_same_occurrence() {
        let write = |second| {
            let area = FollowUpDocumentMapper::write_pause(background(), &pause(2, 10));
            list(&FollowUpDocumentMapper::write_pause(area, &second)).pauses
        };
        assert_eq!(write(pause(2, 9)), [pause(2, 10)]);
        assert_eq!(write(pause(2, 11)), [pause(2, 11)]);
        assert_eq!(write(pause(3, 9)), [pause(3, 9)]);
        let other = TaskPause {
            task_id: TaskId::from_bytes([9; 16]),
            ..pause(2, 9)
        };
        assert_eq!(write(other), [pause(2, 10), other]);
    }

    #[test]
    fn of_two_pauses_at_the_same_time_the_longer_one_counts() {
        let write = |pause| move |area| FollowUpDocumentMapper::write_pause(area, &pause);
        for (one, other, expected) in [
            (pause(1, 10), pause(1, 12), pause(1, 12)),
            (pause(2, 10), pause(1, 12), pause(2, 10)),
        ] {
            assert_eq!(merge(write(one), write(other)).pauses, [expected]);
        }
    }

    #[test]
    fn of_two_agreements_at_the_same_time_none_counts() {
        let write =
            |agreement| move |area| FollowUpDocumentMapper::write_agreement(area, &agreement);
        let agreed = agreement(1, Some(PARTNER));
        let both = merge(write(agreed), write(agreement(1, None)));
        assert_eq!(both.agreements, []);
        assert_eq!(merge(write(agreed), write(agreed)).agreements, [agreed]);
    }

    #[test]
    fn what_cannot_be_read_does_not_count() {
        let mut area = background();
        let good = StoredAgreement {
            doing_id: DoingId::from_bytes([1; 16]).to_string(),
            member_id: Some("nobody".into()),
        };
        let bad = StoredAgreement {
            doing_id: "nothing".into(),
            member_id: None,
        };
        for (key, value) in [
            ("pause:nothing".into(), "{}".to_owned()),
            (schema::pause_key(TaskId::from_bytes([1; 16])), "{}".into()),
            (
                schema::relief_key(ResponsibilityId::from_bytes([1; 16])),
                to_json(&bad),
            ),
            (
                schema::relief_key(ResponsibilityId::from_bytes([3; 16])),
                to_json(&good),
            ),
        ] {
            put(&mut area.document, &ROOT, &key, value);
        }
        let expected = PrivateFollowUps {
            pauses: Vec::new(),
            agreements: vec![agreement(1, None)],
        };
        assert_eq!(list(&area), expected);
    }
}
