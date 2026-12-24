//! Who gets which area.

use mentalibra_core::household::{AreaId, Device, DeviceId, Household};
use mentalibra_store::{key_matcher::KeyMatcher, keys::KeyedArea};

use crate::{household_devices::HouseholdDevices, session::OpenHousehold};

/// Another device of the household.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncPartner {
    pub device_id: DeviceId,
    pub endpoint_key: [u8; 32],
    /// The private areas of the member who uses it.
    pub private_area_ids: Vec<AreaId>,
}

/// Decides who this device syncs with, and what. Both sides apply the rules
/// on their own.
#[derive(Debug)]
pub struct SyncRules;

impl SyncRules {
    /// Every device of the household except this one.
    pub fn select_sync_partners(household: &Household, this_device: DeviceId) -> Vec<SyncPartner> {
        household
            .devices
            .iter()
            .filter(|device| device.removal.is_none() && device.device_id != this_device)
            .map(|device| describe_partner(household, device))
            .collect()
    }

    /// The device that proved this key, or `None` for a stranger.
    pub fn find_sync_partner(
        household: &Household,
        endpoint_key: &[u8; 32],
    ) -> Option<SyncPartner> {
        HouseholdDevices::find(household, endpoint_key)
            .map(|device| describe_partner(household, device))
    }

    /// The family area for everybody, and a private one only for other
    /// devices of its owner. Only open areas count.
    pub fn select_shared_areas(partner: &SyncPartner, open: OpenHousehold) -> Vec<KeyedArea> {
        let family = open.keyring.family_key.area_id;
        let mut areas = KeyMatcher::match_keys_to_areas(open.documents, &open.area_keys);
        areas.retain(|area| {
            let area_id = area.document.area_id;
            area_id == family || partner.private_area_ids.contains(&area_id)
        });
        areas
    }
}

fn describe_partner(household: &Household, device: &Device) -> SyncPartner {
    SyncPartner {
        device_id: device.device_id,
        endpoint_key: device.public_keys.endpoint,
        private_area_ids: household
            .areas
            .iter()
            .filter(|area| area.member_id == device.member_id)
            .map(|area| area.area_id)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::device_log::EntryId;
    use mentalibra_core::{
        household::{
            Area, DevicePublicKeys, HouseholdDraft, Member, MemberId, NewHouseholdIds, Timestamp,
        },
        household_document_mapper::HouseholdDocumentMapper,
        household_factory::HouseholdFactory,
    };
    use mentalibra_store::{
        key_wrapper::KeyWrapper,
        keys::{NewHouseholdKeys, PinKey},
        secret_provider::SecretProvider,
    };

    use super::*;

    const ROBIN: MemberId = MemberId::from_bytes([2; 16]);
    const ROBINS_AREA: AreaId = AreaId::from_bytes([20; 16]);

    fn device(number: u8, member_id: MemberId) -> Device {
        Device {
            device_id: DeviceId::from_bytes([number; 16]),
            member_id,
            removal: None,
            joined_with_sheet: None,
            name: format!("Device {number}"),
            public_keys: DevicePublicKeys {
                endpoint: [number; 32],
                sealing: [number; 32],
            },
        }
    }

    /// The founder's phone and laptop, and a device of Robin.
    fn household(ids: &NewHouseholdIds) -> Household {
        let draft = HouseholdDraft {
            household_name: "Sample household".into(),
            member_name: "Alex".into(),
            device_name: "Phone".into(),
        };
        let mut household =
            HouseholdFactory::create(&draft, ids, EntryId([1; 32]), Timestamp { unix_millis: 0 });
        household.members.push(Member {
            member_id: ROBIN,
            name: "Robin".into(),
        });
        household.areas.push(Area {
            area_id: ROBINS_AREA,
            member_id: ROBIN,
        });
        household.devices.push(device(3, ids.member_id));
        household.devices.push(device(4, ROBIN));
        household
    }

    fn open(keys: &NewHouseholdKeys) -> OpenHousehold {
        let documents = HouseholdDocumentMapper::write_household(
            keys.ids.family_area_id,
            &household(&keys.ids),
        );
        // Robin's area never gets here, only the knowledge that it exists.
        let documents = documents
            .into_iter()
            .filter(|area| area.area_id != ROBINS_AREA)
            .collect();
        OpenHousehold {
            keyring: KeyWrapper::assemble_keyring(
                &PinKey(keys.device_secrets.sealing.clone()),
                SecretProvider::draw_pin_parameters(),
                &keys.device_keys(),
            ),
            area_keys: vec![keys.family_key.clone(), keys.personal_key.clone()],
            documents,
        }
    }

    fn partner(household: &Household, endpoint: u8) -> SyncPartner {
        SyncRules::find_sync_partner(household, &[endpoint; 32]).unwrap()
    }

    fn shared(partner: &SyncPartner, open: OpenHousehold) -> Vec<AreaId> {
        SyncRules::select_shared_areas(partner, open)
            .into_iter()
            .map(|area| area.document.area_id)
            .collect()
    }

    #[test]
    fn every_other_device_is_a_partner() {
        let ids = SecretProvider::draw_new_household_keys().ids;
        let household = household(&ids);
        let partners = SyncRules::select_sync_partners(&household, ids.device_id);
        assert_eq!(
            partners,
            [
                SyncPartner {
                    device_id: DeviceId::from_bytes([3; 16]),
                    endpoint_key: [3; 32],
                    private_area_ids: vec![ids.private_area_id],
                },
                SyncPartner {
                    device_id: DeviceId::from_bytes([4; 16]),
                    endpoint_key: [4; 32],
                    private_area_ids: vec![ROBINS_AREA],
                },
            ]
        );
    }

    #[test]
    fn device_without_the_key_of_a_partner_is_a_stranger() {
        let ids = SecretProvider::draw_new_household_keys().ids;
        let household = household(&ids);
        assert_eq!(
            partner(&household, 4).device_id,
            DeviceId::from_bytes([4; 16])
        );
        assert_eq!(SyncRules::find_sync_partner(&household, &[5; 32]), None);
    }

    #[test]
    fn private_area_goes_only_to_devices_of_its_owner() {
        let keys = SecretProvider::draw_new_household_keys();
        let household = household(&keys.ids);
        let (family, private) = (keys.ids.family_area_id, keys.ids.private_area_id);
        assert_eq!(
            shared(&partner(&household, 3), open(&keys)),
            [family, private]
        );
        assert_eq!(shared(&partner(&household, 4), open(&keys)), [family]);
    }

    #[test]
    fn closed_private_area_is_not_shared() {
        let keys = SecretProvider::draw_new_household_keys();
        let family = keys.ids.family_area_id;
        let mut open = open(&keys);
        open.area_keys.retain(|key| key.area_id == family);
        open.documents.retain(|area| area.area_id == family);
        assert_eq!(shared(&partner(&household(&keys.ids), 3), open), [family]);
    }
}
