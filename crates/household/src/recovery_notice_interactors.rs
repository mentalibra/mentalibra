//! What "Today" can do with the notices about the recovery sheet and lost
//! devices.

use std::path::Path;

use mentalibra_core::{
    household::{DeviceId, SheetId},
    household_document_mapper::HouseholdDocumentMapper,
};
use mentalibra_store::{
    household_file_provider::HouseholdFileProvider,
    keystore_provider::KeystoreProvider,
    save_error::SaveError,
    shown_notice_store::{ShownNoticeStore, ShownNotices},
};

use crate::{
    dialog::RecoveryNotices, recovery_notice_rules::RecoveryNoticeRules, session::Session,
};

/// Shows each join with the sheet, each lost device and each new sheet once
/// per device.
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
        let known = self.session.read_known_devices();
        let Some(shown) = self.store.load_shown() else {
            self.store
                .save_shown(&RecoveryNoticeRules::all_shown(&known))?;
            return Ok(RecoveryNotices::default());
        };
        Ok(RecoveryNoticeRules::new_notices(
            &known,
            &household,
            open.keyring.device_id,
            &shown,
        ))
    }

    /// The person read the notices the page showed: the joins and the lost
    /// devices, and the sheet that was valid then. Whatever arrived since
    /// stays new. Unknown identifiers are skipped.
    pub fn dismiss_recovery_notices(
        &self,
        sheet_joins: &[String],
        dropped_devices: &[String],
        sheet_id: Option<&str>,
    ) -> Result<(), SaveError> {
        let parse = |ids: &[String]| ids.iter().filter_map(|id| DeviceId::parse(id)).collect();
        let read = ShownNotices {
            sheet_joins: parse(sheet_joins),
            dropped_devices: parse(dropped_devices),
            sheet_id: sheet_id.and_then(SheetId::parse),
        };
        let shown = self.store.load_shown().unwrap_or_default();
        self.store
            .save_shown(&RecoveryNoticeRules::mark_shown(shown, read))
    }
}
