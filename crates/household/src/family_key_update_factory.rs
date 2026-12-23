//! Creates the message that hands a new family key to the household.

use mentalibra_core::household::{DeviceId, FamilyKeyUpdate, Household};
use mentalibra_store::{key_wrapper::KeyWrapper, keys::AreaKey};

use crate::recovery_sheet_rules::RecoverySheetRules;

#[derive(Debug)]
pub struct FamilyKeyUpdateFactory;

impl FamilyKeyUpdateFactory {
    /// Wraps the key for every device that was not removed and for the
    /// recovery sheet, if it still counts. `None` if one of them has no
    /// usable public key.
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
        let sheet =
            RecoverySheetRules::find_valid_sheet(household.recovery.as_ref(), &household.devices);
        let recovery = match sheet {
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

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        household::{DeviceRemoval, HouseholdDraft, Timestamp},
        household_factory::HouseholdFactory,
    };
    use mentalibra_store::secret_provider::SecretProvider;

    use super::*;
    use crate::recovery_code_factory::RecoveryCodeFactory;

    #[test]
    fn a_sheet_gets_the_key_only_while_it_counts() {
        let keys = SecretProvider::draw_new_household_keys();
        let now = Timestamp { unix_millis: 0 };
        let draft = HouseholdDraft {
            household_name: "Test".into(),
            member_name: "Owner".into(),
            device_name: "Phone".into(),
        };
        let mut household = HouseholdFactory::create(&draft, &keys.ids, now);
        let code = RecoveryCodeFactory::create(&SecretProvider::draw_recovery_digits());
        let mut sheet = KeyWrapper::wrap_with_recovery_code(&code, &keys.family_key, now);
        sheet.created_by = Some(keys.ids.device_id);
        household.recovery = Some(sheet.clone());
        let author = keys.ids.device_id;

        let update = FamilyKeyUpdateFactory::create(author, &keys.family_key, &household).unwrap();
        assert_eq!(update.recovery.map(|(id, _)| id), Some(sheet.sheet_id));

        household.devices[0].removal = Some(DeviceRemoval {
            removed_at: now,
            removed_by: keys.ids.member_id,
        });
        let update = FamilyKeyUpdateFactory::create(author, &keys.family_key, &household).unwrap();
        assert_eq!(update.recovery, None);
        assert!(update.devices.is_empty());
    }
}
