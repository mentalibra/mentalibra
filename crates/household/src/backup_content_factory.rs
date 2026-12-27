//! Puts together what goes into a backup.

use mentalibra_core::{
    area_codec::AreaCodec,
    device_log::{DeviceAccess, LogSheet},
    device_log_codec::DeviceLogCodec,
    household::Timestamp,
};
use mentalibra_store::{
    backup::{BackupContent, FamilyBackup},
    secret_provider::SecretProvider,
};

use crate::session::{KnownDevices, OpenHousehold};

/// Creates the content of a backup.
#[derive(Debug)]
pub struct BackupContentFactory;

impl BackupContentFactory {
    /// The family area and the device log from the same moment. `sheet` comes
    /// with its seal.
    ///
    /// # Panics
    /// If the family area is not open.
    pub fn create(
        household: OpenHousehold,
        known: &KnownDevices,
        own_device: &DeviceAccess,
        (sheet, household_seal): (LogSheet, [u8; 32]),
        now: Timestamp,
    ) -> BackupContent {
        let device_secrets = household.keyring.device_secrets.clone();
        let mut family = household.into_family_area().document;
        BackupContent {
            sheet,
            family: FamilyBackup {
                backup_id: SecretProvider::draw_backup_id(),
                saved_at: now,
                device_id: own_device.device_id,
                member_id: own_device.member_id,
                area_id: family.area_id,
                content: AreaCodec::encode_area(&mut family),
                device_log: DeviceLogCodec::encode_log(&known.log),
                decisions: DeviceLogCodec::encode_decisions(&known.decisions),
                household_seal,
            },
            device_secrets,
        }
    }
}
