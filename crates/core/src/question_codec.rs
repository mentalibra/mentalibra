//! The stored form of a question and its answer.

use serde::{Deserialize, Serialize};

use crate::{
    event_time_codec::{from_json, to_json},
    household::MemberId,
    next_step::{NextStep, TaskTemplate},
    next_step_codec::{MOST_BYTES, StoredStep, decode_steps, encode_steps},
    next_step_rules::NextStepRules,
    question::{Answer, Question},
    size::SizeKind,
    size_rules::SizeRules,
};

/// Writes each as one JSON text: the question of one device and the steps of
/// another must not come together.
#[derive(Debug)]
pub(crate) struct QuestionCodec;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub(crate) enum StoredQuestion {
    YesNo {
        yes: Vec<StoredStep>,
        no: Vec<StoredStep>,
    },
    Size {
        person: String,
        kind: StoredKind,
        new: Vec<StoredStep>,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StoredKind {
    Shoes,
    Clothes,
    Other(String),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
enum StoredAnswer {
    Yes,
    No,
    SizeFits,
    NewSize {
        person: String,
        kind: StoredKind,
        value: String,
    },
}

impl QuestionCodec {
    pub fn encode(question: &Question) -> String {
        to_json(&encode_question(question))
    }

    /// `None` if a part of it is broken, unknown or more than the rules allow.
    pub fn decode(text: &str) -> Option<Question> {
        if text.len() > MOST_BYTES {
            return None;
        }
        let question = decode_question(from_json(text)?)?;
        let is_fine = NextStepRules::check_question(&question).is_ok();
        is_fine.then_some(question)
    }

    pub fn encode_answer(answer: &Answer) -> String {
        to_json(&match answer {
            Answer::Yes => StoredAnswer::Yes,
            Answer::No => StoredAnswer::No,
            Answer::SizeFits => StoredAnswer::SizeFits,
            Answer::NewSize {
                person_id,
                kind,
                value,
            } => StoredAnswer::NewSize {
                person: person_id.to_string(),
                kind: encode_kind(kind),
                value: value.clone(),
            },
        })
    }

    /// `None` if it is broken or more than the rules allow.
    pub fn decode_answer(text: &str) -> Option<Answer> {
        Some(match from_json(text)? {
            StoredAnswer::Yes => Answer::Yes,
            StoredAnswer::No => Answer::No,
            StoredAnswer::SizeFits => Answer::SizeFits,
            StoredAnswer::NewSize {
                person,
                kind,
                value,
            } => {
                let kind = decode_kind(kind);
                SizeRules::check_kind(&kind).ok()?;
                SizeRules::check_value(&value).ok()?;
                Answer::NewSize {
                    person_id: MemberId::parse(&person)?,
                    kind,
                    value,
                }
            }
        })
    }

    /// The same question with another member in place of the former one.
    pub fn replace_member(text: &str, former: MemberId, new: MemberId) -> Option<String> {
        let mut question = Self::decode(text)?;
        replace_in_question(&mut question, former, new);
        Some(Self::encode(&question))
    }

    pub fn replace_answer_member(text: &str, former: MemberId, new: MemberId) -> Option<String> {
        let mut answer = Self::decode_answer(text)?;
        replace_in_answer(&mut answer, former, new);
        Some(Self::encode_answer(&answer))
    }
}

pub(crate) fn encode_question(question: &Question) -> StoredQuestion {
    match question {
        Question::YesNo { on_yes, on_no } => StoredQuestion::YesNo {
            yes: encode_steps(on_yes),
            no: encode_steps(on_no),
        },
        Question::Size {
            person_id,
            kind,
            on_new,
        } => StoredQuestion::Size {
            person: person_id.to_string(),
            kind: encode_kind(kind),
            new: encode_steps(on_new),
        },
    }
}

pub(crate) fn decode_question(stored: StoredQuestion) -> Option<Question> {
    Some(match stored {
        StoredQuestion::YesNo { yes, no } => Question::YesNo {
            on_yes: decode_steps(yes)?,
            on_no: decode_steps(no)?,
        },
        StoredQuestion::Size { person, kind, new } => Question::Size {
            person_id: MemberId::parse(&person)?,
            kind: decode_kind(kind),
            on_new: decode_steps(new)?,
        },
    })
}

fn encode_kind(kind: &SizeKind) -> StoredKind {
    match kind {
        SizeKind::Shoes => StoredKind::Shoes,
        SizeKind::Clothes => StoredKind::Clothes,
        SizeKind::Other(label) => StoredKind::Other(label.clone()),
    }
}

fn decode_kind(kind: StoredKind) -> SizeKind {
    match kind {
        StoredKind::Shoes => SizeKind::Shoes,
        StoredKind::Clothes => SizeKind::Clothes,
        StoredKind::Other(label) => SizeKind::Other(label),
    }
}

/// Also in every question that would only be asked later.
pub(crate) fn replace_in_steps(steps: &mut [NextStep], former: MemberId, new: MemberId) {
    for step in steps {
        if let NextStep::CreateTask(TaskTemplate {
            question,
            next_steps,
            ..
        }) = step
        {
            replace_in_steps(next_steps, former, new);
            if let Some(question) = question {
                replace_in_question(question, former, new);
            }
        }
    }
}

fn replace_in_question(question: &mut Question, former: MemberId, new: MemberId) {
    match question {
        Question::YesNo { on_yes, on_no } => {
            replace_in_steps(on_yes, former, new);
            replace_in_steps(on_no, former, new);
        }
        Question::Size {
            person_id, on_new, ..
        } => {
            if *person_id == former {
                *person_id = new;
            }
            replace_in_steps(on_new, former, new);
        }
    }
}

pub(crate) fn replace_in_answer(answer: &mut Answer, former: MemberId, new: MemberId) {
    if let Answer::NewSize { person_id, .. } = answer
        && *person_id == former
    {
        *person_id = new;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        next_step::test_data::template,
        question::test_data::{new_size, shoes_fit, sold},
        size::test_data::draft,
    };

    fn helmet() -> Question {
        Question::Size {
            person_id: draft().person_id,
            kind: SizeKind::Other("Helmet".to_owned()),
            on_new: Vec::new(),
        }
    }

    fn clothes() -> Question {
        Question::Size {
            person_id: draft().person_id,
            kind: SizeKind::Clothes,
            on_new: Vec::new(),
        }
    }

    #[test]
    fn questions_and_answers_are_read_as_they_were_written() {
        for question in [shoes_fit(), sold(), helmet(), clothes()] {
            let text = QuestionCodec::encode(&question);
            assert_eq!(QuestionCodec::decode(&text), Some(question));
        }
        for answer in [Answer::Yes, Answer::No, Answer::SizeFits, new_size("31")] {
            let text = QuestionCodec::encode_answer(&answer);
            assert_eq!(QuestionCodec::decode_answer(&text), Some(answer));
        }
    }

    #[test]
    fn what_another_device_makes_up_is_no_question() {
        let good = QuestionCodec::encode(&shoes_fit());
        let person = draft().person_id.to_string();
        let endless = |steps: &str| format!(r#"{{"yes_no":{{"yes":[{steps}],"no":[]}}}}"#);
        let many = vec![r#""end_group""#; 1000].join(",");
        for text in [
            "",
            "[]",
            &good.replace(&person, "nobody"),
            &good.replace("shoes\"", "wings\""),
            &good.replace(r#""kind""#, r#""colour""#),
            &good.replace("Buy shoes in {value}", ""),
            &endless(&many),
            &format!("{good}{}", " ".repeat(MOST_BYTES)),
        ] {
            assert_eq!(QuestionCodec::decode(text), None, "{text:.80}");
        }
        let longest = format!("{good}{}", " ".repeat(MOST_BYTES - good.len()));
        assert_eq!(QuestionCodec::decode(&longest), Some(shoes_fit()));
        for text in ["", r#""perhaps""#, r#"{"new_size":{"value":"31"}}"#] {
            assert_eq!(QuestionCodec::decode_answer(text), None, "{text}");
        }
        let person_id = draft().person_id;
        let value = "31".to_owned();
        let nameless = Answer::NewSize {
            person_id,
            kind: SizeKind::Other(String::new()),
            value,
        };
        for answer in [new_size(" "), new_size(&"3".repeat(1000)), nameless] {
            let text = QuestionCodec::encode_answer(&answer);
            assert_eq!(QuestionCodec::decode_answer(&text), None);
        }
        let odd = QuestionCodec::encode_answer(&new_size("31")).replace(&person, "odd");
        assert_eq!(QuestionCodec::decode_answer(&odd), None);
    }

    #[test]
    fn the_new_member_is_asked_about_wherever_the_former_one_was() {
        const NEW: MemberId = MemberId::from_bytes([0xcc; 16]);
        const OTHER: MemberId = MemberId::from_bytes([0xdd; 16]);
        let former = draft().person_id;
        let later = |question| {
            NextStep::CreateTask(TaskTemplate {
                question: Some(question),
                ..template(1, "Later", 1)
            })
        };
        let after = |question| {
            NextStep::CreateTask(TaskTemplate {
                next_steps: vec![later(question)],
                ..template(2, "Then", 1)
            })
        };
        let yes_no = |on_yes, on_no| Question::YesNo { on_yes, on_no };
        for question in [
            shoes_fit(),
            yes_no(vec![later(shoes_fit())], vec![]),
            yes_no(vec![], vec![after(shoes_fit())]),
            Question::Size {
                person_id: OTHER,
                kind: SizeKind::Shoes,
                on_new: vec![later(shoes_fit())],
            },
        ] {
            let text = QuestionCodec::encode(&question);
            // Three levels are more than the rules allow, not more than this.
            let mut replaced = question.clone();
            replace_in_question(&mut replaced, former, NEW);
            let expected = text.replace(&former.to_string(), &NEW.to_string());
            assert_eq!(QuestionCodec::encode(&replaced), expected);
            assert_ne!(expected, text);
        }
        let text = QuestionCodec::encode(&shoes_fit());
        let replaced = QuestionCodec::replace_member(&text, former, NEW).unwrap();
        assert!(replaced.contains(&NEW.to_string()));
        assert_eq!(
            QuestionCodec::replace_member(&text, OTHER, NEW),
            Some(text.clone())
        );
        assert_eq!(QuestionCodec::replace_member("odd", former, NEW), None);
        let text = QuestionCodec::encode_answer(&new_size("31"));
        let replaced = QuestionCodec::replace_answer_member(&text, former, NEW).unwrap();
        assert!(replaced.contains(&NEW.to_string()));
        let same = QuestionCodec::replace_answer_member(&text, OTHER, NEW);
        assert_eq!(same, Some(text));
        assert_eq!(
            QuestionCodec::replace_answer_member("odd", former, NEW),
            None
        );
    }
}
