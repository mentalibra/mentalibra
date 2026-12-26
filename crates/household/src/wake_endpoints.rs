//! Where the phones of the household can be woken.

use std::sync::{Arc, Mutex, PoisonError};

use mentalibra_core::{
    household::DeviceId,
    wake_endpoint::CurrentWakeEndpoint,
    wake_endpoint_document_mapper::WakeEndpointDocumentMapper,
    wake_endpoint_factory::WakeEndpointFactory,
    wake_endpoint_rules::{WakeEndpointRules, WakeNumbers},
};
use mentalibra_store::{
    message_signer::MessageSigner, save_error::SaveError, wake_number_store::WakeNumberStore,
};
use tracing::warn;

use crate::{area_changes::AreaChanges, clock_provider::ClockProvider, session::Session};

/// Reads and writes the endpoints in the family area. Anybody in the household
/// could write there, so only what a phone has signed itself counts.
#[derive(Debug, Clone)]
pub struct WakeEndpoints {
    session: Session,
    changes: AreaChanges,
    numbers: WakeNumberStore,
    /// Only one at a time changes the numbers.
    noting: Arc<Mutex<()>>,
}

impl WakeEndpoints {
    pub fn new(session: Session, changes: AreaChanges, numbers: WakeNumberStore) -> Self {
        Self {
            session,
            changes,
            numbers,
            noting: Arc::default(),
        }
    }

    /// The endpoint that counts of every active device, this one included.
    /// Empty without a household.
    pub fn list(&self) -> Vec<CurrentWakeEndpoint> {
        let _noting = self.noting.lock().unwrap_or_else(PoisonError::into_inner);
        self.list_and_note().0
    }

    pub fn find(&self, device_id: DeviceId) -> Option<CurrentWakeEndpoint> {
        let mut endpoints = self.list().into_iter();
        endpoints.find(|endpoint| endpoint.device_id == device_id)
    }

    /// Tells the others a new address of this phone, or with `None` that
    /// there is none any more. Does nothing if they know it already.
    pub fn save(&self, url: Option<String>) -> Result<(), SaveError> {
        let _noting = self.noting.lock().unwrap_or_else(PoisonError::into_inner);
        if self.session.read_syncable_household().is_none() {
            return Ok(());
        }
        let keyring = self.session.read_locked_keyring();
        let device_id = keyring.device_id;
        let (current, mut numbers) = self.list_and_note();
        let mut endpoints = current.into_iter();
        let own = endpoints.find(|endpoint| endpoint.device_id == device_id);
        if own.and_then(|endpoint| endpoint.url) == url {
            return Ok(());
        }
        let endpoint = WakeEndpointFactory::create(
            self.session.read_known_devices().log.household_anchor,
            keyring.device_secrets.public_keys().endpoint,
            url,
            numbers.get(&device_id).copied().unwrap_or(0),
            ClockProvider::read_clock(),
        );
        // Before it is signed: this number must never be given twice.
        numbers.insert(device_id, endpoint.number);
        self.numbers.save(&numbers)?;
        let secret = &keyring.device_secrets.endpoint;
        let signed = MessageSigner::sign_wake_endpoint(&endpoint, secret);
        self.changes.save_and_commit(|open| {
            let mut area = open.into_family_area();
            area.document = WakeEndpointDocumentMapper::write(area.document, device_id, &signed);
            Some(area)
        })?;
        Ok(())
    }

    fn list_and_note(&self) -> (Vec<CurrentWakeEndpoint>, WakeNumbers) {
        let seen = self.numbers.load();
        let Some(open) = self.session.read_syncable_household() else {
            return (Vec::new(), seen);
        };
        let known = self.session.read_known_devices();
        let signed = WakeEndpointDocumentMapper::list(&open.into_family_area().document);
        let verified = signed
            .iter()
            .filter_map(|signed| MessageSigner::verify_wake_endpoint(signed).ok());
        let current = WakeEndpointRules::select_current(
            verified.collect(),
            known.log.household_anchor,
            &known.access,
            &seen,
        );
        let numbers = WakeEndpointRules::note_numbers(seen.clone(), &current);
        if numbers != seen
            && let Err(error) = self.numbers.save(&numbers)
        {
            warn!("the numbers of the wake endpoints were not saved: {error}");
        }
        (current, numbers)
    }
}
