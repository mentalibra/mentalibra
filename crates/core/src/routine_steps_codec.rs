//! The stored form of the steps of a routine.

use serde::{Deserialize, Serialize};

use crate::{
    event_time_codec::{from_json, to_json},
    household::StepId,
    routine::RoutineStep,
};

/// Far more than twenty steps need. Another device can write anything.
const MOST_BYTES: usize = 100_000;

/// Writes all steps as one JSON text. Order and durations make sense only
/// together, so that two devices must not mix them. Whatever this app does not
/// know in it makes all of it unreadable.
#[derive(Debug)]
pub(crate) struct RoutineStepsCodec;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredStep {
    id: String,
    title: String,
    minutes: u16,
    #[serde(default, skip_serializing_if = "is_false")]
    is_break: bool,
}

impl RoutineStepsCodec {
    pub fn encode(steps: &[RoutineStep]) -> String {
        let steps = steps.iter().map(|step| StoredStep {
            id: step.step_id.to_string(),
            title: step.title.clone(),
            minutes: step.minutes,
            is_break: step.is_break,
        });
        to_json(&steps.collect::<Vec<_>>())
    }

    pub fn decode(text: &str) -> Option<Vec<RoutineStep>> {
        if text.len() > MOST_BYTES {
            return None;
        }
        let steps: Vec<StoredStep> = from_json(text)?;
        let steps = steps.into_iter().map(|step| {
            Some(RoutineStep {
                step_id: StepId::parse(&step.id)?,
                title: step.title,
                minutes: step.minutes,
                is_break: step.is_break,
            })
        });
        steps.collect()
    }
}

/// The form that serde asks for.
#[allow(clippy::trivially_copy_pass_by_ref)]
const fn is_false(value: &bool) -> bool {
    !*value
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::routine::test_data::{evening_steps, step};

    #[test]
    fn steps_are_read_as_they_were_written() {
        let text = RoutineStepsCodec::encode(&evening_steps());
        assert_eq!(RoutineStepsCodec::decode(&text), Some(evening_steps()));
        let one = RoutineStepsCodec::encode(&[step(1, "Cook", 30)]);
        let id = "01".repeat(16);
        let expected = format!(r#"[{{"id":"{id}","title":"Cook","minutes":30}}]"#);
        assert_eq!(one, expected);
    }

    #[test]
    fn what_another_device_broke_is_no_step() {
        let id = "01".repeat(16);
        let good = format!(r#"{{"id":"{id}","title":"Cook","minutes":30}}"#);
        assert!(RoutineStepsCodec::decode(&format!("[{good}]")).is_some());
        for text in [
            "",
            "{}",
            r#"[{"id":"1","title":"Cook","minutes":30}]"#,
            &format!("[{good},5]"),
            &format!("[{}]", good.replace("30", "1000000")),
            &format!("[{}]", good.replace("30", "-1")),
            &format!("[{}]", good.replace('}', r#","color":"red"}"#)),
        ] {
            assert_eq!(RoutineStepsCodec::decode(text), None, "{text}");
        }
    }

    #[test]
    fn a_huge_text_is_not_even_read() {
        let text = |length: usize| {
            let empty = RoutineStepsCodec::encode(&[step(1, "", 5)]).len();
            RoutineStepsCodec::encode(&[step(1, &"x".repeat(length - empty), 5)])
        };
        assert_eq!(text(MOST_BYTES).len(), MOST_BYTES);
        assert!(RoutineStepsCodec::decode(&text(MOST_BYTES)).is_some());
        assert_eq!(RoutineStepsCodec::decode(&text(MOST_BYTES + 1)), None);
    }
}
