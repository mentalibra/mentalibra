//! The actions available on the vault page.

use std::path::Path;

use mentalibra_core::{
    household::StoreProblem, household_document_mapper::HouseholdDocumentMapper,
};
use mentalibra_store::{
    area_store::AreaStore,
    household_file_provider::HouseholdFileProvider,
    key_wrapper::KeyWrapper,
    keyring_protector::KeyringProtector,
    keyring_store::KeyringStore,
    keys::{KeyedArea, PinKey, PinParameters},
    keystore_provider::KeystoreProvider,
    pin_key_deriver::PinKeyDeriver,
    secret_provider::SecretProvider,
};
use serde::Serialize;

use crate::{
    dialog::InputProblem,
    session::Session,
    vault_entry::VaultEntry,
    vault_key::{VaultCheck, VaultKey},
    vault_rules::VaultRules,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum VaultStatus {
    PrivateLocked,
    NotSetUp,
    Locked,
    Open,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum SetUpVaultOutcome {
    Created,
    Invalid(Vec<InputProblem>),
    SaveFailed,
    Locked,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum OpenVaultOutcome {
    Opened,
    WrongPassword,
    Wait(u32),
    Locked,
    Problem(StoreProblem),
}

#[derive(Debug)]
pub struct VaultInteractors {
    entry: VaultEntry,
    key: VaultKey,
    areas: AreaStore,
    session: Session,
}

impl VaultInteractors {
    pub fn new(folder: &Path, keystore: KeystoreProvider, session: Session) -> Self {
        let files = HouseholdFileProvider::new(folder);
        let keyrings = KeyringStore::new(files.clone(), KeyringProtector::new(keystore));
        Self {
            entry: VaultEntry::new(keyrings.clone(), session.clone()),
            key: VaultKey::new(keyrings, session.clone()),
            areas: AreaStore::new(files),
            session,
        }
    }

    pub fn status(&self) -> VaultStatus {
        if !self.session.is_private_area_open() {
            VaultStatus::PrivateLocked
        } else if self.session.is_vault_open() {
            VaultStatus::Open
        } else if self.session.has_vault() {
            VaultStatus::Locked
        } else {
            VaultStatus::NotSetUp
        }
    }

    /// The generation is captured before waiting for other app interactions.
    pub fn set_up_vault(
        &self,
        password: &str,
        loss_confirmed: bool,
        generation: u64,
    ) -> SetUpVaultOutcome {
        self.set_up_with(password, loss_confirmed, generation, PinKeyDeriver::derive)
    }

    pub(crate) fn set_up_with(
        &self,
        password: &str,
        loss_confirmed: bool,
        generation: u64,
        derive: impl FnOnce(&str, &PinParameters) -> PinKey,
    ) -> SetUpVaultOutcome {
        let _saving = self.session.wait_for_saving();
        if self.session.vault_access_blocked() {
            return SetUpVaultOutcome::SaveFailed;
        }
        if generation != self.session.lock_generation() {
            return SetUpVaultOutcome::Locked;
        }
        let password = match VaultRules::check_set_up(
            password,
            loss_confirmed,
            self.session.is_private_area_open(),
            self.session.has_vault(),
        ) {
            Ok(password) => password,
            Err(problems) => return SetUpVaultOutcome::Invalid(problems),
        };
        let secrets = SecretProvider::draw_vault_secrets();
        let pin_key = derive(password, &secrets.pin_parameters);
        let mut area = KeyedArea {
            document: HouseholdDocumentMapper::write_vault_document(secrets.area_key.area_id),
            key: secrets.area_key.clone(),
        };
        if self.areas.save_area(&mut area).is_err() {
            return SetUpVaultOutcome::SaveFailed;
        }
        let wrap = KeyWrapper::wrap_vault_key(&pin_key, &secrets);
        if self.entry.record(wrap).is_err() {
            return SetUpVaultOutcome::SaveFailed;
        }
        if self.session.open_vault(area, generation) {
            SetUpVaultOutcome::Created
        } else {
            SetUpVaultOutcome::Locked
        }
    }

    /// The generation is captured before waiting for other app interactions.
    pub fn open_vault(&self, password: &str, generation: u64) -> OpenVaultOutcome {
        self.open_with(password, generation, PinKeyDeriver::derive)
    }

    pub(crate) fn open_with(
        &self,
        password: &str,
        generation: u64,
        derive: impl FnOnce(&str, &PinParameters) -> PinKey,
    ) -> OpenVaultOutcome {
        let _saving = self.session.wait_for_saving();
        if self.session.vault_access_blocked() {
            return OpenVaultOutcome::Problem(StoreProblem::KeyringDamaged);
        }
        if generation != self.session.lock_generation() || !self.session.is_private_area_open() {
            return OpenVaultOutcome::Locked;
        }
        let key = match self.key.unlock(password, derive) {
            Ok(VaultCheck::Unlocked(key)) => key,
            Ok(VaultCheck::WrongPassword) => return OpenVaultOutcome::WrongPassword,
            Ok(VaultCheck::Wait(seconds)) => return OpenVaultOutcome::Wait(seconds),
            Ok(VaultCheck::Locked) => return OpenVaultOutcome::Locked,
            Err(problem) => return OpenVaultOutcome::Problem(problem),
        };
        let document = match self.areas.load_area(&key) {
            Ok(document) => document,
            Err(problem) => return OpenVaultOutcome::Problem(problem),
        };
        if self
            .session
            .open_vault(KeyedArea { document, key }, generation)
        {
            OpenVaultOutcome::Opened
        } else {
            OpenVaultOutcome::Locked
        }
    }

    pub fn lock_vault(&self) {
        self.session.forget_vault();
    }
}
