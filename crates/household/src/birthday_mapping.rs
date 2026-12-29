//! Translates birthdays between dialog and core.

use mentalibra_core::{
    birthday::{BirthdayCandidate, BirthdayDraft, GiftPlan},
    household::MemberId,
};

use crate::dialog::{BirthdayInput, BirthdayRow};

/// `None` if it names somebody nobody can be. Spaces around the texts are left
/// out.
impl From<BirthdayInput> for Option<BirthdayDraft> {
    fn from(input: BirthdayInput) -> Self {
        let person_id = match input.person_id {
            Some(person_id) => Some(MemberId::parse(&person_id)?),
            None => None,
        };
        Some(BirthdayDraft {
            person_id,
            name: input.name.trim().to_owned(),
            birthday: input.birthday,
            title: input.title.trim().to_owned(),
            gift: input.gift.map(|gift| GiftPlan {
                title: gift.title.trim().to_owned(),
                ..gift
            }),
        })
    }
}

impl From<BirthdayCandidate> for BirthdayRow {
    fn from(candidate: BirthdayCandidate) -> Self {
        Self {
            person_id: candidate.person_id.to_string(),
            name: candidate.name,
            birth_date: candidate.birth_date,
            is_added: candidate.is_added,
        }
    }
}
