//! Turns what a page sends about a responsibility into a draft, and back.

use mentalibra_core::{
    household::MemberId, responsibility::Responsibility, responsibility_draft::ResponsibilityDraft,
};

use crate::dialog::ResponsibilityInput;

/// Spaces around the title are left out. Those in the knowledge stay, because
/// it is compared with what is stored. The page hands back identifiers it was
/// given. Anything else names nobody.
impl From<ResponsibilityInput> for ResponsibilityDraft {
    fn from(input: ResponsibilityInput) -> Self {
        let person_ids = input.person_ids.iter();
        Self {
            title: input.title.trim().to_owned(),
            person_ids: person_ids.filter_map(|id| MemberId::parse(id)).collect(),
            remembering: (&input.remembering).into(),
            doing: (&input.doing).into(),
            knowledge: input.knowledge,
            follow_up_days: input.follow_up_days,
        }
    }
}

/// What the form begins with.
impl From<&Responsibility> for ResponsibilityInput {
    fn from(responsibility: &Responsibility) -> Self {
        let person_ids = responsibility.person_ids.iter();
        Self {
            title: responsibility.title.clone(),
            person_ids: person_ids.map(ToString::to_string).collect(),
            remembering: responsibility.owners.remembering.into(),
            doing: responsibility.owners.doing.into(),
            knowledge: responsibility.knowledge.clone(),
            follow_up_days: responsibility.follow_up_days,
        }
    }
}
