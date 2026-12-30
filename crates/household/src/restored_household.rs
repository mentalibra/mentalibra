//! Founds a household that goes on with the content of a backup.

use mentalibra_core::{
    household::{Area, AreaDocument, Member, MemberId, Timestamp},
    household_document_mapper::HouseholdDocumentMapper,
    household_replacement::HouseholdReplacement,
    log_identifiers::LogIdentifiers,
    member_replacement::MemberReplacement,
    member_succession::MemberSuccession,
    member_succession_document_mapper::MemberSuccessionDocumentMapper,
};
use mentalibra_store::keys::{AreaKey, DeviceKeys, NewHouseholdKeys};

use crate::{
    pending_join_approval::ApprovedDevice, private_area::PrivateArea, session::KnownDevices,
    setup_interactors::found_device_log,
};

/// What the new household consists of. Nothing is saved yet.
#[derive(Debug)]
pub struct FoundedHousehold {
    pub keys: DeviceKeys,
    pub documents: Vec<AreaDocument>,
    pub known_devices: KnownDevices,
}

/// Gives the content of a former household new keys and a new list of
/// devices.
#[derive(Debug)]
pub struct RestoredHousehold;

impl RestoredHousehold {
    /// A device of the former household does not belong to the new one, even
    /// if somebody stole it. Everybody else is let in again.
    ///
    /// `private` is the private area of the former member, or nothing if it
    /// starts empty.
    ///
    /// `None` if the former member is not in the household.
    pub fn found(
        family: &AreaDocument,
        private: Option<&AreaDocument>,
        former: MemberId,
        device_name: &str,
        keys: NewHouseholdKeys,
        now: Timestamp,
    ) -> Option<FoundedHousehold> {
        let household = HouseholdDocumentMapper::read_household(std::slice::from_ref(family));
        let mut members = household.members.into_iter();
        let name = members.find(|member| member.member_id == former)?.name;
        let known_devices = found_device_log(device_name, &keys, now);
        let household_id = LogIdentifiers::household_id(known_devices.log.household_anchor);
        let member = Member {
            member_id: keys.ids.member_id,
            name,
        };
        let document = HouseholdReplacement::replace(family.clone(), household_id, now);
        let document = HouseholdDocumentMapper::remove_areas(document, former);
        let document = MemberReplacement::replace(document, former, &member);
        // Then their private part can still be fetched from a backup later.
        let succession = MemberSuccession {
            former_member_id: former,
            member_id: member.member_id,
        };
        let mut document = MemberSuccessionDocumentMapper::write(document, &succession);
        let family_key = AreaKey {
            area_id: document.area_id,
            ..keys.family_key
        };
        let mut personal_key = None;
        let private = private.map(|private| {
            let area = Area {
                area_id: private.area_id,
                member_id: member.member_id,
            };
            document = HouseholdDocumentMapper::write_area(document.clone(), &area);
            personal_key = Some(AreaKey {
                area_id: private.area_id,
                ..keys.personal_key
            });
            MemberReplacement::replace(private.clone(), former, &member)
        });
        let founder = ApprovedDevice {
            member_id: member.member_id,
            device_id: keys.ids.device_id,
            device_secrets: keys.device_secrets,
            family_key,
            personal_key,
            documents: std::iter::once(document).chain(private).collect(),
            known_devices: known_devices.clone(),
        };
        let (keys, documents) = PrivateArea::complete(founder, now);
        Some(FoundedHousehold {
            keys,
            documents,
            known_devices,
        })
    }
}
