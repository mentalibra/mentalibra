//! The stored form of what follows once a task is done.

use std::num::NonZeroU16;

use serde::{Deserialize, Serialize};

use crate::{
    event_time_codec::{from_json, to_json},
    household::{MemberId, NextStepId},
    next_step::{NextStep, TaskTemplate},
    next_step_rules::NextStepRules,
    question_codec::{StoredQuestion, decode_question, encode_question, replace_in_steps},
};

/// Far more than the steps need. Another device can write anything.
pub(crate) const MOST_BYTES: usize = 100_000;

/// Writes the steps as one JSON text: those of two devices must not come
/// together.
#[derive(Debug)]
pub(crate) struct NextStepCodec;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub(crate) enum StoredStep {
    CreateTask(StoredTemplate),
    EndSeries,
    EndGroup,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StoredTemplate {
    id: String,
    title: String,
    after_days: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    every_days: Option<NonZeroU16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ends_after_days: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    question: Option<StoredQuestion>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    next: Vec<StoredStep>,
}

impl NextStepCodec {
    pub fn encode(steps: &[NextStep]) -> String {
        to_json(&encode_steps(steps))
    }

    /// `None` if a part of it is broken, unknown or more than the rules allow:
    /// half of it would lead somewhere else.
    pub fn decode(text: &str) -> Option<Vec<NextStep>> {
        if text.len() > MOST_BYTES {
            return None;
        }
        let steps = decode_steps(from_json(text)?)?;
        NextStepRules::check(&steps).is_ok().then_some(steps)
    }

    /// The same with another member in place of the former one.
    pub fn replace_member(text: &str, former: MemberId, new: MemberId) -> Option<String> {
        let mut steps = Self::decode(text)?;
        replace_in_steps(&mut steps, former, new);
        Some(Self::encode(&steps))
    }
}

pub(crate) fn encode_template(template: &TaskTemplate) -> StoredTemplate {
    StoredTemplate {
        id: template.step_id.to_string(),
        title: template.title.clone(),
        after_days: template.after_days,
        every_days: template.repeat_every_days,
        ends_after_days: template.ends_after_days,
        question: template.question.as_ref().map(encode_question),
        next: encode_steps(&template.next_steps),
    }
}

pub(crate) fn encode_steps(steps: &[NextStep]) -> Vec<StoredStep> {
    let steps = steps.iter().map(|step| match step {
        NextStep::CreateTask(template) => StoredStep::CreateTask(encode_template(template)),
        NextStep::EndSeries => StoredStep::EndSeries,
        NextStep::EndGroup => StoredStep::EndGroup,
    });
    steps.collect()
}

pub(crate) fn decode_template(stored: StoredTemplate) -> Option<TaskTemplate> {
    Some(TaskTemplate {
        step_id: NextStepId::parse(&stored.id)?,
        title: stored.title,
        after_days: stored.after_days,
        repeat_every_days: stored.every_days,
        ends_after_days: stored.ends_after_days,
        question: match stored.question {
            Some(question) => Some(decode_question(question)?),
            None => None,
        },
        next_steps: decode_steps(stored.next)?,
    })
}

pub(crate) fn decode_steps(stored: Vec<StoredStep>) -> Option<Vec<NextStep>> {
    stored.into_iter().map(decode_step).collect()
}

fn decode_step(stored: StoredStep) -> Option<NextStep> {
    Some(match stored {
        StoredStep::CreateTask(template) => NextStep::CreateTask(decode_template(template)?),
        StoredStep::EndSeries => NextStep::EndSeries,
        StoredStep::EndGroup => NextStep::EndGroup,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        next_step::test_data::{after_listing, template},
        question::test_data::shoes_fit,
        size::test_data::draft,
    };

    fn asking() -> NextStep {
        NextStep::CreateTask(TaskTemplate {
            question: Some(shoes_fit()),
            ..template(1, "Do the shoes fit?", 5)
        })
    }

    #[test]
    fn a_question_further_down_asks_about_the_new_member() {
        const NEW: MemberId = MemberId::from_bytes([0xcc; 16]);
        let former = draft().person_id;
        let text = NextStepCodec::encode(&[asking()]);
        let replaced = NextStepCodec::replace_member(&text, former, NEW);
        let expected = text.replace(&former.to_string(), &NEW.to_string());
        assert_ne!(expected, text);
        assert_eq!(replaced, Some(expected));
        assert_eq!(NextStepCodec::replace_member("odd", former, NEW), None);
    }

    #[test]
    fn steps_are_read_as_they_were_written() {
        let ending = TaskTemplate {
            ends_after_days: Some(60),
            next_steps: vec![NextStep::EndSeries],
            ..template(9, "Extend", 5)
        };
        for steps in [
            Vec::new(),
            after_listing(),
            vec![NextStep::CreateTask(ending)],
            vec![asking()],
        ] {
            let text = NextStepCodec::encode(&steps);
            assert_eq!(NextStepCodec::decode(&text), Some(steps));
        }
    }

    #[test]
    fn whatever_another_device_makes_up_leads_to_nothing() {
        let id = "01".repeat(16);
        let step = |rest: &str| {
            format!(r#"[{{"create_task":{{"id":"{id}","title":"a","after_days":1{rest}}}}}]"#)
        };
        assert!(NextStepCodec::decode(&step("")).is_some());
        let nested = |inner: &str| step(&format!(r#","next":{inner}"#));
        let mut deep = step("");
        for _ in 0..200 {
            deep = nested(&deep);
        }
        let many = format!("[{}]", vec![r#""end_group""#; 1000].join(","));
        for text in [
            "",
            "{}",
            r#"["fly"]"#,
            &step(r#","every_days":0"#),
            &step(r#","wings":2"#),
            &step(r#","question":{"size":{"person":"odd","kind":"shoes","new":[]}}"#),
            &step("").replace(&id, "odd"),
            &nested(&nested(&step(""))),
            &deep,
            &many,
            &format!("[{}]", " ".repeat(MOST_BYTES)),
        ] {
            assert_eq!(NextStepCodec::decode(text), None, "{text:.80}");
        }
        let longest = format!("[{}]", " ".repeat(MOST_BYTES - 2));
        assert_eq!(NextStepCodec::decode(&longest), Some(Vec::new()));
    }
}
