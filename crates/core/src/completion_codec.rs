//! The stored form of a completion that stands on its own.

use serde::{Deserialize, Serialize};

use crate::{
    event_time_codec::{from_json, to_json},
    household::{DeviceId, MemberId, Timestamp},
    next_step_codec::NextStepCodec,
    question_codec::{QuestionCodec, replace_in_answer, replace_in_steps},
    task::Completion,
};

/// Writes a completion as one JSON text. Its number and device stand in the
/// key.
#[derive(Debug)]
pub(crate) struct CompletionCodec;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredCompletion {
    at: i64,
    on: String,
    by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    due: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    next_steps: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    answer: Option<String>,
}

impl CompletionCodec {
    pub fn encode_key(completion: &Completion) -> String {
        format!("{}:{}", completion.number, completion.device_id)
    }

    /// `None` for another spelling, too: the same would count twice.
    pub fn decode_key(key: &str) -> Option<(u32, DeviceId)> {
        let (number, device_id) = key.split_once(':')?;
        let number: u32 = number.parse().ok()?;
        let device_id = DeviceId::parse(device_id)?;
        (number > 0 && format!("{number}:{device_id}") == key).then_some((number, device_id))
    }

    pub fn encode(completion: &Completion) -> String {
        let steps = &completion.next_steps;
        to_json(&StoredCompletion {
            at: completion.at.unix_millis,
            on: completion.on.to_string(),
            by: completion.completed_by.to_string(),
            due: completion.due.map(|due| due.to_string()),
            next_steps: (!steps.is_empty()).then(|| NextStepCodec::encode(steps)),
            answer: completion.answer.as_ref().map(QuestionCodec::encode_answer),
        })
    }

    /// `None` if a part of it is broken: then it does not count.
    pub fn decode(key: &str, text: &str) -> Option<Completion> {
        let (number, device_id) = Self::decode_key(key)?;
        let stored: StoredCompletion = from_json(text)?;
        let due = stored.due.map(|due| due.parse().ok());
        if due == Some(None) {
            return None;
        }
        Some(Completion {
            number,
            device_id,
            due: due.flatten(),
            at: Timestamp {
                unix_millis: stored.at,
            },
            on: stored.on.parse().ok()?,
            completed_by: MemberId::parse(&stored.by)?,
            next_steps: match stored.next_steps {
                Some(steps) => NextStepCodec::decode(&steps)?,
                None => Vec::new(),
            },
            answer: match stored.answer {
                Some(answer) => Some(QuestionCodec::decode_answer(&answer)?),
                None => None,
            },
        })
    }

    /// The same with another member in place of the former one.
    pub fn replace_member(
        key: &str,
        text: &str,
        former: MemberId,
        new: MemberId,
    ) -> Option<String> {
        let mut completion = Self::decode(key, text)?;
        if completion.completed_by == former {
            completion.completed_by = new;
        }
        replace_in_steps(&mut completion.next_steps, former, new);
        if let Some(answer) = &mut completion.answer {
            replace_in_answer(answer, former, new);
        }
        Some(Self::encode(&completion))
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{
        next_step::test_data::after_listing, question::test_data::new_size,
        task::test_data::completion,
    };

    #[test]
    fn a_completion_is_read_as_it_was_written() {
        let plain = completion(3, date(2026, 3, 1));
        let full = Completion {
            due: Some(date(2026, 2, 28)),
            next_steps: after_listing(),
            answer: Some(new_size("31")),
            ..plain.clone()
        };
        for completion in [plain, full] {
            let key = CompletionCodec::encode_key(&completion);
            let text = CompletionCodec::encode(&completion);
            assert_eq!(CompletionCodec::decode(&key, &text), Some(completion));
        }
    }

    #[test]
    fn a_broken_one_does_not_count() {
        let completion = Completion {
            due: Some(date(2026, 2, 28)),
            next_steps: after_listing(),
            answer: Some(new_size("31")),
            ..completion(3, date(2026, 3, 1))
        };
        let key = CompletionCodec::encode_key(&completion);
        let text = CompletionCodec::encode(&completion);
        let decode = |key: &str, text: &str| CompletionCodec::decode(key, text);
        for key in ["", "3", "3:odd", &key.replace('3', "0"), &format!("0{key}")] {
            assert_eq!(decode(key, &text), None, "{key}");
        }
        for (good, bad) in [
            ("2026-02-28", "soon"),
            ("2026-03-01", "soon"),
            ("create", "eat"),
            ("new_size", "old_size"),
        ] {
            assert_eq!(decode(&key, &text.replace(good, bad)), None, "{bad}");
        }
    }
}
