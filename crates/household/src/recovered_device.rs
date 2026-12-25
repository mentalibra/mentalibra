//! Lets in a device that holds the recovery sheet.

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use mentalibra_core::{
    device_log::{DeviceAccess, Ownership},
    household::RecoveryRequest,
    household_document_mapper::HouseholdDocumentMapper,
    log_identifiers::LogIdentifiers,
};
use mentalibra_store::{
    area_store::AreaStore, device_log_store::DeviceLogStore,
    household_file_provider::HouseholdFileProvider, keyring_protector::KeyringProtector,
    keys::KeyedArea, keystore_provider::KeystoreProvider,
};

use crate::{
    area_changes::AreaChanges,
    device_log_changes::DeviceLogChanges,
    household_devices::HouseholdDevices,
    join_rules::{HouseholdFit, JoinRules},
    log_entry_factory::LogEntryFactory,
    member_factory::MemberFactory,
    session::Session,
    sync_notices::SyncNotices,
    sync_queue::SyncQueue,
};

/// What became of a recovery request.
#[derive(Debug)]
pub enum Admission {
    /// The family area as saved with the device, to be sealed for it.
    Admitted(Box<KeyedArea>, Box<DeviceAccess>),
    /// The device hears a rejection.
    Refused,
}

/// Admits recovered devices into the family area, also while the app is
/// locked. Clones share whether the last save left the disk unclear.
#[derive(Debug, Clone)]
pub struct RecoveredDevice {
    session: Session,
    area_changes: Arc<AreaChanges>,
    device_log_changes: DeviceLogChanges,
    unclear: Arc<AtomicBool>,
}

impl RecoveredDevice {
    pub fn new(
        folder: &Path,
        keystore: KeystoreProvider,
        session: Session,
        sync_queue: SyncQueue,
        notices: SyncNotices,
    ) -> Self {
        let files = HouseholdFileProvider::new(folder);
        let device_log = DeviceLogStore::new(files.clone(), KeyringProtector::new(keystore));
        let areas = AreaStore::new(files);
        Self {
            area_changes: Arc::new(AreaChanges::new(
                session.clone(),
                areas,
                sync_queue,
                notices,
            )),
            device_log_changes: DeviceLogChanges::new(session.clone(), device_log),
            session,
            unclear: Arc::default(),
        }
    }

    /// Checks the request against the household as it is under the lock for
    /// saving and saves the new device before anybody hears of it. A device
    /// that is there already gets the current state again.
    ///
    /// A failed write may still have replaced the file. Until the family
    /// area was read again from disk, nobody is let in.
    pub fn admit(&self, request: &RecoveryRequest, proof_public_key: &[u8; 32]) -> Admission {
        if self.unclear.load(Ordering::SeqCst) && !self.reload_family_area() {
            return Admission::Refused;
        }
        let Some(device) = self.add_to_device_log(request, proof_public_key) else {
            return Admission::Refused;
        };
        let mut admission = Admission::Refused;
        let saved = self.area_changes.save_and_commit(|open| {
            let household = HouseholdDocumentMapper::read_household(&open.documents);
            let mut members = household.members.iter();
            let is_member_known = members.any(|member| member.member_id == device.member_id);
            let mut area = open.into_family_area();
            if !is_member_known {
                let member = MemberFactory::create_recovered(request);
                area.document = HouseholdDocumentMapper::write_member(area.document, &member);
            }
            admission = Admission::Admitted(Box::new(area.clone()), Box::new(device));
            (!is_member_known).then_some(area)
        });
        if let Err(error) = saved {
            tracing::warn!("could not save a recovered device: {error}");
            self.unclear.store(true, Ordering::SeqCst);
            self.reload_family_area();
            return Admission::Refused;
        }
        admission
    }

    /// Writes the device into the device log, unless it is there already. The
    /// device, if it belongs to the household now.
    fn add_to_device_log(
        &self,
        request: &RecoveryRequest,
        proof_public_key: &[u8; 32],
    ) -> Option<DeviceAccess> {
        let access = self.session.read_known_devices().access;
        let device_id =
            match JoinRules::check_against_device_log(request, proof_public_key, &access) {
                HouseholdFit::Conflict => return None,
                HouseholdFit::Known(device_id) => device_id,
                HouseholdFit::New(sheet_id) => {
                    let addition = LogEntryFactory::create_addition(
                        &request.device_name,
                        request.public_keys,
                        Ownership::WithSheet(sheet_id),
                        request.consent,
                    );
                    if let Err(problem) = self.device_log_changes.write(vec![addition]) {
                        tracing::warn!("could not log a recovered device: {problem:?}");
                        return None;
                    }
                    LogIdentifiers::device_id(&request.public_keys.endpoint)
                }
            };
        let access = self.session.read_known_devices().access;
        HouseholdDevices::find_active(&access, device_id).cloned()
    }

    fn reload_family_area(&self) -> bool {
        let key = self.session.read_locked_keyring().family_key;
        let reloaded = self.area_changes.reload_area(&key).is_ok();
        if reloaded {
            self.unclear.store(false, Ordering::SeqCst);
        }
        reloaded
    }
}

/// A household for tests of recovering devices.
#[cfg(test)]
pub(crate) mod test_data {
    use mentalibra_core::{
        device_log::LogSheet,
        household::{RecoveryCode, TestLine},
    };

    use super::*;
    use crate::{
        recovery_interactors::RecoveryInteractors,
        setup_interactors::{StartOutcome, test_data::*},
    };

    /// A household with a confirmed sheet and its code, locked after a
    /// restart.
    pub fn locked_household_with_code() -> (TestDevice, Session, LogSheet, RecoveryCode) {
        let device = TestDevice::new();
        let session = Session::default();
        device
            .launch_app(&session)
            .create_household(&draft(), PIN)
            .unwrap();
        let mut sheets = RecoveryInteractors::new(
            device.folder.path(),
            device.keystore.clone(),
            session,
            unheard_queue(),
            SyncNotices::default(),
            mentalibra_sync::rendezvous_provider::RendezvousProvider::new(),
            crate::pending_join_approval::PendingJoinApproval::default(),
            std::sync::Arc::new(|_| {}),
        );
        let printed = sheets.create_recovery_sheet();
        let line = printed.lines[0].clone();
        sheets
            .verify_test_line(&TestLine {
                line_number: line.line_number,
                digits: line.digits,
            })
            .unwrap();
        let session = Session::default();
        assert_eq!(device.launch_app(&session).start(), StartOutcome::Locked);
        let valid = session.read_known_devices().access.valid_sheet;
        let sheet = valid.unwrap().sheet;
        let code = RecoveryCode {
            lines: printed.lines,
        };
        (device, session, sheet, code)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use mentalibra_core::{device_log::LogSheet, household::Timestamp};
    use mentalibra_store::{
        keys::DeviceSecrets, message_signer::MessageSigner, secret_provider::SecretProvider,
    };

    use super::{test_data::*, *};
    use crate::setup_interactors::test_data::*;

    fn locked_household() -> (TestDevice, Session, LogSheet) {
        let (device, session, sheet, _) = locked_household_with_code();
        (device, session, sheet)
    }

    fn read(session: &Session) -> mentalibra_core::household::Household {
        let household = session.read_syncable_household().unwrap();
        HouseholdDocumentMapper::read_household(&household.documents)
    }

    fn is_active(session: &Session, device: &DeviceAccess) -> bool {
        let access = session.read_known_devices().access;
        HouseholdDevices::find_active(&access, device.device_id) == Some(device)
    }

    fn request(session: &Session) -> RecoveryRequest {
        request_of(session, &SecretProvider::draw_device_secrets())
    }

    fn request_of(session: &Session, secrets: &DeviceSecrets) -> RecoveryRequest {
        RecoveryRequest {
            person_name: "Alex".into(),
            device_name: "Old phone".into(),
            public_keys: secrets.public_keys(),
            requested_at: Timestamp { unix_millis: 7 },
            consent: MessageSigner::sign_consent(&sheet_offer(session), secrets),
            signature: [0; 64],
        }
    }

    fn admitter(device: &TestDevice, session: &Session) -> RecoveredDevice {
        RecoveredDevice::new(
            device.folder.path(),
            device.keystore.clone(),
            session.clone(),
            unheard_queue(),
            SyncNotices::default(),
        )
    }

    #[test]
    fn a_locked_household_saves_the_new_person_before_answering() {
        let (device, session, sheet) = locked_household();
        let request = request(&session);
        let Admission::Admitted(area, admitted) =
            admitter(&device, &session).admit(&request, &sheet.proof_public_key)
        else {
            panic!("refused");
        };
        assert_eq!(admitted.public_keys, request.public_keys);
        assert_eq!(admitted.joined_with_sheet.unwrap().sheet_id, sheet.sheet_id);
        let household = read(&session);
        assert!(is_active(&session, &admitted));
        let member = household
            .members
            .iter()
            .find(|member| member.member_id == admitted.member_id)
            .unwrap();
        assert_eq!(member.name, "Alex");
        assert_eq!(household.members.len(), 2, "always a new person");
        let saved = HouseholdDocumentMapper::read_household(std::slice::from_ref(&area.document));
        assert_eq!(saved.members, household.members);
        let family_key = session.read_locked_keyring().family_key;
        assert_eq!(area.key.area_id, family_key.area_id);

        // Saved on disk, too: it is there after the next start.
        let again = Session::default();
        device.launch_app(&again).start();
        assert!(is_active(&again, &admitted));
        assert_eq!(read(&again), household);
    }

    #[test]
    fn the_same_device_again_gets_the_same_entry() {
        let (device, session, sheet) = locked_household();
        let request = request(&session);
        let admitter = admitter(&device, &session);
        let Admission::Admitted(_, first) = admitter.admit(&request, &sheet.proof_public_key)
        else {
            panic!("refused");
        };
        let Admission::Admitted(area, second) = admitter.admit(&request, &sheet.proof_public_key)
        else {
            panic!("refused");
        };
        assert_eq!(first, second);
        assert_eq!(read(&session).members.len(), 2);
        let current = HouseholdDocumentMapper::read_household(std::slice::from_ref(&area.document));
        assert_eq!(current, read(&session));
    }

    #[test]
    fn another_sheet_lets_nobody_in() {
        let (device, session, _) = locked_household();
        let admission = admitter(&device, &session).admit(&request(&session), &[9; 32]);
        assert!(matches!(admission, Admission::Refused));
        assert_eq!(read(&session).members.len(), 1);
    }

    #[test]
    fn nobody_is_let_in_until_the_disk_is_clear_again() {
        let (device, session, sheet) = locked_household();
        let admitter = admitter(&device, &session);
        let areas = device.folder.path().join("areas");
        let moved = device.folder.path().join("moved");
        fs::rename(&areas, &moved).unwrap();
        fs::write(&areas, b"in the way").unwrap();
        let admission = admitter.admit(&request(&session), &sheet.proof_public_key);
        assert!(matches!(admission, Admission::Refused));
        let admission = admitter.admit(&request(&session), &sheet.proof_public_key);
        assert!(matches!(admission, Admission::Refused), "still unclear");
        assert_eq!(read(&session).members.len(), 1);

        fs::remove_file(&areas).unwrap();
        fs::rename(&moved, &areas).unwrap();
        let admission = admitter.admit(&request(&session), &sheet.proof_public_key);
        assert!(matches!(admission, Admission::Admitted(..)));
    }

    fn family_area_file(device: &TestDevice, session: &Session) -> std::path::PathBuf {
        let area_id = session.read_locked_keyring().family_key.area_id;
        device
            .folder
            .path()
            .join("areas")
            .join(format!("{area_id}.area"))
    }

    #[test]
    fn a_damaged_file_does_not_matter_while_nothing_failed() {
        let (device, session, sheet) = locked_household();
        let admitter = admitter(&device, &session);
        fs::write(family_area_file(&device, &session), b"damaged").unwrap();
        let admission = admitter.admit(&request(&session), &sheet.proof_public_key);
        assert!(matches!(admission, Admission::Admitted(..)), "saved anew");
    }

    #[test]
    fn after_a_failed_save_a_damaged_file_keeps_everyone_out() {
        let (device, session, sheet) = locked_household();
        let admitter = admitter(&device, &session);
        let areas = device.folder.path().join("areas");
        let moved = device.folder.path().join("moved");
        fs::rename(&areas, &moved).unwrap();
        fs::write(&areas, b"in the way").unwrap();
        let admission = admitter.admit(&request(&session), &sheet.proof_public_key);
        assert!(matches!(admission, Admission::Refused));

        fs::remove_file(&areas).unwrap();
        fs::rename(&moved, &areas).unwrap();
        fs::write(family_area_file(&device, &session), b"damaged").unwrap();
        let admission = admitter.admit(&request(&session), &sheet.proof_public_key);
        assert!(
            matches!(admission, Admission::Refused),
            "the disk is not clear yet"
        );
    }

    #[test]
    fn the_sealed_approval_holds_only_the_saved_family_area() {
        use mentalibra_store::keys::JoinApproval;

        use crate::join_approval_envelope::JoinApprovalEnvelope;

        let (device, session, sheet) = locked_household();
        let secrets = SecretProvider::draw_device_secrets();
        let request = request_of(&session, &secrets);
        let Admission::Admitted(area, admitted) =
            admitter(&device, &session).admit(&request, &sheet.proof_public_key)
        else {
            panic!("refused");
        };
        let JoinApproval::Approved(sealed) =
            JoinApprovalEnvelope::seal_family(&area, &admitted, &session.read_known_devices())
        else {
            panic!("rejected");
        };
        let opened = JoinApprovalEnvelope::open(&sealed, secrets).unwrap();
        assert_eq!(opened.device_id, admitted.device_id);
        assert_eq!(opened.member_id, admitted.member_id);
        assert!(opened.personal_key.is_none());
        assert_eq!(opened.documents.len(), 1);
        assert_eq!(opened.family_key.secret.expose(), area.key.secret.expose());
        let household = HouseholdDocumentMapper::read_household(&opened.documents);
        let mut members = household.members.iter();
        assert!(members.any(|member| member.member_id == admitted.member_id));
    }
}
