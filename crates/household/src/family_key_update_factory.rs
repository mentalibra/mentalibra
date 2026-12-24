//! Creates the message that hands a new family key to the household.

use mentalibra_core::household::{DeviceId, FamilyKeyUpdate};
use mentalibra_store::{key_wrapper::KeyWrapper, keys::AreaKey};

use crate::key_rotation_rules::KeyRecipients;

#[derive(Debug)]
pub struct FamilyKeyUpdateFactory;

impl FamilyKeyUpdateFactory {
    /// Wraps the key for exactly these recipients.
    pub fn create(author: DeviceId, key: &AreaKey, recipients: &KeyRecipients) -> FamilyKeyUpdate {
        let devices = recipients.devices.iter().filter_map(|device| {
            let wrapped = KeyWrapper::wrap_rotated_key(key, &device.public_keys.sealing)?;
            Some((device.device_id, wrapped))
        });
        let recovery = recipients.sheet.as_ref().and_then(|sheet| {
            let wrapped = KeyWrapper::wrap_for_recovery_sheet(key, sheet)?;
            Some((sheet.sheet_id, wrapped))
        });
        FamilyKeyUpdate {
            author,
            version: key.version,
            devices: devices.collect(),
            recovery,
        }
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::device_log::EntryId;
    use mentalibra_core::{
        household::{DeviceRemoval, Household, HouseholdDraft, Timestamp},
        household_factory::HouseholdFactory,
    };
    use mentalibra_store::secret_provider::SecretProvider;

    use super::*;
    use crate::{key_rotation_rules::KeyRotationRules, recovery_code_factory::RecoveryCodeFactory};

    #[test]
    fn a_sheet_gets_the_key_only_while_it_counts() {
        let keys = SecretProvider::draw_new_household_keys();
        let now = Timestamp { unix_millis: 0 };
        let draft = HouseholdDraft {
            household_name: "Test".into(),
            member_name: "Owner".into(),
            device_name: "Phone".into(),
        };
        let mut household = HouseholdFactory::create(&draft, &keys.ids, EntryId([1; 32]), now);
        let code = RecoveryCodeFactory::create(&SecretProvider::draw_recovery_digits());
        let mut sheet = KeyWrapper::wrap_with_recovery_code(&code, &keys.family_key, now);
        sheet.created_by = Some(keys.ids.device_id);
        household.recovery = Some(sheet.clone());
        let author = keys.ids.device_id;
        let create = |household: &Household| {
            let usable = KeyWrapper::check_public_keys(household);
            let recipients = KeyRotationRules::choose_recipients(household, &usable);
            FamilyKeyUpdateFactory::create(author, &keys.family_key, &recipients)
        };

        let update = create(&household);
        assert_eq!(update.recovery.map(|(id, _)| id), Some(sheet.sheet_id));

        household.devices[0].removal = Some(DeviceRemoval {
            removed_at: now,
            removed_by: keys.ids.member_id,
        });
        let update = create(&household);
        assert_eq!(update.recovery, None);
        assert!(update.devices.is_empty());
    }
}
