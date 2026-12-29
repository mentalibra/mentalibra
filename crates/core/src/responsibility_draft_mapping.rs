//! What the form of a responsibility begins with.

use crate::{responsibility::Responsibility, responsibility_draft::ResponsibilityDraft};

impl From<&Responsibility> for ResponsibilityDraft {
    fn from(responsibility: &Responsibility) -> Self {
        Self {
            title: responsibility.title.clone(),
            person_ids: responsibility.person_ids.clone(),
            remembering: responsibility.owners.remembering,
            doing: responsibility.owners.doing,
            knowledge: responsibility.knowledge.clone(),
            follow_up_days: responsibility.follow_up_days,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{responsibility::test_data::shoes, responsibility_draft::test_data::shoes_draft};

    #[test]
    fn the_form_begins_with_what_is_there() {
        assert_eq!(ResponsibilityDraft::from(&shoes()), shoes_draft());
    }
}
