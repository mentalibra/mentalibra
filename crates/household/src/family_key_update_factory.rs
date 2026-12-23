//! Creates the message that hands a new family key to the household.

use mentalibra_core::household::{DeviceId, FamilyKeyUpdate, Household};
use mentalibra_store::{key_wrapper::KeyWrapper, keys::AreaKey};

#[derive(Debug)]
pub struct FamilyKeyUpdateFactory;

impl FamilyKeyUpdateFactory {
    /// Wraps the key for every device that was not removed and for the
    /// recovery sheet. `None` if one of them has no usable public key.
    pub fn create(
        author: DeviceId,
        key: &AreaKey,
        household: &Household,
    ) -> Option<FamilyKeyUpdate> {
        let devices = household
            .devices
            .iter()
            .filter(|device| device.removal.is_none())
            .map(|device| {
                let wrapped = KeyWrapper::wrap_rotated_key(key, &device.public_keys.sealing)?;
                Some((device.device_id, wrapped))
            })
            .collect::<Option<_>>()?;
        let recovery = match &household.recovery {
            Some(sheet) => Some((
                sheet.sheet_id,
                KeyWrapper::wrap_for_recovery_sheet(key, sheet)?,
            )),
            None => None,
        };
        Some(FamilyKeyUpdate {
            author,
            version: key.version,
            devices,
            recovery,
        })
    }
}
