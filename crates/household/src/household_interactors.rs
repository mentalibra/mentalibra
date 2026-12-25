//! What the household page can do.

use mentalibra_core::household_document_mapper::HouseholdDocumentMapper;

use crate::{
    dialog::HouseholdMembersSummary, household_members::HouseholdMembers, session::Session,
};

/// Shows who belongs to the household.
#[derive(Debug)]
pub struct HouseholdInteractors {
    session: Session,
}

impl HouseholdInteractors {
    pub const fn new(session: Session) -> Self {
        Self { session }
    }

    /// # Panics
    /// If the household is locked.
    pub fn show_household(&self) -> HouseholdMembersSummary {
        let open = self.session.read_open_household();
        HouseholdMembers::summarize(
            &self.session.read_known_devices().access,
            &HouseholdDocumentMapper::read_household(&open.documents),
            open.keyring.device_id,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup_interactors::test_data::*;

    #[test]
    fn a_new_household_shows_its_founder() {
        let device = TestDevice::new();
        let session = Session::default();
        device
            .launch_app(&session)
            .create_household(&draft(), PIN)
            .unwrap();
        let shown = HouseholdInteractors::new(session).show_household();
        assert_eq!(shown.household_name, "Sample household");
        assert_eq!(shown.members.len(), 1);
        let founder = &shown.members[0];
        assert_eq!(founder.name, "Alex");
        assert!(founder.is_me);
        assert_eq!(founder.device_count, 1);
    }
}
