//! Translates between the readable household and its area documents.

use automerge::{
    AutoCommit, ObjId, ObjType, ROOT, ReadDoc, ScalarValue, transaction::Transactable,
};

use crate::{
    area_schema as schema,
    household::{
        Area, AreaDocument, AreaId, Device, DeviceId, DevicePublicKeys, Household, HouseholdDraft,
        HouseholdId, Member, MemberId, NewHouseholdIds, RecoveryWrap, SheetId, Timestamp,
    },
};

/// Why two area documents could not be merged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeProblem {
    /// The documents belong to different areas.
    DifferentAreas,
    /// Automerge refused the other document's changes.
    Rejected(String),
}

/// Maps a household to area documents and back.
#[derive(Debug)]
pub struct HouseholdDocumentMapper;

impl HouseholdDocumentMapper {
    /// The documents of a new household: the family area, then the private one.
    pub fn create_household_documents(
        draft: &HouseholdDraft,
        ids: &NewHouseholdIds,
        now: Timestamp,
    ) -> Vec<AreaDocument> {
        let household = Self::build_household_record(draft, ids, now);
        vec![
            Self::create_family_document(ids.family_area_id, &household),
            Self::create_private_document(ids.private_area_id, ids.member_id, now),
        ]
    }

    /// The new household with its first member, device and private area.
    fn build_household_record(
        draft: &HouseholdDraft,
        ids: &NewHouseholdIds,
        now: Timestamp,
    ) -> Household {
        Household {
            household_id: ids.household_id,
            name: draft.household_name.clone(),
            founded_at: now,
            members: vec![Member {
                member_id: ids.member_id,
                name: draft.member_name.clone(),
            }],
            devices: vec![Device {
                device_id: ids.device_id,
                member_id: ids.member_id,
                name: draft.device_name.clone(),
                public_keys: ids.device_public_keys,
            }],
            areas: vec![Area {
                area_id: ids.private_area_id,
                member_id: ids.member_id,
            }],
            relay_urls: Vec::new(),
            recovery: None,
        }
    }

    /// The family document that holds the whole household.
    fn create_family_document(family_area_id: AreaId, household: &Household) -> AreaDocument {
        let mut family = create_area(family_area_id, schema::KIND_FAMILY);
        let document = &mut family.document;
        let entry = map_in(document, &ROOT, schema::HOUSEHOLD);
        put(
            document,
            &entry,
            schema::ID,
            household.household_id.to_string(),
        );
        put(document, &entry, schema::NAME, household.name.as_str());
        put(
            document,
            &entry,
            schema::FOUNDED_AT,
            household.founded_at.unix_millis,
        );
        for member in &household.members {
            put_member(document, member);
        }
        for device in &household.devices {
            put_device(document, device);
        }
        for area in &household.areas {
            put_area(document, area);
        }
        map_in(document, &ROOT, schema::RELAYS);
        family
    }

    /// The empty private document of a member.
    pub fn create_private_document(
        area_id: AreaId,
        member_id: MemberId,
        now: Timestamp,
    ) -> AreaDocument {
        let mut private = create_area(area_id, schema::KIND_PRIVATE);
        let document = &mut private.document;
        put(document, &ROOT, schema::MEMBER_ID, member_id.to_string());
        put(document, &ROOT, schema::CREATED_AT, now.unix_millis);
        private
    }

    /// Reads the household from its family document, ignoring private ones.
    ///
    /// Entries that lack a required value are left out.
    ///
    /// # Panics
    /// If there is no family document. Every device of a household has one,
    /// and `AreaCodec` rejects a family document without a household.
    pub fn read_household(areas: &[AreaDocument]) -> Household {
        areas
            .iter()
            .find_map(|area| household_in(&area.document))
            .expect("a household always has its family document")
    }

    /// Sets the relays every device of the household uses, ordered by address
    /// when read back. An empty list brings back the default ones.
    pub fn replace_relays(mut area: AreaDocument, relay_urls: &[String]) -> AreaDocument {
        let document = &mut area.document;
        let relays = map_in(document, &ROOT, schema::RELAYS);
        for known in relays_in(document) {
            if !relay_urls.contains(&known) {
                document
                    .delete(&relays, known)
                    .expect("the key was just read");
            }
        }
        for url in relay_urls {
            put(document, &relays, url, true);
        }
        area
    }

    /// Adds or updates a member in the family document.
    pub fn add_member(mut area: AreaDocument, member: &Member) -> AreaDocument {
        put_member(&mut area.document, member);
        area
    }

    /// Adds or updates a device in the family document.
    pub fn add_device(mut area: AreaDocument, device: &Device) -> AreaDocument {
        put_device(&mut area.document, device);
        area
    }

    /// Records in the family document whose private area this is.
    pub fn add_area(mut area: AreaDocument, private: &Area) -> AreaDocument {
        put_area(&mut area.document, private);
        area
    }

    /// Which of the documents is the family document, if there is one.
    pub fn find_family_area(areas: &[AreaDocument]) -> Option<AreaId> {
        areas
            .iter()
            .find(|area| household_in(&area.document).is_some())
            .map(|area| area.area_id)
    }

    /// Makes a recovery sheet the valid one in the family document.
    pub fn record_recovery_wrap(mut area: AreaDocument, wrap: &RecoveryWrap) -> AreaDocument {
        put_recovery(&mut area.document, wrap);
        area
    }

    /// Brings the changes of both copies of an area together.
    pub fn merge_areas(
        mut mine: AreaDocument,
        mut other: AreaDocument,
    ) -> Result<AreaDocument, MergeProblem> {
        if mine.area_id != other.area_id {
            return Err(MergeProblem::DifferentAreas);
        }
        mine.document
            .merge(&mut other.document)
            .map_err(|error| MergeProblem::Rejected(error.to_string()))?;
        Ok(mine)
    }
}

/// The identity of the area, if the document follows a layout we know.
pub(crate) fn area_id_in(document: &AutoCommit) -> Option<AreaId> {
    if number(document, &ROOT, schema::SCHEMA)? != schema::SCHEMA_VERSION {
        return None;
    }
    let area_id = AreaId::parse(&text(document, &ROOT, schema::AREA_ID)?)?;
    let readable = match text(document, &ROOT, schema::KIND)?.as_str() {
        schema::KIND_FAMILY => household_in(document).is_some(),
        schema::KIND_PRIVATE => true,
        _ => false,
    };
    readable.then_some(area_id)
}

fn household_in(document: &AutoCommit) -> Option<Household> {
    let household = child(document, &ROOT, schema::HOUSEHOLD)?;
    Some(Household {
        household_id: HouseholdId::parse(&text(document, &household, schema::ID)?)?,
        name: text(document, &household, schema::NAME)?,
        founded_at: Timestamp {
            unix_millis: number(document, &household, schema::FOUNDED_AT)?,
        },
        members: entries(document, schema::MEMBERS, member_in),
        devices: entries(document, schema::DEVICES, device_in),
        areas: entries(document, schema::AREAS, area_in),
        relay_urls: relays_in(document),
        recovery: recovery_in(document),
    })
}

fn member_in(document: &AutoCommit, id: &str, entry: &ObjId) -> Option<Member> {
    Some(Member {
        member_id: MemberId::parse(id)?,
        name: text(document, entry, schema::NAME)?,
    })
}

fn device_in(document: &AutoCommit, id: &str, entry: &ObjId) -> Option<Device> {
    Some(Device {
        device_id: DeviceId::parse(id)?,
        member_id: MemberId::parse(&text(document, entry, schema::MEMBER_ID)?)?,
        name: text(document, entry, schema::NAME)?,
        public_keys: DevicePublicKeys {
            endpoint: key(document, entry, schema::ENDPOINT_KEY)?,
            sealing: key(document, entry, schema::SEALING_KEY)?,
        },
    })
}

fn area_in(document: &AutoCommit, id: &str, entry: &ObjId) -> Option<Area> {
    Some(Area {
        area_id: AreaId::parse(id)?,
        member_id: MemberId::parse(&text(document, entry, schema::MEMBER_ID)?)?,
    })
}

fn relays_in(document: &AutoCommit) -> Vec<String> {
    child(document, &ROOT, schema::RELAYS)
        .map(|relays| document.keys(&relays).collect())
        .unwrap_or_default()
}

fn recovery_in(document: &AutoCommit) -> Option<RecoveryWrap> {
    let entry = child(document, &ROOT, schema::RECOVERY)?;
    Some(RecoveryWrap {
        sheet_id: SheetId::parse(&text(document, &entry, schema::ID)?)?,
        area_id: AreaId::parse(&text(document, &entry, schema::AREA_ID)?)?,
        key_version: number(document, &entry, schema::KEY_VERSION)?
            .try_into()
            .ok()?,
        salt: key(document, &entry, schema::SALT)?,
        nonce: key(document, &entry, schema::NONCE)?,
        wrapped_key: bytes(document, &entry, schema::WRAPPED_KEY)?,
        proof_public_key: key(document, &entry, schema::PROOF_KEY)?,
        created_at: Timestamp {
            unix_millis: number(document, &entry, schema::CREATED_AT)?,
        },
    })
}

fn create_area(area_id: AreaId, kind: &str) -> AreaDocument {
    let mut document = AutoCommit::new();
    put(&mut document, &ROOT, schema::SCHEMA, schema::SCHEMA_VERSION);
    put(&mut document, &ROOT, schema::AREA_ID, area_id.to_string());
    put(&mut document, &ROOT, schema::KIND, kind);
    AreaDocument { area_id, document }
}

fn put_member(document: &mut AutoCommit, member: &Member) {
    let entry = entry_in(document, schema::MEMBERS, &member.member_id.to_string());
    put(document, &entry, schema::NAME, member.name.as_str());
}

fn put_device(document: &mut AutoCommit, device: &Device) {
    let entry = entry_in(document, schema::DEVICES, &device.device_id.to_string());
    put(
        document,
        &entry,
        schema::MEMBER_ID,
        device.member_id.to_string(),
    );
    put(document, &entry, schema::NAME, device.name.as_str());
    let keys = &device.public_keys;
    put(
        document,
        &entry,
        schema::ENDPOINT_KEY,
        keys.endpoint.to_vec(),
    );
    put(document, &entry, schema::SEALING_KEY, keys.sealing.to_vec());
}

fn put_area(document: &mut AutoCommit, area: &Area) {
    let entry = entry_in(document, schema::AREAS, &area.area_id.to_string());
    put(
        document,
        &entry,
        schema::MEMBER_ID,
        area.member_id.to_string(),
    );
}

/// Always a new map: if two devices confirm a sheet at the same time, one of
/// them wins as a whole.
fn put_recovery(document: &mut AutoCommit, wrap: &RecoveryWrap) {
    let entry = document
        .put_object(ROOT, schema::RECOVERY, ObjType::Map)
        .expect("a map takes any object");
    let mut put = |key, value: ScalarValue| put(document, &entry, key, value);
    put(schema::ID, wrap.sheet_id.to_string().into());
    put(schema::AREA_ID, wrap.area_id.to_string().into());
    put(schema::KEY_VERSION, i64::from(wrap.key_version).into());
    put(schema::SALT, wrap.salt.to_vec().into());
    put(schema::NONCE, wrap.nonce.to_vec().into());
    put(schema::WRAPPED_KEY, wrap.wrapped_key.clone().into());
    put(schema::PROOF_KEY, wrap.proof_public_key.to_vec().into());
    put(schema::CREATED_AT, wrap.created_at.unix_millis.into());
}

// Writing: only ever to maps found or created here, which Automerge accepts.

fn put(document: &mut AutoCommit, map: &ObjId, key: &str, value: impl Into<ScalarValue>) {
    document
        .put(map, key, value)
        .expect("a map takes any value");
}

/// The map under `key`, created if it is missing.
fn map_in(document: &mut AutoCommit, parent: &ObjId, key: &str) -> ObjId {
    child(document, parent, key).unwrap_or_else(|| {
        document
            .put_object(parent, key, ObjType::Map)
            .expect("a map takes any object")
    })
}

/// The entry `id` of the collection `name`, created if it is missing.
fn entry_in(document: &mut AutoCommit, name: &str, id: &str) -> ObjId {
    let collection = map_in(document, &ROOT, name);
    map_in(document, &collection, id)
}

// Reading: anything missing or of another type is `None`.

fn scalar(document: &AutoCommit, map: &ObjId, key: &str) -> Option<ScalarValue> {
    let (value, _) = document.get(map, key).ok()??;
    value.into_scalar().ok()
}

fn text(document: &AutoCommit, map: &ObjId, key: &str) -> Option<String> {
    scalar(document, map, key)?.into_string().ok()
}

fn number(document: &AutoCommit, map: &ObjId, key: &str) -> Option<i64> {
    scalar(document, map, key)?.as_i64()
}

fn key<const N: usize>(document: &AutoCommit, map: &ObjId, key: &str) -> Option<[u8; N]> {
    bytes(document, map, key)?.try_into().ok()
}

fn bytes(document: &AutoCommit, map: &ObjId, key: &str) -> Option<Vec<u8>> {
    scalar(document, map, key)?.into_bytes().ok()
}

fn child(document: &AutoCommit, parent: &ObjId, key: &str) -> Option<ObjId> {
    let (value, id) = document.get(parent, key).ok()??;
    (value.to_objtype() == Some(ObjType::Map)).then_some(id)
}

/// Every readable entry of the collection `name`, ordered by identifier.
fn entries<T>(
    document: &AutoCommit,
    name: &str,
    read: impl Fn(&AutoCommit, &str, &ObjId) -> Option<T>,
) -> Vec<T> {
    let Some(collection) = child(document, &ROOT, name) else {
        return Vec::new();
    };
    document
        .keys(&collection)
        .filter_map(|id| read(document, &id, &child(document, &collection, &id)?))
        .collect()
}

#[cfg(test)]
pub(crate) mod test_data {
    use super::*;
    use crate::household::{AreaId, DeviceId, DevicePublicKeys, HouseholdId, MemberId};

    pub const NOW: Timestamp = Timestamp {
        unix_millis: 1_800_000_000_123,
    };

    pub fn draft() -> HouseholdDraft {
        HouseholdDraft {
            household_name: "Sample household".into(),
            member_name: "Alex".into(),
            device_name: "Test phone".into(),
        }
    }

    pub fn ids() -> NewHouseholdIds {
        NewHouseholdIds {
            household_id: HouseholdId::from_bytes([1; 16]),
            member_id: MemberId::from_bytes([2; 16]),
            device_id: DeviceId::from_bytes([3; 16]),
            family_area_id: AreaId::from_bytes([4; 16]),
            private_area_id: AreaId::from_bytes([5; 16]),
            device_public_keys: DevicePublicKeys {
                endpoint: [6; 32],
                sealing: [7; 32],
            },
        }
    }

    pub fn recovery(number: u8) -> RecoveryWrap {
        RecoveryWrap {
            sheet_id: SheetId::from_bytes([number; 16]),
            area_id: ids().family_area_id,
            key_version: 3,
            salt: [number + 1; 32],
            nonce: [number + 2; 24],
            wrapped_key: vec![number + 3; 48],
            proof_public_key: [number + 4; 32],
            created_at: NOW,
        }
    }

    pub fn device(number: u8) -> Device {
        Device {
            device_id: DeviceId::from_bytes([number; 16]),
            member_id: ids().member_id,
            name: format!("Device {number}"),
            public_keys: DevicePublicKeys {
                endpoint: [number; 32],
                sealing: [number + 1; 32],
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use automerge::{ROOT, ReadDoc, transaction::Transactable};

    use super::{test_data::*, *};
    use crate::area_codec::AreaCodec;

    type Mapper = HouseholdDocumentMapper;

    fn family() -> AreaDocument {
        Mapper::create_household_documents(&draft(), &ids(), NOW).remove(0)
    }

    fn recovery_of(area: AreaDocument) -> Option<RecoveryWrap> {
        Mapper::read_household(&[area]).recovery
    }

    #[test]
    fn newest_recovery_wrap_is_read_back() {
        assert_eq!(recovery_of(family()), None);
        let mut area = family();
        for number in [1, 10] {
            area = Mapper::record_recovery_wrap(area, &recovery(number));
            assert_eq!(recovery_of(area.clone()), Some(recovery(number)));
        }
    }

    #[test]
    fn recovery_wraps_confirmed_at_the_same_time_never_mix() {
        let mut one = family();
        let other = AreaDocument {
            area_id: one.area_id,
            document: one.document.fork(),
        };
        let one = Mapper::record_recovery_wrap(one, &recovery(1));
        let other = Mapper::record_recovery_wrap(other, &recovery(10));
        let merged = recovery_of(Mapper::merge_areas(one.clone(), other.clone()).unwrap());
        assert!([Some(recovery(1)), Some(recovery(10))].contains(&merged));
        let swapped = recovery_of(Mapper::merge_areas(other, one).unwrap());
        assert_eq!(merged, swapped);
    }

    #[test]
    fn incomplete_recovery_wrap_does_not_count() {
        for key in [schema::SALT, schema::KEY_VERSION, schema::WRAPPED_KEY] {
            let mut area = Mapper::record_recovery_wrap(family(), &recovery(1));
            let (_, entry) = area.document.get(ROOT, schema::RECOVERY).unwrap().unwrap();
            area.document.delete(&entry, key).unwrap();
            assert_eq!(recovery_of(area), None, "{key}");
        }
    }

    fn documents() -> (AreaDocument, AreaDocument) {
        let mut areas = Mapper::create_household_documents(&draft(), &ids(), NOW);
        assert_eq!(areas.len(), 2);
        let private = areas.remove(1);
        (areas.remove(0), private)
    }

    /// The area as another device has it: loaded, with its own identity.
    fn stored_copy(area: &mut AreaDocument) -> AreaDocument {
        AreaCodec::decode_area(&AreaCodec::encode_area(area)).unwrap()
    }

    #[test]
    fn founded_household_reads_back_complete() {
        let (family, private) = documents();
        let ids = ids();
        assert_eq!(
            Mapper::read_household(&[private, family]),
            Household {
                household_id: ids.household_id,
                name: "Sample household".into(),
                founded_at: NOW,
                members: vec![Member {
                    member_id: ids.member_id,
                    name: "Alex".into(),
                }],
                devices: vec![Device {
                    device_id: ids.device_id,
                    member_id: ids.member_id,
                    name: "Test phone".into(),
                    public_keys: ids.device_public_keys,
                }],
                areas: vec![Area {
                    area_id: ids.private_area_id,
                    member_id: ids.member_id,
                }],
                relay_urls: Vec::new(),
                recovery: None,
            }
        );
    }

    fn relays_of(area: &AreaDocument) -> Vec<String> {
        Mapper::read_household(std::slice::from_ref(area)).relay_urls
    }

    fn urls(names: &[&str]) -> Vec<String> {
        names
            .iter()
            .map(|name| format!("https://{name}.example"))
            .collect()
    }

    #[test]
    fn relays_are_replaced() {
        let (family, _) = documents();
        let family = Mapper::replace_relays(family, &urls(&["a", "b"]));
        assert_eq!(relays_of(&family), urls(&["a", "b"]));
        let family = Mapper::replace_relays(family, &urls(&["b", "c"]));
        assert_eq!(relays_of(&family), urls(&["b", "c"]));
        assert_eq!(relays_of(&Mapper::replace_relays(family, &[])), urls(&[]));
    }

    #[test]
    fn household_from_before_the_relay_list_still_works() {
        let (mut family, _) = documents();
        family.document.delete(ROOT, schema::RELAYS).unwrap();
        assert_eq!(relays_of(&family), urls(&[]));
        let family = Mapper::replace_relays(family, &urls(&["a"]));
        assert_eq!(relays_of(&family), urls(&["a"]));
    }

    #[test]
    fn relays_added_on_two_devices_are_both_kept() {
        let (mut family, _) = documents();
        let other = Mapper::replace_relays(stored_copy(&mut family), &urls(&["b"]));
        let family = Mapper::replace_relays(family, &urls(&["a"]));
        assert_eq!(
            relays_of(&Mapper::merge_areas(family, other).unwrap()),
            urls(&["a", "b"])
        );
    }

    #[test]
    fn private_area_is_a_separate_document_without_family_data() {
        let (family, private) = documents();
        assert_eq!(family.area_id, ids().family_area_id);
        assert_eq!(private.area_id, ids().private_area_id);

        let mut keys: Vec<_> = private.document.keys(ROOT).collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                schema::AREA_ID,
                schema::CREATED_AT,
                schema::KIND,
                schema::MEMBER_ID,
                schema::SCHEMA
            ]
        );
        let text = |key| {
            let (value, _) = private.document.get(ROOT, key).unwrap().unwrap();
            value.into_string().unwrap()
        };
        assert_eq!(text(schema::KIND), schema::KIND_PRIVATE);
        assert_eq!(text(schema::MEMBER_ID), ids().member_id.to_string());
    }

    #[test]
    #[should_panic(expected = "family document")]
    fn private_documents_alone_hold_no_household() {
        let (_, private) = documents();
        Mapper::read_household(&[private]);
    }

    #[test]
    fn added_member_and_device_are_read_back() {
        let (family, _) = documents();
        let member = Member {
            member_id: MemberId::from_bytes([20; 16]),
            name: "Robin".into(),
        };
        let mut device = device(21);
        device.member_id = member.member_id;

        let family = Mapper::add_device(Mapper::add_member(family, &member), &device);
        let household = Mapper::read_household(&[family]);
        assert_eq!(household.members.len(), 2);
        assert!(household.members.contains(&member));
        assert_eq!(household.devices.len(), 2);
        assert!(household.devices.contains(&device));
    }

    #[test]
    fn adding_a_known_device_updates_it() {
        let (family, _) = documents();
        let family = Mapper::add_device(family, &device(9));
        let mut renamed = device(9);
        renamed.name = "New name".into();
        let household = Mapper::read_household(&[Mapper::add_device(family, &renamed)]);
        assert_eq!(household.devices.len(), 2);
        assert!(household.devices.contains(&renamed));
    }

    #[test]
    fn devices_added_at_the_same_time_both_survive_in_any_order() {
        let (mut family, _) = documents();
        let on_phone = Mapper::add_device(stored_copy(&mut family), &device(30));
        let on_laptop = Mapper::add_device(stored_copy(&mut family), &device(40));

        let one = Mapper::merge_areas(on_phone.clone(), on_laptop.clone()).unwrap();
        let other = Mapper::merge_areas(on_laptop, on_phone).unwrap();
        let household = Mapper::read_household(&[one]);
        assert_eq!(household.devices.len(), 3);
        assert!(household.devices.contains(&device(30)));
        assert!(household.devices.contains(&device(40)));
        assert_eq!(household, Mapper::read_household(&[other]));
    }

    #[test]
    fn different_areas_do_not_merge() {
        let (family, private) = documents();
        assert_eq!(
            Mapper::merge_areas(family, private).err(),
            Some(MergeProblem::DifferentAreas)
        );
    }

    #[test]
    fn contradicting_histories_do_not_merge() {
        // A plain clone keeps the writer's identity, so both copies claim
        // to be the same writer's next change.
        let (family, _) = documents();
        let one = Mapper::add_device(family.clone(), &device(30));
        let other = Mapper::add_device(family, &device(40));
        assert!(matches!(
            Mapper::merge_areas(one, other),
            Err(MergeProblem::Rejected(_))
        ));
    }

    #[test]
    fn device_with_a_key_of_wrong_length_is_skipped() {
        let (family, _) = documents();
        let mut family = Mapper::add_device(family, &device(30));
        let document = &mut family.document;
        let entry = entry_in(document, schema::DEVICES, &device(30).device_id.to_string());
        put(document, &entry, schema::SEALING_KEY, vec![1; 31]);
        assert_eq!(Mapper::read_household(&[family]).devices.len(), 1);
    }

    #[test]
    fn incomplete_entries_are_skipped() {
        let (mut family, _) = documents();
        let document = &mut family.document;
        for (map, id) in [
            (schema::MEMBERS, "no id".to_string()),
            (schema::MEMBERS, MemberId::from_bytes([50; 16]).to_string()),
            (schema::DEVICES, device(51).device_id.to_string()),
            (schema::AREAS, AreaId::from_bytes([52; 16]).to_string()),
        ] {
            let (_, parent) = document.get(ROOT, map).unwrap().unwrap();
            document
                .put_object(&parent, id, automerge::ObjType::Map)
                .unwrap();
        }
        let household = Mapper::read_household(&[family]);
        assert_eq!(household.members.len(), 1);
        assert_eq!(household.devices.len(), 1);
        assert_eq!(household.areas.len(), 1);
    }
}
