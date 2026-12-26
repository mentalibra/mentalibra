//! Keeps area documents encrypted on this device.

use mentalibra_core::{
    area_codec::AreaCodec,
    household::{AreaDocument, AreaId, StoreProblem},
};
use zeroize::Zeroizing;

use crate::{
    encryptor::Encryptor,
    household_file_provider::HouseholdFileProvider,
    keys::{AreaKey, KeyedArea},
    save_error::SaveError,
};

/// Saves and loads area documents.
#[derive(Debug, Clone)]
pub struct AreaStore {
    files: HouseholdFileProvider,
}

impl AreaStore {
    pub const fn new(files: HouseholdFileProvider) -> Self {
        Self { files }
    }

    /// Saves every area.
    pub fn save_areas(&self, areas: &mut [KeyedArea]) -> Result<(), SaveError> {
        areas.iter_mut().try_for_each(|area| self.save_area(area))
    }

    /// Encrypts the area and replaces its file.
    pub fn save_area(&self, area: &mut KeyedArea) -> Result<(), SaveError> {
        let bytes = Zeroizing::new(AreaCodec::encode_area(&mut area.document));
        let encrypted = Encryptor::encrypt_area(&area.key, &bytes);
        self.files.write_area_file(&encrypted)?;
        Ok(())
    }

    /// Loads the area of every key, or reports the first problem.
    pub fn load_areas(&self, keys: &[AreaKey]) -> Result<Vec<AreaDocument>, StoreProblem> {
        keys.iter().map(|key| self.load_area(key)).collect()
    }

    /// Keeps the damaged file of an area under another name.
    pub fn set_aside(&self, area_id: AreaId) -> Result<(), SaveError> {
        self.files.set_area_file_aside(area_id)?;
        Ok(())
    }

    /// Loads the area the key belongs to.
    pub fn load_area(&self, key: &AreaKey) -> Result<AreaDocument, StoreProblem> {
        let encrypted = self.files.read_area_file(key.area_id)?;
        let bytes = Encryptor::decrypt_area(key, &encrypted)?;
        AreaCodec::decode_area(&bytes)
    }
}
