//! The responsibilities of the household.

use std::collections::BTreeSet;

use mentalibra_core::{
    household::{MemberId, ResponsibilityId},
    responsibility::Responsibility,
    responsibility_document_mapper::ResponsibilityDocumentMapper,
    responsibility_draft::ResponsibilityProblem,
    responsibility_entries::ResponsibilityEntries,
    visibility::Visibility,
};
use mentalibra_store::save_error::SaveError;
use serde::Serialize;

use crate::{area_changes::AreaChanges, area_selection::VisibleArea, session::Session};

/// How changing a responsibility ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum ChangeResponsibilityOutcome {
    Saved,
    Invalid(ResponsibilityProblem),
    Missing,
    /// It is no longer as the page showed it.
    Outdated,
}

/// Keeps responsibilities in the family area: they share out work between
/// everybody, which only works in the open. Nothing can change them between
/// finding and saving, not even a sync.
#[derive(Debug, Clone)]
pub struct HouseholdResponsibilities {
    session: Session,
    area_changes: AreaChanges,
}

impl HouseholdResponsibilities {
    pub const fn new(session: Session, area_changes: AreaChanges) -> Self {
        Self {
            session,
            area_changes,
        }
    }

    /// Also those in the trash. Parts of whoever is not in `member_ids` are
    /// open.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn list(&self, member_ids: &BTreeSet<MemberId>) -> Vec<Responsibility> {
        let family = self.session.read_open_household().into_family_area();
        let responsibilities = ResponsibilityDocumentMapper::list(&family.document);
        ResponsibilityEntries::keep_owners(responsibilities, member_ids)
    }

    /// The same from open areas. A private one has none.
    pub fn list_from(
        areas: &[VisibleArea],
        member_ids: &BTreeSet<MemberId>,
    ) -> Vec<Responsibility> {
        let family = areas
            .iter()
            .filter(|visible| visible.visibility == Visibility::Shared);
        let responsibilities =
            family.flat_map(|visible| ResponsibilityDocumentMapper::list(&visible.area.document));
        ResponsibilityEntries::keep_owners(responsibilities.collect(), member_ids)
    }

    /// Saves a new responsibility.
    pub fn save(&self, responsibility: &Responsibility) -> Result<(), SaveError> {
        self.area_changes.save_new(
            |open| {
                let mut family = open.into_family_area();
                family.document =
                    ResponsibilityDocumentMapper::write(family.document, responsibility);
                Some(family)
            },
            |saved| {
                let saved = ResponsibilityDocumentMapper::list(saved);
                ResponsibilityEntries::find(saved, responsibility.responsibility_id).is_some()
            },
        )?;
        Ok(())
    }

    /// Saves what `change` makes of a responsibility, also of one in the
    /// trash. With `None` it is out of date and stays as it is. `change` gets
    /// the owners as they are stored, also those who are no members any more.
    pub fn change(
        &self,
        responsibility_id: ResponsibilityId,
        change: impl FnOnce(Responsibility) -> Option<Responsibility>,
    ) -> Result<ChangeResponsibilityOutcome, SaveError> {
        let mut refused = ChangeResponsibilityOutcome::Missing;
        let is_saved = self.area_changes.save_and_commit(|open| {
            let mut family = open.into_family_area();
            let stored = ResponsibilityDocumentMapper::list(&family.document);
            let stored = ResponsibilityEntries::find(stored, responsibility_id)?;
            refused = ChangeResponsibilityOutcome::Outdated;
            let changed = change(stored)?;
            family.document = ResponsibilityDocumentMapper::write(family.document, &changed);
            Some(family)
        })?;
        Ok(if is_saved {
            ChangeResponsibilityOutcome::Saved
        } else {
            refused
        })
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        local_time::LocalTime, membership::Membership, responsibility::PartOwner,
        responsibility_draft::ResponsibilityDraft, responsibility_factory::ResponsibilityFactory,
        responsibility_update::ResponsibilityUpdate,
    };
    use mentalibra_store::{
        area_store::AreaStore, household_file_provider::HouseholdFileProvider,
        secret_provider::SecretProvider,
    };

    use super::*;
    use crate::{
        area_selection::AreaSelection, clock_provider::ClockProvider,
        setup_interactors::test_data::*, sync_notices::SyncNotices,
    };

    const ME: MemberId = MemberId::from_bytes([1; 16]);

    fn founded() -> (TestDevice, Session, HouseholdResponsibilities) {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        let areas = AreaStore::new(HouseholdFileProvider::new(device.folder.path()));
        let (queue, notices) = (unheard_queue(), SyncNotices::default());
        let changes = AreaChanges::new(session.clone(), areas, queue, notices);
        let responsibilities = HouseholdResponsibilities::new(session.clone(), changes);
        (device, session, responsibilities)
    }

    fn shoes(local_time: &LocalTime) -> Responsibility {
        let draft = ResponsibilityDraft {
            title: "Shoes".into(),
            person_ids: BTreeSet::new(),
            remembering: PartOwner::Mentalibra,
            doing: PartOwner::Member(ME),
            knowledge: "Size 31".into(),
            follow_up_days: 3,
        };
        let ids = SecretProvider::draw_responsibility_ids();
        let membership = Membership {
            me: ME,
            member_ids: [ME].into(),
            reachable_ids: [ME].into(),
        };
        ResponsibilityFactory::create(draft, &membership, ids, local_time).unwrap()
    }

    #[test]
    fn a_responsibility_is_saved_and_changed() {
        let (_device, session, responsibilities) = founded();
        let local_time = ClockProvider::read_local_time();
        let shoes = shoes(&local_time);
        let id = shoes.responsibility_id;
        let members = BTreeSet::from([ME]);
        let trash = |one| Some(ResponsibilityUpdate::trash(one, &local_time));
        let missing = ChangeResponsibilityOutcome::Missing;
        assert_eq!(responsibilities.change(id, trash).unwrap(), missing);
        responsibilities.save(&shoes).unwrap();
        assert_eq!(
            responsibilities.list(&members),
            std::slice::from_ref(&shoes)
        );
        let outdated = ChangeResponsibilityOutcome::Outdated;
        assert_eq!(responsibilities.change(id, |_| None).unwrap(), outdated);
        assert_eq!(
            responsibilities.list(&members),
            std::slice::from_ref(&shoes)
        );
        let saved = ChangeResponsibilityOutcome::Saved;
        assert_eq!(responsibilities.change(id, trash).unwrap(), saved);
        let trashed = ResponsibilityUpdate::trash(shoes, &local_time);
        let areas = AreaSelection::list(session.read_open_household());
        let listed = HouseholdResponsibilities::list_from(&areas, &members);
        assert_eq!(listed, [trashed]);
    }

    #[test]
    fn a_part_of_somebody_who_left_is_shown_as_open_and_stays_stored() {
        let (_device, session, responsibilities) = founded();
        let shoes = shoes(&ClockProvider::read_local_time());
        responsibilities.save(&shoes).unwrap();
        let mut open = shoes.clone();
        open.owners.doing = PartOwner::Nobody;
        assert_eq!(responsibilities.list(&BTreeSet::new()), [open.clone()]);
        let areas = AreaSelection::list(session.read_open_household());
        let listed = HouseholdResponsibilities::list_from(&areas, &BTreeSet::new());
        assert_eq!(listed, [open]);
        let check = |stored| {
            assert_eq!(stored, shoes);
            None
        };
        responsibilities
            .change(shoes.responsibility_id, check)
            .unwrap();
    }
}
