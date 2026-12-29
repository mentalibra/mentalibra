//! What the members are called.

use mentalibra_core::{household::MemberId, membership::Membership};

use crate::dialog::PersonName;

/// Everybody, and who of them I am.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MemberNames<'a> {
    pub persons: &'a [PersonName],
    pub membership: &'a Membership,
}

impl<'a> MemberNames<'a> {
    /// Every other member by name, in the order the pages show them.
    pub fn list_others(self) -> impl Iterator<Item = (MemberId, &'a str)> {
        let members = self.persons.iter().filter_map(|person| {
            let member_id = MemberId::parse(&person.person_id)?;
            Some((member_id, person.name.as_str()))
        });
        members.filter(move |(member_id, _)| {
            let Membership { me, member_ids, .. } = self.membership;
            member_id != me && member_ids.contains(member_id)
        })
    }

    /// Nobody is named who does not belong to the household any more.
    pub fn find_other(self, member_id: MemberId) -> Option<String> {
        let mut others = self.list_others();
        let other = others.find(|(other_id, _)| *other_id == member_id);
        other.map(|(_, name)| name.to_owned())
    }
}
