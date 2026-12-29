//! Finding responsibilities among those of the family.

use std::collections::BTreeSet;

use crate::{
    household::{MemberId, ResponsibilityId},
    responsibility::{Owners, PartOwner, Responsibility},
};

/// Looks through responsibilities.
#[derive(Debug)]
pub struct ResponsibilityEntries;

impl ResponsibilityEntries {
    pub fn find(
        responsibilities: Vec<Responsibility>,
        responsibility_id: ResponsibilityId,
    ) -> Option<Responsibility> {
        let mut responsibilities = responsibilities.into_iter();
        responsibilities.find(|one| one.responsibility_id == responsibility_id)
    }

    /// Opens the parts of whoever is no member, or not any more. Any device
    /// could have written them, and nobody would take care.
    pub fn keep_owners(
        mut responsibilities: Vec<Responsibility>,
        member_ids: &BTreeSet<MemberId>,
    ) -> Vec<Responsibility> {
        for responsibility in &mut responsibilities {
            let Owners {
                remembering, doing, ..
            } = &mut responsibility.owners;
            for part in [remembering, doing] {
                if matches!(part, PartOwner::Member(owner) if !member_ids.contains(owner)) {
                    *part = PartOwner::Nobody;
                }
            }
        }
        responsibilities
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        reminder::test_data::{ME, PARTNER},
        responsibility::test_data::{owners, shoes},
    };

    #[test]
    fn a_responsibility_is_found_by_its_identifier() {
        let car = Responsibility {
            responsibility_id: ResponsibilityId::from_bytes([2; 16]),
            ..shoes()
        };
        let all = vec![shoes(), car.clone()];
        let find = |number| {
            let responsibility_id = ResponsibilityId::from_bytes([number; 16]);
            ResponsibilityEntries::find(all.clone(), responsibility_id)
        };
        assert_eq!(find(2), Some(car));
        assert_eq!(find(3), None);
    }

    #[test]
    fn parts_of_somebody_who_is_no_member_are_open() {
        let with = |remembering, doing| Responsibility {
            owners: owners(1, remembering, doing),
            ..shoes()
        };
        let keep = |one| ResponsibilityEntries::keep_owners(vec![one], &BTreeSet::from([ME]));
        let (me, gone) = (PartOwner::Member(ME), PartOwner::Member(PARTNER));
        let (open, app) = (PartOwner::Nobody, PartOwner::Mentalibra);
        assert_eq!(keep(with(me, gone)), [with(me, open)]);
        assert_eq!(keep(with(gone, me)), [with(open, me)]);
        assert_eq!(keep(with(app, open)), [with(app, open)]);
    }
}
