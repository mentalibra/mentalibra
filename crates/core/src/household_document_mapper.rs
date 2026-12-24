//! Translates between the readable household and its area documents.

use automerge::{
    AutoCommit, ObjId, ObjType, ROOT, ReadDoc, ScalarValue, Value, transaction::Transactable,
};

use crate::{
    area_schema as schema,
    household::{
        Area, AreaDocument, AreaId, Device, DeviceId, DevicePublicKeys, DeviceRemoval,
        FamilyKeyUpdate, Household, HouseholdId, Member, MemberId, RESTORED_DEVICE_NAME,
        RESTORED_PERSON_NAME, RecoveryWrap, SheetId, SheetJoin, Timestamp, WrappedKey,
    },
};

/// Translates a household to area documents and back. What changes, and
/// whether it may, is decided elsewhere.
#[derive(Debug)]
pub struct HouseholdDocumentMapper;

impl HouseholdDocumentMapper {
    /// The documents of a household: the family area, then every private one,
    /// still without entries.
    pub fn write_household(family_area_id: AreaId, household: &Household) -> Vec<AreaDocument> {
        let private = household
            .areas
            .iter()
            .map(|area| Self::write_private_document(area, household.founded_at));
        std::iter::once(Self::write_family_document(family_area_id, household))
            .chain(private)
            .collect()
    }

    /// The family document that holds the whole household.
    fn write_family_document(family_area_id: AreaId, household: &Household) -> AreaDocument {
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

    /// The document of a private area without entries.
    pub fn write_private_document(area: &Area, now: Timestamp) -> AreaDocument {
        let mut private = create_area(area.area_id, schema::KIND_PRIVATE);
        let document = &mut private.document;
        put(
            document,
            &ROOT,
            schema::MEMBER_ID,
            area.member_id.to_string(),
        );
        put(document, &ROOT, schema::CREATED_AT, now.unix_millis);
        private
    }

    /// The empty, device-local vault document.
    pub fn write_vault_document(area_id: AreaId) -> AreaDocument {
        create_area(area_id, schema::KIND_VAULT)
    }

    /// Reads the household from its family document, ignoring other areas.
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

    /// Writes the relays every device of the household uses, ordered by address
    /// when read back. An empty list brings back the default ones.
    pub fn write_relays(mut area: AreaDocument, relay_urls: &[String]) -> AreaDocument {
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

    /// Writes a member, new or changed, into the family document.
    pub fn write_member(mut area: AreaDocument, member: &Member) -> AreaDocument {
        put_member(&mut area.document, member);
        area
    }

    /// Writes a device, new or changed, into the family document.
    pub fn write_device(mut area: AreaDocument, device: &Device) -> AreaDocument {
        put_device(&mut area.document, device);
        area
    }

    /// Writes whose private area this is into the family document.
    pub fn write_area(mut area: AreaDocument, private: &Area) -> AreaDocument {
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

    /// Writes the update of one device. Each device has its own entry, so
    /// that a merge keeps updates written at the same time.
    pub fn write_family_key_update(
        mut area: AreaDocument,
        update: &FamilyKeyUpdate,
    ) -> AreaDocument {
        put_family_key_update(&mut area.document, update);
        area
    }

    /// Reads the latest family key update of every device.
    pub fn read_family_key_updates(area: &AreaDocument) -> Vec<FamilyKeyUpdate> {
        let document = &area.document;
        document
            .keys(ROOT)
            .filter_map(|field| {
                let author = field.strip_prefix(schema::FAMILY_KEY_UPDATE_OF)?;
                family_key_update_in(document, author, &child(document, &ROOT, &field)?)
            })
            .collect()
    }

    /// Writes the one valid recovery wrap into the family document.
    pub fn write_recovery_wrap(mut area: AreaDocument, wrap: &RecoveryWrap) -> AreaDocument {
        put_recovery(&mut area.document, wrap);
        area
    }
}

/// The identity of the area, if the document follows a layout we know and
/// everything written only once has exactly one value.
pub(crate) fn area_id_in(document: &AutoCommit) -> Option<AreaId> {
    if number(document, &ROOT, schema::SCHEMA)? != schema::SCHEMA_VERSION {
        return None;
    }
    if fixed_writes_in(document).iter().any(|ids| ids.len() > 1) {
        return None;
    }
    let area_id = AreaId::parse(&text(document, &ROOT, schema::AREA_ID)?)?;
    let is_household = household_in(document).is_some();
    let readable = match text(document, &ROOT, schema::KIND)?.as_str() {
        schema::KIND_FAMILY => is_household,
        schema::KIND_PRIVATE => {
            let member_id = text(document, &ROOT, schema::MEMBER_ID)?;
            MemberId::parse(&member_id).is_some() && !is_household
        }
        schema::KIND_VAULT => true,
        _ => false,
    };
    readable.then_some(area_id)
}

/// Which writes gave the values that never change after founding: one list
/// for each value, with more than one entry if devices contradict each other.
pub(crate) fn fixed_writes_in(document: &AutoCommit) -> Vec<Vec<ObjId>> {
    let household = child(document, &ROOT, schema::HOUSEHOLD);
    let in_household = household
        .iter()
        .flat_map(|entry| [schema::ID, schema::FOUNDED_AT].map(|key| (entry, key)));
    [
        schema::SCHEMA,
        schema::AREA_ID,
        schema::KIND,
        schema::MEMBER_ID,
        schema::HOUSEHOLD,
    ]
    .map(|key| (&ROOT, key))
    .into_iter()
    .chain(in_household)
    .map(|(map, key)| values(document, map, key).map(|(_, id)| id).collect())
    .collect()
}

/// The highest number under `key`, hidden ones included.
pub(crate) fn highest_number_in(document: &AutoCommit, key: &str) -> Option<i64> {
    values(document, &ROOT, key)
        .filter_map(|(value, _)| value.as_i64())
        .max()
}

pub(crate) fn household_in(document: &AutoCommit) -> Option<Household> {
    if text(document, &ROOT, schema::KIND).as_deref() == Some(schema::KIND_VAULT) {
        return None;
    }
    let household = child(document, &ROOT, schema::HOUSEHOLD)?;
    Some(Household {
        household_id: HouseholdId::parse(&text(document, &household, schema::ID)?)?,
        // Whoever may rename the household can also break its name. That must
        // not make everything else unreadable.
        name: text(document, &household, schema::NAME).unwrap_or_default(),
        founded_at: Timestamp {
            unix_millis: number(document, &household, schema::FOUNDED_AT)?,
        },
        members: members_in(document),
        devices: devices_in(document),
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
        removal: device_removal_in(document, entry),
        joined_with_sheet: sheet_join_in(document, entry),
    })
}

/// Two devices may write the same device concurrently, for example when both
/// let in the same recovered device. Automerge then keeps both versions and
/// shows one of them. A removal in any version counts, so that a concurrent
/// write cannot hide it.
fn devices_in(document: &AutoCommit) -> Vec<Device> {
    let Some(collection) = child(document, &ROOT, schema::DEVICES) else {
        return Vec::new();
    };
    document
        .keys(&collection)
        .filter_map(|id| {
            let mut device = device_in(document, &id, &child(document, &collection, &id)?)?;
            let versions = versions_of(document, &collection, &id);
            device.removal = versions
                .iter()
                .find_map(|entry| device_removal_in(document, entry));
            device.name = chosen_name(document, &versions, device.name, RESTORED_DEVICE_NAME);
            Some(device)
        })
        .collect()
}

/// Members may have concurrent versions for the same reason as devices.
fn members_in(document: &AutoCommit) -> Vec<Member> {
    let Some(collection) = child(document, &ROOT, schema::MEMBERS) else {
        return Vec::new();
    };
    document
        .keys(&collection)
        .filter_map(|id| {
            let mut member = member_in(document, &id, &child(document, &collection, &id)?)?;
            let versions = versions_of(document, &collection, &id);
            member.name = chosen_name(document, &versions, member.name, RESTORED_PERSON_NAME);
            Some(member)
        })
        .collect()
}

fn versions_of(document: &AutoCommit, collection: &ObjId, id: &str) -> Vec<ObjId> {
    document
        .get_all(collection, id)
        .map(|versions| {
            versions
                .into_iter()
                .filter(|(value, _)| value.to_objtype() == Some(ObjType::Map))
                .map(|(_, entry)| entry)
                .collect()
        })
        .unwrap_or_default()
}

/// A restored device asks under a neutral name and sets its own once it
/// joined, on the version it was sent. If another caller wrote a version of
/// its own, the chosen name still counts, whichever version Automerge shows.
fn chosen_name(document: &AutoCommit, versions: &[ObjId], shown: String, neutral: &str) -> String {
    if shown != neutral {
        return shown;
    }
    versions
        .iter()
        .filter_map(|entry| text(document, entry, schema::NAME))
        .filter(|name| name != neutral)
        .max()
        .unwrap_or(shown)
}

fn sheet_join_in(document: &AutoCommit, entry: &ObjId) -> Option<SheetJoin> {
    let join = child(document, entry, schema::JOINED_WITH_SHEET)?;
    Some(SheetJoin {
        sheet_id: SheetId::parse(&text(document, &join, schema::ID)?)?,
        joined_at: Timestamp {
            unix_millis: number(document, &join, schema::JOINED_AT)?,
        },
    })
}

fn device_removal_in(document: &AutoCommit, entry: &ObjId) -> Option<DeviceRemoval> {
    let removal = child(document, entry, schema::REMOVAL)?;
    Some(DeviceRemoval {
        removed_at: Timestamp {
            unix_millis: number(document, &removal, schema::REMOVED_AT)?,
        },
        removed_by: MemberId::parse(&text(document, &removal, schema::REMOVED_BY)?)?,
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
        key_version: version_in(document, &entry)?,
        salt: key(document, &entry, schema::SALT)?,
        nonce: key(document, &entry, schema::NONCE)?,
        wrapped_key: bytes(document, &entry, schema::WRAPPED_KEY)?,
        proof_public_key: key(document, &entry, schema::PROOF_KEY)?,
        sealing_public_key: key(document, &entry, schema::SEALING_KEY),
        rotated_key: child(document, &entry, schema::ROTATED_KEY)
            .and_then(|wrapped| wrapped_key_in(document, &wrapped)),
        created_at: Timestamp {
            unix_millis: number(document, &entry, schema::CREATED_AT)?,
        },
        created_by: text(document, &entry, schema::CREATED_BY).and_then(|id| DeviceId::parse(&id)),
    })
}

/// An update with an unreadable wrapping does not count at all.
fn family_key_update_in(document: &AutoCommit, id: &str, entry: &ObjId) -> Option<FamilyKeyUpdate> {
    let wrapped = child(document, entry, schema::DEVICES)?;
    let devices = document
        .keys(&wrapped)
        .map(|id| {
            let key = wrapped_key_in(document, &child(document, &wrapped, &id)?)?;
            Some((DeviceId::parse(&id)?, key))
        })
        .collect::<Option<_>>()?;
    let recovery = match child(document, entry, schema::RECOVERY) {
        Some(sheet) => Some((
            SheetId::parse(&text(document, &sheet, schema::ID)?)?,
            wrapped_key_in(document, &sheet)?,
        )),
        None => None,
    };
    Some(FamilyKeyUpdate {
        author: DeviceId::parse(id)?,
        version: version_in(document, entry)?,
        devices,
        recovery,
    })
}

fn wrapped_key_in(document: &AutoCommit, entry: &ObjId) -> Option<WrappedKey> {
    Some(WrappedKey {
        area_id: AreaId::parse(&text(document, entry, schema::AREA_ID)?)?,
        version: version_in(document, entry)?,
        ephemeral_public: key(document, entry, schema::EPHEMERAL_KEY)?,
        nonce: key(document, entry, schema::NONCE)?,
        ciphertext: bytes(document, entry, schema::WRAPPED_KEY)?,
    })
}

fn version_in(document: &AutoCommit, entry: &ObjId) -> Option<u32> {
    number(document, entry, schema::KEY_VERSION)?
        .try_into()
        .ok()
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
    if let Some(removal) = device.removal {
        // Keep the record together, even if two devices remove it concurrently.
        let record = new_map(document, &entry, schema::REMOVAL);
        put(
            document,
            &record,
            schema::REMOVED_AT,
            removal.removed_at.unix_millis,
        );
        put(
            document,
            &record,
            schema::REMOVED_BY,
            removal.removed_by.to_string(),
        );
    }
    if let Some(join) = device.joined_with_sheet {
        let record = new_map(document, &entry, schema::JOINED_WITH_SHEET);
        put(document, &record, schema::ID, join.sheet_id.to_string());
        put(
            document,
            &record,
            schema::JOINED_AT,
            join.joined_at.unix_millis,
        );
    }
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
    let entry = new_map(document, &ROOT, schema::RECOVERY);
    let mut put = |key, value: ScalarValue| put(document, &entry, key, value);
    put(schema::ID, wrap.sheet_id.to_string().into());
    put(schema::AREA_ID, wrap.area_id.to_string().into());
    put(schema::KEY_VERSION, i64::from(wrap.key_version).into());
    put(schema::SALT, wrap.salt.to_vec().into());
    put(schema::NONCE, wrap.nonce.to_vec().into());
    put(schema::WRAPPED_KEY, wrap.wrapped_key.clone().into());
    put(schema::PROOF_KEY, wrap.proof_public_key.to_vec().into());
    if let Some(public) = wrap.sealing_public_key {
        put(schema::SEALING_KEY, public.to_vec().into());
    }
    put(schema::CREATED_AT, wrap.created_at.unix_millis.into());
    if let Some(device_id) = wrap.created_by {
        put(schema::CREATED_BY, device_id.to_string().into());
    }
    if let Some(key) = &wrap.rotated_key {
        let rotated = new_map(document, &entry, schema::ROTATED_KEY);
        put_wrapped_key(document, &rotated, key);
    }
}

/// Directly in the document: households from before this layout have no
/// collection, and two devices creating it at once would lose one update.
fn family_key_update_field(author: DeviceId) -> String {
    format!("{}{author}", schema::FAMILY_KEY_UPDATE_OF)
}

/// Always a new map, so that no wrapping of an earlier update remains.
fn put_family_key_update(document: &mut AutoCommit, update: &FamilyKeyUpdate) {
    let entry = new_map(document, &ROOT, &family_key_update_field(update.author));
    let version = i64::from(update.version);
    put(document, &entry, schema::KEY_VERSION, version);
    let devices = new_map(document, &entry, schema::DEVICES);
    for (device_id, key) in &update.devices {
        let device = new_map(document, &devices, &device_id.to_string());
        put_wrapped_key(document, &device, key);
    }
    if let Some((sheet_id, key)) = &update.recovery {
        let sheet = new_map(document, &entry, schema::RECOVERY);
        put(document, &sheet, schema::ID, sheet_id.to_string());
        put_wrapped_key(document, &sheet, key);
    }
}

fn put_wrapped_key(document: &mut AutoCommit, entry: &ObjId, key: &WrappedKey) {
    let mut put = |name, value: ScalarValue| put(document, entry, name, value);
    put(schema::AREA_ID, key.area_id.to_string().into());
    put(schema::KEY_VERSION, i64::from(key.version).into());
    put(schema::EPHEMERAL_KEY, key.ephemeral_public.to_vec().into());
    put(schema::NONCE, key.nonce.to_vec().into());
    put(schema::WRAPPED_KEY, key.ciphertext.clone().into());
}

// Writing: only ever to maps found or created here, which Automerge accepts.

fn put(document: &mut AutoCommit, map: &ObjId, key: &str, value: impl Into<ScalarValue>) {
    document
        .put(map, key, value)
        .expect("a map takes any value");
}

/// The map under `key`, created if it is missing.
fn map_in(document: &mut AutoCommit, parent: &ObjId, key: &str) -> ObjId {
    child(document, parent, key).unwrap_or_else(|| new_map(document, parent, key))
}

/// An empty map under `key`, in place of whatever was there.
fn new_map(document: &mut AutoCommit, parent: &ObjId, key: &str) -> ObjId {
    document
        .put_object(parent, key, ObjType::Map)
        .expect("a map takes any object")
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

/// Every value under `key`, also those that lost against another one.
fn values<'a>(
    document: &'a AutoCommit,
    map: &ObjId,
    key: &str,
) -> impl Iterator<Item = (Value<'a>, ObjId)> {
    document.get_all(map, key).unwrap_or_default().into_iter()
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
    use crate::{
        device_log::EntryId,
        household::{HouseholdDraft, NewHouseholdIds},
        household_factory::HouseholdFactory,
    };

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

    pub const ANCHOR: EntryId = EntryId([1; 32]);

    pub fn ids() -> NewHouseholdIds {
        NewHouseholdIds {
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

    pub fn founding_documents() -> Vec<AreaDocument> {
        let household = HouseholdFactory::create(&draft(), &ids(), ANCHOR, NOW);
        HouseholdDocumentMapper::write_household(ids().family_area_id, &household)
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
            sealing_public_key: None,
            rotated_key: None,
            created_at: NOW,
            created_by: Some(DeviceId::from_bytes([number + 5; 16])),
        }
    }

    pub fn device(number: u8) -> Device {
        Device {
            device_id: DeviceId::from_bytes([number; 16]),
            member_id: ids().member_id,
            removal: None,
            joined_with_sheet: None,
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
    use crate::{area_codec::AreaCodec, household_factory::HouseholdFactory};

    type Mapper = HouseholdDocumentMapper;

    fn family() -> AreaDocument {
        founding_documents().remove(0)
    }

    fn merge(mut mine: AreaDocument, mut other: AreaDocument) -> AreaDocument {
        mine.document.merge(&mut other.document).unwrap();
        mine
    }

    fn recovery_of(area: AreaDocument) -> Option<RecoveryWrap> {
        Mapper::read_household(&[area]).recovery
    }

    #[test]
    fn a_sheet_from_before_has_no_creator() {
        let mut wrap = recovery(1);
        wrap.created_by = None;
        let area = Mapper::write_recovery_wrap(family(), &wrap);
        assert_eq!(recovery_of(area), Some(wrap));
    }

    fn devices_of(area: AreaDocument) -> Vec<Device> {
        Mapper::read_household(&[area]).devices
    }

    #[test]
    fn a_device_joined_with_a_sheet_keeps_the_sheet_and_time() {
        let mut joined = device(7);
        joined.joined_with_sheet = Some(SheetJoin {
            sheet_id: SheetId::from_bytes([3; 16]),
            joined_at: Timestamp { unix_millis: 42 },
        });
        let area = Mapper::write_device(family(), &joined);
        assert!(devices_of(area).contains(&joined));
    }

    #[test]
    fn a_removal_in_one_of_two_concurrent_versions_counts() {
        let mut base = family();
        let added = device(7);
        let mut removed = added.clone();
        removed.removal = Some(DeviceRemoval {
            removed_at: Timestamp { unix_millis: 9 },
            removed_by: ids().member_id,
        });
        // Both devices write the same new device independently, one removes it.
        let mut fork = AreaDocument {
            area_id: base.area_id,
            document: base.document.fork(),
        };
        fork = Mapper::write_device(fork, &added);
        let one = Mapper::write_device(Mapper::write_device(base, &added), &removed);
        let other = fork;
        for merged in [merge(one.clone(), other.clone()), merge(other, one)] {
            let devices = devices_of(merged);
            let found = devices.iter().find(|d| d.device_id == added.device_id);
            assert_eq!(found.and_then(|d| d.removal), removed.removal);
        }
    }

    #[test]
    fn a_chosen_name_wins_over_the_neutral_one_of_a_concurrent_version() {
        let mut base = family();
        let neutral_member = Member {
            member_id: MemberId::from_bytes([8; 16]),
            name: RESTORED_PERSON_NAME.into(),
        };
        let neutral_device = Device {
            member_id: neutral_member.member_id,
            name: RESTORED_DEVICE_NAME.into(),
            ..device(7)
        };
        let write_neutral = |area| {
            Mapper::write_device(Mapper::write_member(area, &neutral_member), &neutral_device)
        };
        // Two callers write the same restored device independently. Which
        // version Automerge shows depends on the actors: try both ways.
        for actor in [[0_u8; 16], [0xff; 16]] {
            let mut document = base.document.fork();
            document.set_actor(automerge::ActorId::from(actor));
            let fork = write_neutral(AreaDocument {
                area_id: base.area_id,
                document,
            });
            let one = write_neutral(AreaDocument {
                area_id: base.area_id,
                document: base.document.fork(),
            });
            assert_chosen_names_win(one, fork, &neutral_member, &neutral_device);
        }
    }

    fn assert_chosen_names_win(
        mut one: AreaDocument,
        fork: AreaDocument,
        neutral_member: &Member,
        neutral_device: &Device,
    ) {
        // The restored device got one of them and names itself.
        one = Mapper::write_member(
            one,
            &Member {
                name: "Robin".into(),
                ..neutral_member.clone()
            },
        );
        one = Mapper::write_device(
            one,
            &Device {
                name: "Tablet".into(),
                ..neutral_device.clone()
            },
        );
        for merged in [
            merge(one.clone(), fork.clone()),
            merge(fork.clone(), one.clone()),
        ] {
            let household = Mapper::read_household(&[merged]);
            let member = household
                .members
                .iter()
                .find(|m| m.member_id == neutral_member.member_id);
            assert_eq!(member.map(|m| m.name.as_str()), Some("Robin"));
            let device = household
                .devices
                .iter()
                .find(|d| d.device_id == neutral_device.device_id);
            assert_eq!(device.map(|d| d.name.as_str()), Some("Tablet"));
        }
    }

    #[test]
    fn newest_recovery_wrap_is_read_back() {
        assert_eq!(recovery_of(family()), None);
        let mut area = family();
        for number in [1, 10] {
            area = Mapper::write_recovery_wrap(area, &recovery(number));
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
        let one = Mapper::write_recovery_wrap(one, &recovery(1));
        let other = Mapper::write_recovery_wrap(other, &recovery(10));
        let merged = recovery_of(merge(one.clone(), other.clone()));
        assert!([Some(recovery(1)), Some(recovery(10))].contains(&merged));
        let swapped = recovery_of(merge(other, one));
        assert_eq!(merged, swapped);
    }

    #[test]
    fn concurrent_key_updates_keep_both_authors_and_their_envelopes() {
        let mut area = family();
        let other = stored_copy(&mut area);
        let wrap = |byte| crate::household::WrappedKey {
            area_id: ids().family_area_id,
            version: 2,
            ephemeral_public: [byte; 32],
            nonce: [byte; 24],
            ciphertext: vec![byte; 48],
        };
        let first = FamilyKeyUpdate {
            author: ids().device_id,
            version: 2,
            devices: vec![(ids().device_id, wrap(1))],
            recovery: Some((recovery(1).sheet_id, wrap(2))),
        };
        let second = FamilyKeyUpdate {
            author: device(8).device_id,
            devices: vec![(ids().device_id, wrap(3))],
            ..first.clone()
        };
        assert!(Mapper::read_family_key_updates(&area).is_empty());
        let one = Mapper::write_family_key_update(area, &first);
        let two = Mapper::write_family_key_update(other, &second);
        for merged in [merge(one.clone(), two.clone()), merge(two, one)] {
            let got = Mapper::read_family_key_updates(&merged);
            assert_eq!(got.len(), 2);
            assert!(got.contains(&first));
            assert!(got.contains(&second));
        }
    }

    #[test]
    fn a_later_key_update_replaces_the_earlier_one_of_the_same_device() {
        let wrap = |version| WrappedKey {
            area_id: ids().family_area_id,
            version,
            ephemeral_public: [1; 32],
            nonce: [2; 24],
            ciphertext: vec![3; 48],
        };
        let update = |version, devices: &[u8]| FamilyKeyUpdate {
            author: ids().device_id,
            version,
            devices: devices
                .iter()
                .map(|number| (device(*number).device_id, wrap(version)))
                .collect(),
            recovery: None,
        };
        let area = Mapper::write_family_key_update(family(), &update(2, &[4, 5]));
        let mut area = Mapper::write_family_key_update(area, &update(3, &[4]));
        assert_eq!(
            Mapper::read_family_key_updates(&area),
            [update(3, &[4])],
            "nothing of the earlier update remains"
        );

        let field = family_key_update_field(ids().device_id);
        let entry = child(&area.document, &ROOT, &field).unwrap();
        let devices = child(&area.document, &entry, schema::DEVICES).unwrap();
        let id = device(4).device_id.to_string();
        let wrapped = child(&area.document, &devices, &id).unwrap();
        put(&mut area.document, &wrapped, schema::NONCE, vec![1]);
        assert!(
            Mapper::read_family_key_updates(&area).is_empty(),
            "an unreadable wrapping"
        );
    }

    #[test]
    fn current_recovery_wrap_round_trips_with_its_public_key_and_envelope() {
        let updated = RecoveryWrap {
            sealing_public_key: Some([88; 32]),
            rotated_key: Some(crate::household::WrappedKey {
                area_id: ids().family_area_id,
                version: 7,
                ephemeral_public: [12; 32],
                nonce: [13; 24],
                ciphertext: vec![14; 48],
            }),
            ..recovery(1)
        };
        assert_eq!(
            recovery_of(Mapper::write_recovery_wrap(family(), &updated)),
            Some(updated)
        );
    }

    #[test]
    fn incomplete_recovery_wrap_does_not_count() {
        for key in [schema::SALT, schema::KEY_VERSION, schema::WRAPPED_KEY] {
            let mut area = Mapper::write_recovery_wrap(family(), &recovery(1));
            let (_, entry) = area.document.get(ROOT, schema::RECOVERY).unwrap().unwrap();
            area.document.delete(&entry, key).unwrap();
            assert_eq!(recovery_of(area), None, "{key}");
        }
    }

    fn documents() -> (AreaDocument, AreaDocument) {
        let mut areas = founding_documents();
        assert_eq!(areas.len(), 2);
        let private = areas.remove(1);
        (areas.remove(0), private)
    }

    /// The area as another device has it: loaded, with its own identity.
    fn stored_copy(area: &mut AreaDocument) -> AreaDocument {
        AreaCodec::decode_area(&AreaCodec::encode_area(area)).unwrap()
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
        let family = Mapper::write_relays(family, &urls(&["a", "b"]));
        assert_eq!(relays_of(&family), urls(&["a", "b"]));
        let family = Mapper::write_relays(family, &urls(&["b", "c"]));
        assert_eq!(relays_of(&family), urls(&["b", "c"]));
        assert_eq!(relays_of(&Mapper::write_relays(family, &[])), urls(&[]));
    }

    #[test]
    fn household_from_before_the_relay_list_still_works() {
        let (mut family, _) = documents();
        family.document.delete(ROOT, schema::RELAYS).unwrap();
        assert_eq!(relays_of(&family), urls(&[]));
        let family = Mapper::write_relays(family, &urls(&["a"]));
        assert_eq!(relays_of(&family), urls(&["a"]));
    }

    #[test]
    fn relays_added_on_two_devices_are_both_kept() {
        let (mut family, _) = documents();
        let other = Mapper::write_relays(stored_copy(&mut family), &urls(&["b"]));
        let family = Mapper::write_relays(family, &urls(&["a"]));
        assert_eq!(relays_of(&merge(family, other)), urls(&["a", "b"]));
    }

    #[test]
    fn written_household_reads_back_complete() {
        let household = HouseholdFactory::create(&draft(), &ids(), ANCHOR, NOW);
        let mut areas = founding_documents();
        areas.reverse();
        assert_eq!(Mapper::read_household(&areas), household);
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
    fn family_area_is_found_wherever_it_is_in_the_list() {
        let (family, private) = documents();
        let family_area_id = family.area_id;
        assert_eq!(
            Mapper::find_family_area(&[private, family]),
            Some(family_area_id)
        );
        let (_, private) = documents();
        assert_eq!(Mapper::find_family_area(&[private]), None);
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

        let family = Mapper::write_device(Mapper::write_member(family, &member), &device);
        let household = Mapper::read_household(&[family]);
        assert_eq!(household.members.len(), 2);
        assert!(household.members.contains(&member));
        assert_eq!(household.devices.len(), 2);
        assert!(household.devices.contains(&device));
    }

    #[test]
    fn concurrent_rename_does_not_restore_a_removed_device() {
        let mut family = Mapper::write_device(family(), &device(9));
        let renamed = Device {
            name: "Renamed".into(),
            ..device(9)
        };
        let removed = Device {
            removal: Some(crate::household::DeviceRemoval {
                removed_at: NOW,
                removed_by: ids().member_id,
            }),
            ..device(9)
        };
        let other = Mapper::write_device(stored_copy(&mut family), &renamed);
        let family = Mapper::write_device(family, &removed);
        for merged in [merge(family.clone(), other.clone()), merge(other, family)] {
            let household = Mapper::read_household(&[merged]);
            let found = household
                .devices
                .iter()
                .find(|d| d.device_id == removed.device_id);
            assert_eq!(found.and_then(|d| d.removal), removed.removal);
        }
    }

    #[test]
    fn adding_a_known_device_updates_it() {
        let (family, _) = documents();
        let family = Mapper::write_device(family, &device(9));
        let mut renamed = device(9);
        renamed.name = "New name".into();
        let household = Mapper::read_household(&[Mapper::write_device(family, &renamed)]);
        assert_eq!(household.devices.len(), 2);
        assert!(household.devices.contains(&renamed));
    }

    #[test]
    fn devices_added_at_the_same_time_both_survive_in_any_order() {
        let (mut family, _) = documents();
        let on_phone = Mapper::write_device(stored_copy(&mut family), &device(30));
        let on_laptop = Mapper::write_device(stored_copy(&mut family), &device(40));

        let one = merge(on_phone.clone(), on_laptop.clone());
        let other = merge(on_laptop, on_phone);
        let household = Mapper::read_household(&[one]);
        assert_eq!(household.devices.len(), 3);
        assert!(household.devices.contains(&device(30)));
        assert!(household.devices.contains(&device(40)));
        assert_eq!(household, Mapper::read_household(&[other]));
    }

    #[test]
    fn device_with_a_key_of_wrong_length_is_skipped() {
        let (family, _) = documents();
        let mut family = Mapper::write_device(family, &device(30));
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
