//! Changing a responsibility.

use crate::{
    local_time::LocalTime, responsibility::Responsibility, responsibility_draft::ResponsibilityEdit,
};

/// Brings a decision into an existing responsibility.
#[derive(Debug)]
pub struct ResponsibilityUpdate;

impl ResponsibilityUpdate {
    /// Only what differs between the two drafts. Who owns a part is not
    /// changed here, because nobody was asked.
    ///
    /// `None` if the text of the knowledge has changed since the form showed
    /// it and was changed there as well. One of the two would be lost.
    pub fn apply(mut stored: Responsibility, edit: ResponsibilityEdit) -> Option<Responsibility> {
        let ResponsibilityEdit { before, after, .. } = edit;
        if after.knowledge != before.knowledge {
            if stored.knowledge != before.knowledge {
                return None;
            }
            stored.knowledge = after.knowledge;
        }
        if after.title != before.title {
            stored.title = after.title;
        }
        if after.follow_up_days != before.follow_up_days {
            stored.follow_up_days = after.follow_up_days;
        }
        for removed in before.person_ids.difference(&after.person_ids) {
            stored.person_ids.remove(removed);
        }
        let added = after.person_ids.difference(&before.person_ids);
        stored.person_ids.extend(added);
        Some(stored)
    }

    pub fn trash(responsibility: Responsibility, local_time: &LocalTime) -> Responsibility {
        Responsibility {
            trashed_at: Some(local_time.now),
            ..responsibility
        }
    }

    pub fn restore(responsibility: Responsibility) -> Responsibility {
        Responsibility {
            trashed_at: None,
            ..responsibility
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::{
        reminder::test_data::{CHILD, ME, PARTNER, TODAY, local},
        responsibility::{PartOwner, test_data::shoes},
        responsibility_draft::{ResponsibilityDraft, test_data::shoes_draft},
    };

    fn edit(after: ResponsibilityDraft) -> ResponsibilityEdit {
        ResponsibilityEdit {
            responsibility_id: shoes().responsibility_id,
            before: shoes_draft(),
            after,
        }
    }

    /// Somebody else changed everything while the form was open.
    fn changed_meanwhile() -> Responsibility {
        Responsibility {
            title: "Boots".into(),
            person_ids: BTreeSet::from([CHILD, PARTNER]),
            follow_up_days: 7,
            ..shoes()
        }
    }

    #[test]
    fn everything_typed_is_applied() {
        let after = ResponsibilityDraft {
            title: "Clothes".into(),
            person_ids: BTreeSet::from([ME]),
            knowledge: "Size 32".into(),
            follow_up_days: 5,
            ..shoes_draft()
        };
        let changed = ResponsibilityUpdate::apply(shoes(), edit(after.clone())).unwrap();
        assert_eq!(ResponsibilityDraft::from(&changed), after);
    }

    #[test]
    fn what_was_left_alone_stays_as_it_is_now() {
        let same = ResponsibilityUpdate::apply(changed_meanwhile(), edit(shoes_draft()));
        assert_eq!(same, Some(changed_meanwhile()));
        let after = ResponsibilityDraft {
            person_ids: BTreeSet::from([ME]),
            ..shoes_draft()
        };
        let changed = ResponsibilityUpdate::apply(changed_meanwhile(), edit(after)).unwrap();
        assert_eq!(changed.person_ids, BTreeSet::from([ME, PARTNER]));
        assert_eq!(changed.title, "Boots");
    }

    #[test]
    fn two_texts_never_replace_each_other() {
        let stored = Responsibility {
            knowledge: "Size 32".into(),
            ..shoes()
        };
        let with = |knowledge: &str| {
            edit(ResponsibilityDraft {
                title: "Clothes".into(),
                knowledge: knowledge.into(),
                ..shoes_draft()
            })
        };
        let outdated = ResponsibilityUpdate::apply(stored.clone(), with("Size 33"));
        assert_eq!(outdated, None);
        let untouched = with(&shoes_draft().knowledge);
        let changed = ResponsibilityUpdate::apply(stored, untouched).unwrap();
        assert_eq!(changed.knowledge, "Size 32");
        assert_eq!(changed.title, "Clothes");
    }

    #[test]
    fn the_form_never_assigns_a_part() {
        let after = ResponsibilityDraft {
            remembering: PartOwner::Member(PARTNER),
            doing: PartOwner::Nobody,
            ..shoes_draft()
        };
        let changed = ResponsibilityUpdate::apply(shoes(), edit(after));
        assert_eq!(changed, Some(shoes()));
    }

    #[test]
    fn the_trash_gives_everything_back() {
        let trashed = ResponsibilityUpdate::trash(shoes(), &local(TODAY, 12, 0));
        assert_eq!(trashed.trashed_at, Some(local(TODAY, 12, 0).now));
        assert_eq!(ResponsibilityUpdate::restore(trashed), shoes());
    }
}
