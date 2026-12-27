//! Translates between the readable household and its area documents.

use automerge::{
    AutoCommit, ObjId, ObjType, ROOT, ReadDoc, ScalarValue, Value, transaction::Transactable,
};

use crate::{
    area_schema as schema,
    device_log::SignedSeal,
    document_fields::{child, delete, map_in, new_map, number, put, text, values},
    household::{
        Area, AreaDocument, AreaId, DeviceId, Household, HouseholdId, Member, MemberId,
        RESTORED_PERSON_NAME, SheetId, SignedKeyUpdate, Timestamp,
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
        for (device_id, name) in &household.device_names {
            put_device_name(document, *device_id, name);
        }
        for area in &household.areas {
            put_area(document, area);
        }
        map_in(document, &ROOT, schema::RELAYS);
        map_in(document, &ROOT, schema::DEVICE_NAMES);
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

    /// The empty document of a background area. Every device of its person
    /// may create it, so it only says what all of them write.
    pub fn write_background_document(area_id: AreaId) -> AreaDocument {
        create_area(area_id, schema::KIND_BACKGROUND)
    }

    /// Whether this is the document of a background area.
    pub fn is_background_document(area: &AreaDocument) -> bool {
        is_background(&area.document)
    }

    /// Whose private area this is. `None` for any other kind of area.
    pub fn find_private_owner(area: &AreaDocument) -> Option<MemberId> {
        let document = &area.document;
        let kind = text(document, &ROOT, schema::KIND)?;
        let member_id = text(document, &ROOT, schema::MEMBER_ID)?;
        (kind == schema::KIND_PRIVATE).then(|| MemberId::parse(&member_id))?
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

    /// Forgets a member who has no device after all.
    pub fn remove_member(mut area: AreaDocument, member_id: MemberId) -> AreaDocument {
        let document = &mut area.document;
        if let Some(members) = child(document, &ROOT, schema::MEMBERS) {
            delete(document, &members, &member_id.to_string());
        }
        area
    }

    /// Writes the name a device chose into the family document.
    pub fn write_device_name(
        mut area: AreaDocument,
        device_id: DeviceId,
        name: &str,
    ) -> AreaDocument {
        put_device_name(&mut area.document, device_id, name);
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

    /// Writes the key update of this device. Each device has its own entry, so
    /// that a merge keeps updates written at the same time.
    pub fn write_family_key_update(
        mut area: AreaDocument,
        author: DeviceId,
        update: &SignedKeyUpdate,
    ) -> AreaDocument {
        let document = &mut area.document;
        let field = format!("{}{author}", schema::FAMILY_KEY_UPDATE_OF);
        let value = [update.signature.as_slice(), &update.bytes].concat();
        put(document, &ROOT, &field, value);
        area
    }

    /// Writes the seal of a recovery sheet. There is one for each sheet, so
    /// that two devices that replace the sheet at once keep both.
    pub fn write_sheet_seal(
        mut area: AreaDocument,
        sheet_id: SheetId,
        seal: &SignedSeal,
    ) -> AreaDocument {
        put(
            &mut area.document,
            &ROOT,
            &seal_key(sheet_id),
            [seal.signature.as_slice(), &seal.seal].concat(),
        );
        area
    }

    /// The seals of this sheet: more than one if several were written at the
    /// same time. Nothing is checked yet.
    pub fn read_sheet_seals(area: &AreaDocument, sheet_id: SheetId) -> Vec<SignedSeal> {
        values(&area.document, &ROOT, &seal_key(sheet_id))
            .filter_map(|(value, _)| {
                let value = value.into_scalar().ok()?.into_bytes().ok()?;
                let (signature, seal) = value.split_first_chunk()?;
                Some(SignedSeal {
                    seal: seal.try_into().ok()?,
                    signature: *signature,
                })
            })
            .collect()
    }

    /// Makes the content of a former household that of a new one. What belongs
    /// to the former list of devices goes.
    pub fn give_new_identity(mut area: AreaDocument, household_id: HouseholdId) -> AreaDocument {
        let document = &mut area.document;
        let household = map_in(document, &ROOT, schema::HOUSEHOLD);
        put(document, &household, schema::ID, household_id.to_string());
        for field in document.keys(ROOT).collect::<Vec<_>>() {
            let is_former = [
                schema::FAMILY_KEY_UPDATE_OF,
                schema::BACKUP_STATUS,
                schema::SHEET_SEAL,
                schema::DEVICE_STATUS,
                schema::WAKE_ENDPOINT,
            ]
            .iter()
            .any(|kind| field.starts_with(kind));
            if is_former {
                delete(document, &ROOT, &field);
            }
        }
        new_map(document, &ROOT, schema::DEVICE_NAMES);
        area
    }

    /// Forgets which private areas the member has: nobody can open them again.
    pub fn remove_areas(mut area: AreaDocument, member_id: MemberId) -> AreaDocument {
        let document = &mut area.document;
        let former = entries(document, schema::AREAS, area_in);
        if let Some(areas) = child(document, &ROOT, schema::AREAS) {
            for private in former.iter().filter(|one| one.member_id == member_id) {
                delete(document, &areas, &private.area_id.to_string());
            }
        }
        area
    }

    /// Reads the latest key update of every device, and whatever was written
    /// there at the same time. Nothing is checked yet.
    pub fn read_family_key_updates(area: &AreaDocument) -> Vec<SignedKeyUpdate> {
        let document = &area.document;
        document
            .keys(ROOT)
            .filter(|field| field.starts_with(schema::FAMILY_KEY_UPDATE_OF))
            .flat_map(|field| values(document, &ROOT, &field).collect::<Vec<_>>())
            .filter_map(|(value, _)| {
                let value = value.into_scalar().ok()?.into_bytes().ok()?;
                let (signature, bytes) = value.split_first_chunk()?;
                Some(SignedKeyUpdate {
                    bytes: bytes.to_vec(),
                    signature: *signature,
                })
            })
            .collect()
    }
}

/// The identity of the area, if the document follows a layout we know and
/// everything written only once has exactly one value.
pub(crate) fn area_id_in(document: &AutoCommit) -> Option<AreaId> {
    if number(document, &ROOT, schema::SCHEMA)? != schema::SCHEMA_VERSION {
        return None;
    }
    if fixed_writes_in(document)
        .iter()
        .any(|writes| writes.len() > 1)
    {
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
        schema::KIND_VAULT | schema::KIND_BACKGROUND => true,
        _ => false,
    };
    readable.then_some(area_id)
}

/// Where a value that never changes after founding comes from.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum FixedWrite {
    /// This very write.
    Once(ObjId),
    /// Whoever wrote this value.
    Same(ScalarValue),
}

/// What gave the values that never change after founding: one list for each
/// value, with more than one entry if devices contradict each other.
///
/// Every device of a person creates the background area on its own. There,
/// writes of the same value count as one. Everywhere else, only one device
/// ever writes them.
pub(crate) fn fixed_writes_in(document: &AutoCommit) -> Vec<Vec<FixedWrite>> {
    let is_background = is_background(document);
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
    .map(|(map, key)| {
        let mut writes = Vec::new();
        for (value, id) in values(document, map, key) {
            let write = match value {
                Value::Scalar(value) if is_background => FixedWrite::Same(value.into_owned()),
                _ => FixedWrite::Once(id),
            };
            if !writes.contains(&write) {
                writes.push(write);
            }
        }
        writes
    })
    .collect()
}

/// Whether nobody claims that it is anything else.
fn is_background(document: &AutoCommit) -> bool {
    let mut kinds = values(document, &ROOT, schema::KIND).peekable();
    kinds.peek().is_some() && kinds.all(|(kind, _)| kind.as_str() == Some(schema::KIND_BACKGROUND))
}

/// The highest number under `key`, hidden ones included.
pub(crate) fn highest_number_in(document: &AutoCommit, key: &str) -> Option<i64> {
    values(document, &ROOT, key)
        .filter_map(|(value, _)| value.as_i64())
        .max()
}

pub(crate) fn household_in(document: &AutoCommit) -> Option<Household> {
    let kind = text(document, &ROOT, schema::KIND);
    if matches!(
        kind.as_deref(),
        Some(schema::KIND_VAULT | schema::KIND_BACKGROUND)
    ) {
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
        device_names: device_names_in(document),
        areas: entries(document, schema::AREAS, area_in),
        relay_urls: relays_in(document),
    })
}

fn member_in(document: &AutoCommit, id: &str, entry: &ObjId) -> Option<Member> {
    Some(Member {
        member_id: MemberId::parse(id)?,
        name: text(document, entry, schema::NAME)?,
    })
}

fn device_names_in(document: &AutoCommit) -> Vec<(DeviceId, String)> {
    let Some(names) = child(document, &ROOT, schema::DEVICE_NAMES) else {
        return Vec::new();
    };
    document
        .keys(&names)
        .filter_map(|id| Some((DeviceId::parse(&id)?, text(document, &names, &id)?)))
        .collect()
}

/// Two devices may write the same member concurrently, when both let in the
/// same recovered device. Automerge then keeps both versions and shows one.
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

fn seal_key(sheet_id: SheetId) -> String {
    format!("{}{sheet_id}", schema::SHEET_SEAL)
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

/// The collection exists since the household was founded: two devices creating
/// it at once would lose one of the names.
fn put_device_name(document: &mut AutoCommit, device_id: DeviceId, name: &str) {
    let names = map_in(document, &ROOT, schema::DEVICE_NAMES);
    put(document, &names, &device_id.to_string(), name);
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

/// The entry `id` of the collection `name`, created if it is missing.
fn entry_in(document: &mut AutoCommit, name: &str, id: &str) -> ObjId {
    let collection = map_in(document, &ROOT, name);
    map_in(document, &collection, id)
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
        household::{DevicePublicKeys, HouseholdDraft, NewHouseholdIds},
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

    #[test]
    fn each_kind_of_area_is_told_apart() {
        let area_id = AreaId::from_bytes([1; 16]);
        let member_id = MemberId::from_bytes([2; 16]);
        let now = Timestamp { unix_millis: 0 };
        let private = Mapper::write_private_document(&Area { area_id, member_id }, now);
        let background = Mapper::write_background_document(area_id);
        // Says whose it is, but is of another kind.
        let mut vault = Mapper::write_vault_document(area_id);
        let owner = member_id.to_string();
        vault.document.put(ROOT, schema::MEMBER_ID, owner).unwrap();
        for (area, is_background, owner) in [
            (private, false, Some(member_id)),
            (background, true, None),
            (vault, false, None),
            (family(), false, None),
        ] {
            assert_eq!(Mapper::is_background_document(&area), is_background);
            assert_eq!(Mapper::find_private_owner(&area), owner);
        }
    }

    #[test]
    fn a_chosen_name_wins_over_the_neutral_one_of_a_concurrent_version() {
        let mut base = family();
        let neutral = Member {
            member_id: MemberId::from_bytes([8; 16]),
            name: RESTORED_PERSON_NAME.into(),
        };
        // Two callers write the same restored person independently. Which
        // version Automerge shows depends on the actors: try both ways.
        for actor in [[0_u8; 16], [0xff; 16]] {
            let mut document = base.document.fork();
            document.set_actor(automerge::ActorId::from(actor));
            let area_id = base.area_id;
            let fork = Mapper::write_member(AreaDocument { area_id, document }, &neutral);
            let one = Mapper::write_member(stored_copy(&mut base), &neutral);
            // The restored device got one of them and names itself.
            let named = Member {
                name: "Robin".into(),
                ..neutral.clone()
            };
            let one = Mapper::write_member(one, &named);
            for merged in [merge(one.clone(), fork.clone()), merge(fork, one)] {
                assert!(Mapper::read_household(&[merged]).members.contains(&named));
            }
        }
    }

    #[test]
    fn names_chosen_on_two_devices_are_both_kept() {
        let mut family = family();
        let (one, other) = ([7, 8])
            .map(|number| DeviceId::from_bytes([number; 16]))
            .into();
        let on_other = Mapper::write_device_name(stored_copy(&mut family), other, "Laptop");
        let on_one = Mapper::write_device_name(family, one, "Tablet");
        let household = Mapper::read_household(&[merge(on_one, on_other)]);
        let expected = [(one, "Tablet".to_owned()), (other, "Laptop".to_owned())];
        assert_eq!(household.device_names, expected);
    }

    fn key_update(number: u8) -> SignedKeyUpdate {
        SignedKeyUpdate {
            bytes: vec![number; 5],
            signature: [number; 64],
        }
    }

    #[test]
    fn a_later_key_update_replaces_the_earlier_one_of_the_same_device() {
        assert_eq!(Mapper::read_family_key_updates(&family()), []);
        let author = DeviceId::from_bytes([7; 16]);
        let area = Mapper::write_family_key_update(family(), author, &key_update(1));
        let area = Mapper::write_family_key_update(area, author, &key_update(2));
        assert_eq!(Mapper::read_family_key_updates(&area), [key_update(2)]);
    }

    #[test]
    fn key_updates_written_at_the_same_time_are_all_read() {
        let mut area = family();
        let authors = [7, 8].map(|number| DeviceId::from_bytes([number; 16]));
        let other = stored_copy(&mut area);
        let other = Mapper::write_family_key_update(other, authors[0], &key_update(1));
        let area = Mapper::write_family_key_update(area, authors[0], &key_update(2));
        let mut area = Mapper::write_family_key_update(area, authors[1], &key_update(3));
        let too_short = format!("{}0", schema::FAMILY_KEY_UPDATE_OF);
        put(&mut area.document, &ROOT, &too_short, vec![1; 63]);
        let mut found = Mapper::read_family_key_updates(&merge(area, other));
        found.sort_by_key(|update| update.signature);
        assert_eq!(found, [1, 2, 3].map(key_update));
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
    fn incomplete_entries_are_skipped() {
        let (mut family, _) = documents();
        let document = &mut family.document;
        for (map, id) in [
            (schema::MEMBERS, "no id".to_string()),
            (schema::MEMBERS, MemberId::from_bytes([50; 16]).to_string()),
            (schema::DEVICE_NAMES, "no id".to_string()),
            (schema::AREAS, AreaId::from_bytes([52; 16]).to_string()),
        ] {
            let (_, parent) = document.get(ROOT, map).unwrap().unwrap();
            document
                .put_object(&parent, id, automerge::ObjType::Map)
                .unwrap();
        }
        let household = Mapper::read_household(&[family]);
        assert_eq!(household.members.len(), 1);
        assert_eq!(household.device_names, []);
        assert_eq!(household.areas.len(), 1);
    }

    #[test]
    fn every_sheet_has_its_own_seal() {
        let [one, two] = [1, 2].map(|number| SheetId::from_bytes([number; 16]));
        let area = founding_documents().remove(0);
        let read = HouseholdDocumentMapper::read_sheet_seals;
        assert_eq!(read(&area, one), []);
        let seal = |number| SignedSeal {
            seal: [number; 32],
            signature: [number + 1; 64],
        };
        let area = HouseholdDocumentMapper::write_sheet_seal(area, one, &seal(7));
        let mut area = HouseholdDocumentMapper::write_sheet_seal(area, two, &seal(8));
        assert_eq!(read(&area, one), [seal(7)]);
        assert_eq!(read(&area, two), [seal(8)]);

        // Two devices at the same time.
        let mut other = area.clone();
        other.document = area.document.fork();
        let area = HouseholdDocumentMapper::write_sheet_seal(area, one, &seal(9));
        let other = HouseholdDocumentMapper::write_sheet_seal(other, one, &seal(10));
        let mut area = crate::area_merge::AreaMerge::run(area, other)
            .unwrap()
            .document;
        assert_eq!(read(&area, one).len(), 2);

        let document = &mut area.document;
        put(document, &ROOT, &seal_key(one), vec![7; 95]);
        put(document, &ROOT, &seal_key(two), "no seal");
        assert_eq!(read(&area, one), []);
        assert_eq!(read(&area, two), []);
    }

    #[test]
    fn a_new_identity_leaves_only_the_content() {
        let device = DeviceId::from_bytes([8; 16]);
        let sheet = SheetId::from_bytes([1; 16]);
        let update = SignedKeyUpdate {
            bytes: vec![1],
            signature: [2; 64],
        };
        let area = founding_documents().remove(0);
        let area = HouseholdDocumentMapper::write_relays(area, &["https://relay.example".into()]);
        let before = household_in(&area.document).unwrap();
        let area = HouseholdDocumentMapper::write_family_key_update(area, device, &update);
        let area = HouseholdDocumentMapper::write_device_name(area, device, "Old phone");
        let mut area = HouseholdDocumentMapper::write_sheet_seal(
            area,
            sheet,
            &SignedSeal {
                seal: [7; 32],
                signature: [8; 64],
            },
        );
        let status = format!("{}{device}", schema::BACKUP_STATUS);
        put(&mut area.document, &ROOT, &status, "2027-01-05");
        let seen = format!(
            "{}{}",
            schema::device_status_prefix(device),
            schema::SEEN_AT
        );
        put(&mut area.document, &ROOT, &seen, 5);
        let endpoint = format!("{}{device}", schema::WAKE_ENDPOINT);
        put(&mut area.document, &ROOT, &endpoint, vec![1]);
        let household_id = HouseholdId::from_bytes([9; 16]);
        let area = HouseholdDocumentMapper::give_new_identity(area, household_id);
        assert_eq!(
            household_in(&area.document),
            Some(Household {
                household_id,
                device_names: Vec::new(),
                ..before
            })
        );
        let kept: Vec<_> = area
            .document
            .keys(ROOT)
            .filter(|key| key.contains(':'))
            .collect();
        assert_eq!(kept, Vec::<String>::new());
        assert_eq!(area_id_in(&area.document), Some(area.area_id));
    }

    #[test]
    fn only_the_areas_of_one_member_are_forgotten() {
        let of_partner = Area {
            area_id: AreaId::from_bytes([20; 16]),
            member_id: MemberId::from_bytes([21; 16]),
        };
        let area = founding_documents().remove(0);
        let area = HouseholdDocumentMapper::write_area(area, &of_partner);
        let area = HouseholdDocumentMapper::remove_areas(area, ids().member_id);
        assert_eq!(household_in(&area.document).unwrap().areas, [of_partner]);
    }
}
