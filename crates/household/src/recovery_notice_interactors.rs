//! What "Today" can do with the notices about the recovery sheet.

use std::path::Path;

use mentalibra_core::household_document_mapper::HouseholdDocumentMapper;
use mentalibra_store::{
    household_file_provider::HouseholdFileProvider, keystore_provider::KeystoreProvider,
    save_error::SaveError, shown_notice_store::ShownNoticeStore,
};

use crate::{
    dialog::RecoveryNotices, recovery_notice_rules::RecoveryNoticeRules, session::Session,
};

/// Shows each join with the sheet and each new sheet once per device.
#[derive(Debug)]
pub struct RecoveryNoticeInteractors {
    store: ShownNoticeStore,
    session: Session,
}

impl RecoveryNoticeInteractors {
    pub fn new(folder: &Path, keystore: KeystoreProvider, session: Session) -> Self {
        Self {
            store: ShownNoticeStore::new(HouseholdFileProvider::new(folder), keystore),
            session,
        }
    }

    /// What is new since the notices were last read. A device without a
    /// readable record, new or installed again, starts from what there is.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn show_recovery_notices(&self) -> Result<RecoveryNotices, SaveError> {
        let open = self.session.read_open_household();
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        let Some(shown) = self.store.load_shown() else {
            self.store
                .save_shown(&RecoveryNoticeRules::all_shown(&household))?;
            return Ok(RecoveryNotices::default());
        };
        Ok(RecoveryNoticeRules::new_notices(
            &household,
            open.keyring.device_id,
            &shown,
        ))
    }

    /// The person read the notices: they stay away until something new.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn dismiss_recovery_notices(&self) -> Result<(), SaveError> {
        let open = self.session.read_open_household();
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        self.store
            .save_shown(&RecoveryNoticeRules::all_shown(&household))
    }
}
