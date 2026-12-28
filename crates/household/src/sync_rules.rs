//! Who gets which area.

use mentalibra_core::{
    device_log::{DeviceState, HouseholdAccess},
    household::DeviceId,
};
use mentalibra_store::{key_matcher::KeyMatcher, keys::KeyedArea};

use crate::{
    household_devices::HouseholdDevices,
    session::{KnownDevices, OpenHousehold},
};

/// Another device of the household.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncPartner {
    pub device_id: DeviceId,
    pub endpoint_key: [u8; 32],
    /// Whether the person who uses this device uses that one too.
    pub is_own: bool,
}

/// Decides who this device syncs with, and what, from the device log alone.
/// Both sides apply the rules on their own.
#[derive(Debug)]
pub struct SyncRules;

impl SyncRules {
    /// Every active device of the household except this one. A device that is
    /// not active itself has none.
    pub fn select_sync_partners(
        access: &HouseholdAccess,
        this_device: DeviceId,
    ) -> Vec<SyncPartner> {
        let Some(own) = HouseholdDevices::find_active(access, this_device) else {
            return Vec::new();
        };
        access
            .devices
            .iter()
            .filter(|device| device.state == DeviceState::Active)
            .filter(|device| device.device_id != this_device)
            .map(|device| SyncPartner {
                device_id: device.device_id,
                endpoint_key: device.public_keys.endpoint,
                is_own: device.member_id == own.member_id,
            })
            .collect()
    }

    /// The addresses of every other device of the same person, whatever became
    /// of it or of this one. Without this device in the log, of everybody.
    pub fn list_own_devices(access: &HouseholdAccess, this_device: DeviceId) -> Vec<[u8; 32]> {
        let mut devices = access.devices.iter();
        let own = devices.find(|device| device.device_id == this_device);
        let own = own.map(|device| device.member_id);
        access
            .devices
            .iter()
            .filter(|device| device.device_id != this_device)
            .filter(|device| own.is_none_or(|own| device.member_id == own))
            .map(|device| device.public_keys.endpoint)
            .collect()
    }

    /// The partner that proved this key, or `None` for a stranger.
    pub fn find_sync_partner(
        access: &HouseholdAccess,
        this_device: DeviceId,
        endpoint_key: &[u8; 32],
    ) -> Option<SyncPartner> {
        Self::select_sync_partners(access, this_device)
            .into_iter()
            .find(|partner| partner.endpoint_key == *endpoint_key)
    }

    /// The same, but `None` as well while no area may leave this device: if the
    /// device log is not saved, or if a device wrote something about access
    /// that this app does not know. It may be that somebody was removed.
    pub fn find_area_partner(
        known: &KnownDevices,
        this_device: DeviceId,
        endpoint_key: &[u8; 32],
    ) -> Option<SyncPartner> {
        let may_share = known.is_saved && known.access.blocked_by.is_empty();
        Self::find_sync_partner(&known.access, this_device, endpoint_key).filter(|_| may_share)
    }

    /// The family area for everybody, and the private one and the background
    /// area only for other devices of the same person. Only open areas count.
    pub fn select_shared_areas(partner: &SyncPartner, open: OpenHousehold) -> Vec<KeyedArea> {
        let family = open.keyring.family_key.area_id;
        let private = open.keyring.personal_key_wrapped.area_id;
        let background = open.keyring.background.map(|keys| keys.area_key.area_id);
        let mut areas = KeyMatcher::match_keys_to_areas(open.documents, &open.area_keys);
        areas.retain(|area| {
            let area_id = area.document.area_id;
            let is_personal = area_id == private || Some(area_id) == background;
            area_id == family || (is_personal && partner.is_own)
        });
        areas
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        device_log::Ownership, household::AreaId, log_identifiers::LogIdentifiers,
    };

    use super::*;
    use crate::{
        session::Session,
        setup_interactors::test_data::{PIN, TestDevice, draft},
    };

    /// The founder's phone, a laptop of the same person, and Robin's phone.
    struct TestHousehold {
        device: TestDevice,
        session: Session,
        laptop: [u8; 32],
        robin: [u8; 32],
    }

    fn household() -> TestHousehold {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        let add = |ownership| {
            let added = device.add_device(&session, ownership);
            added.public_keys().endpoint
        };
        TestHousehold {
            laptop: add(Ownership::OwnDevice),
            robin: add(Ownership::NewPerson),
            device,
            session,
        }
    }

    impl TestHousehold {
        fn this_device(&self) -> DeviceId {
            self.session.read_locked_keyring().device_id
        }

        fn partners(&self, of: DeviceId) -> Vec<SyncPartner> {
            SyncRules::select_sync_partners(&self.session.read_known_devices().access, of)
        }

        fn find(&self, endpoint_key: &[u8; 32]) -> Option<SyncPartner> {
            let access = self.session.read_known_devices().access;
            SyncRules::find_sync_partner(&access, self.this_device(), endpoint_key)
        }

        fn shared_with(&self, endpoint_key: &[u8; 32]) -> Vec<AreaId> {
            let open = self.session.read_open_household();
            let partner = self.find(endpoint_key).unwrap();
            SyncRules::select_shared_areas(&partner, open)
                .into_iter()
                .map(|area| area.document.area_id)
                .collect()
        }
    }

    fn partner(endpoint_key: [u8; 32], is_own: bool) -> SyncPartner {
        SyncPartner {
            device_id: LogIdentifiers::device_id(&endpoint_key),
            endpoint_key,
            is_own,
        }
    }

    #[test]
    fn every_other_active_device_is_a_partner() {
        let home = household();
        let mut expected = [partner(home.laptop, true), partner(home.robin, false)];
        expected.sort_by_key(|partner| partner.device_id);
        assert_eq!(home.partners(home.this_device()), expected);

        let robin = partner(home.robin, false).device_id;
        home.device.remove_device(&home.session, robin);
        assert_eq!(
            home.partners(home.this_device()),
            [partner(home.laptop, true)]
        );
        assert_eq!(home.partners(robin), [], "it was removed itself");
    }

    #[test]
    fn own_devices_stay_own_devices_after_a_removal() {
        let home = household();
        let list = |this_device| {
            let access = home.session.read_known_devices().access;
            SyncRules::list_own_devices(&access, this_device)
        };
        let secrets = home.session.read_locked_keyring().device_secrets;
        let phone = secrets.public_keys().endpoint;
        let laptop = LogIdentifiers::device_id(&home.laptop);
        assert_eq!(list(home.this_device()), [home.laptop]);
        home.device.remove_device(&home.session, laptop);
        assert_eq!(list(home.this_device()), [home.laptop]);
        assert_eq!(list(laptop), [phone], "it was removed itself");
        assert_eq!(list(DeviceId::from_bytes([1; 16])).len(), 3, "a stranger");
    }

    #[test]
    fn only_the_key_of_a_partner_is_accepted() {
        let home = household();
        assert_eq!(home.find(&home.robin), Some(partner(home.robin, false)));
        assert_eq!(home.find(&[5; 32]), None);
        let secrets = home.session.read_locked_keyring().device_secrets;
        assert_eq!(home.find(&secrets.public_keys().endpoint), None, "itself");
    }

    #[test]
    fn no_areas_while_the_log_is_unsaved_or_unclear() {
        let home = household();
        let known = home.session.read_known_devices();
        let find = |known: &KnownDevices, key: &[u8; 32]| {
            SyncRules::find_area_partner(known, home.this_device(), key)
        };
        assert_eq!(find(&known, &home.laptop), home.find(&home.laptop));
        assert_eq!(find(&known, &[5; 32]), None);
        let mut unsaved = known.clone();
        unsaved.is_saved = false;
        assert_eq!(find(&unsaved, &home.laptop), None);
        let mut unclear = known;
        unclear.access.blocked_by.insert(home.this_device());
        assert_eq!(find(&unclear, &home.laptop), None);
    }

    #[test]
    fn personal_areas_go_only_to_devices_of_their_owner() {
        let home = household();
        let ring = home.session.read_locked_keyring();
        let (family, private) = (ring.family_key.area_id, ring.personal_key_wrapped.area_id);
        let background = ring.background.unwrap().area_key.area_id;
        let everything = [family, private, background];
        assert_eq!(home.shared_with(&home.laptop), everything);
        assert_eq!(home.shared_with(&home.robin), [family]);
        home.session.forget_private_area();
        assert_eq!(home.shared_with(&home.laptop), [family, background]);
        assert_eq!(home.shared_with(&home.robin), [family]);
    }

    #[test]
    fn an_area_that_nobody_knows_is_never_shared() {
        let home = household();
        let mut open = home.session.read_open_household();
        open.keyring.personal_key_wrapped.area_id = AreaId::from_bytes([1; 16]);
        open.keyring.background = None;
        let laptop = home.find(&home.laptop).unwrap();
        assert_eq!(SyncRules::select_shared_areas(&laptop, open).len(), 1);
    }
}
