//! Changing a list.

use crate::{list::HouseholdList, local_time::LocalTime};

/// Brings a decision into an existing list.
#[derive(Debug)]
pub struct ListUpdate;

impl ListUpdate {
    pub fn rename(list: HouseholdList, name: String) -> HouseholdList {
        HouseholdList { name, ..list }
    }

    /// The list in the trash. Its entries stay as they are, so that all of
    /// them can come back.
    pub fn trash(list: HouseholdList, local_time: &LocalTime) -> HouseholdList {
        HouseholdList {
            trashed_at: Some(local_time.now),
            ..list
        }
    }

    pub fn restore(list: HouseholdList) -> HouseholdList {
        HouseholdList {
            trashed_at: None,
            ..list
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{household::Timestamp, list_draft::test_data::list};

    #[test]
    fn a_decision_changes_nothing_else() {
        let now = Timestamp { unix_millis: 9 };
        let local_time = LocalTime {
            now,
            today: date(2026, 12, 25),
            time_zone: "UTC".into(),
        };
        let trashed = HouseholdList {
            trashed_at: Some(now),
            ..list(1)
        };
        assert_eq!(ListUpdate::trash(list(1), &local_time), trashed);
        assert_eq!(ListUpdate::restore(trashed), list(1));
        let renamed = HouseholdList {
            name: "Drugstore".into(),
            ..list(1)
        };
        assert_eq!(ListUpdate::rename(list(1), "Drugstore".into()), renamed);
    }
}
