//! Everybody the household is about: its members and whoever they care for.

use std::collections::BTreeSet;

use mentalibra_core::{
    household::MemberId, household_document_mapper::HouseholdDocumentMapper,
    person::CaredForPerson, person_document_mapper::PersonDocumentMapper,
};
use mentalibra_store::save_error::SaveError;

use crate::{
    area_changes::AreaChanges, dialog::PersonName, household_members::HouseholdMembers,
    session::Session,
};

/// Keeps the cared-for persons in the family area, where every member sees
/// them, and names everybody.
#[derive(Debug, Clone)]
pub struct HouseholdPersons {
    session: Session,
    area_changes: AreaChanges,
}

impl HouseholdPersons {
    pub const fn new(session: Session, area_changes: AreaChanges) -> Self {
        Self {
            session,
            area_changes,
        }
    }

    /// Saves a new or changed person. If that fails, nothing changed.
    pub fn save(&self, person: &CaredForPerson) -> Result<(), SaveError> {
        self.area_changes.save_and_commit(|open| {
            let mut family = open.into_family_area();
            family.document = PersonDocumentMapper::write(family.document, person);
            Some(family)
        })?;
        Ok(())
    }

    /// # Panics
    /// If the household is locked.
    pub fn find(&self, person_id: MemberId) -> Option<CaredForPerson> {
        let family = self.session.read_open_household().into_family_area();
        PersonDocumentMapper::find(&family.document, person_id)
    }

    /// Whoever uses this device.
    ///
    /// # Panics
    /// If the household does not know this device. It cannot be open then.
    pub fn find_own(&self) -> MemberId {
        let device_id = self.session.read_locked_keyring().device_id;
        HouseholdMembers::find_own(&self.session.read_known_devices().access, device_id)
            .expect("an open household knows this device")
    }

    /// Everybody a task can be for, in the order the pages show them.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn list_names(&self) -> Vec<PersonName> {
        let family = self.session.read_open_household().into_family_area();
        HouseholdMembers::list(
            &self.session.read_known_devices().access,
            &HouseholdDocumentMapper::read_household(std::slice::from_ref(&family.document)),
            &PersonDocumentMapper::list_cared_for_persons(&family.document),
            self.session.read_locked_keyring().device_id,
        )
    }

    /// The members except whoever uses this device, by their devices: nobody
    /// can change those in the family area.
    ///
    /// # Panics
    /// If the household does not know this device. It cannot be open then.
    pub fn list_other_members(&self) -> BTreeSet<MemberId> {
        let me = self.find_own();
        let devices = self.session.read_known_devices().access.devices.into_iter();
        let members = devices.map(|device| device.member_id);
        members.filter(|&member_id| member_id != me).collect()
    }
}
