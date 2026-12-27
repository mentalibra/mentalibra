//! What an approved device gets, sealed so that nobody else can open it.

use mentalibra_core::{
    area_codec::AreaCodec,
    device_log::{DeviceAccess, DeviceState, RemovalDecisions},
    device_log_codec::DeviceLogCodec,
    device_log_rules::DeviceLogRules,
    disputed_removals::DisputedRemovals,
    household::{AreaDocument, DeviceId, MemberId},
    household_document_mapper::HouseholdDocumentMapper,
};
use mentalibra_store::{
    encryptor::Encryptor,
    key_matcher::KeyMatcher,
    key_wrapper::KeyWrapper,
    keys::{AreaKey, DeviceSecrets, EncryptedArea, JoinApproval, KeyedArea, SealedJoinApproval},
    message_signer::MessageSigner,
};

use crate::{
    pending_join_approval::ApprovedDevice,
    session::{KnownDevices, OpenHousehold},
};

/// The approval was meant for another device, or it was altered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unreadable;

/// Seals the areas a new device may read, together with their keys, and opens
/// them there.
#[derive(Debug)]
pub struct JoinApprovalEnvelope;

impl JoinApprovalEnvelope {
    /// Another device of the same member gets the family area and, if it is
    /// open, the private one, somebody new only the family area. Whose it is
    /// follows from the device log alone. The background area is not needed:
    /// the new device derives its keys and gets the content with a sync.
    pub fn seal(open: OpenHousehold, device: &DeviceAccess, known: &KnownDevices) -> JoinApproval {
        let family = open.keyring.family_key.area_id;
        let private = open.keyring.personal_key_wrapped.area_id;
        let own_member = find_member(known, open.keyring.device_id);
        let is_own = own_member.is_some() && find_member(known, device.device_id) == own_member;
        let mut shared = open.documents;
        shared.retain(|area| area.area_id == family || (is_own && area.area_id == private));
        let (keys, areas) = KeyMatcher::match_keys_to_areas(shared, &open.area_keys)
            .into_iter()
            .map(|mut area| {
                let bytes = AreaCodec::encode_area(&mut area.document);
                (
                    KeyWrapper::wrap_for_device(&area.key, &device.public_keys.sealing),
                    Encryptor::encrypt_area(&area.key, &bytes),
                )
            })
            .unzip();
        JoinApproval::Approved(SealedJoinApproval {
            keys,
            areas,
            device_log: DeviceLogCodec::encode_log(&known.log),
            decisions: DeviceLogCodec::encode_decisions(&known.decisions),
        })
    }

    /// A device recovered with the sheet gets exactly the family area that
    /// was saved with its entry, and nothing else.
    pub fn seal_family(
        family: &KeyedArea,
        device: &DeviceAccess,
        known: &KnownDevices,
    ) -> JoinApproval {
        let mut document = family.document.clone();
        let bytes = AreaCodec::encode_area(&mut document);
        JoinApproval::Approved(SealedJoinApproval {
            keys: vec![KeyWrapper::wrap_for_device(
                &family.key,
                &device.public_keys.sealing,
            )],
            areas: vec![Encryptor::encrypt_area(&family.key, &bytes)],
            device_log: DeviceLogCodec::encode_log(&known.log),
            decisions: DeviceLogCodec::encode_decisions(&known.decisions),
        })
    }

    /// Opens what [`JoinApprovalEnvelope::seal`] sealed for this device. The
    /// device log has to say that this device belongs to the household, with
    /// its own keys. Its entry carries what this device agreed to.
    pub fn open(
        sealed: &SealedJoinApproval,
        device_secrets: DeviceSecrets,
    ) -> Result<ApprovedDevice, Unreadable> {
        let mut keys = sealed
            .keys
            .iter()
            .map(|wrapped| KeyWrapper::unwrap_with_device(wrapped, &device_secrets.sealing))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| Unreadable)?;
        let documents = sealed
            .areas
            .iter()
            .map(|area| open_area(area, &keys))
            .collect::<Option<Vec<_>>>()
            .ok_or(Unreadable)?;
        if documents.len() != keys.len() {
            return Err(Unreadable);
        }
        let family = HouseholdDocumentMapper::find_family_area(&documents).ok_or(Unreadable)?;
        let position = keys
            .iter()
            .position(|key| key.area_id == family)
            .ok_or(Unreadable)?;
        let family_key = keys.swap_remove(position);
        // At most the private area is left. Anything more was not sealed by
        // `seal` and is refused rather than passed over.
        if keys.len() > 1 {
            return Err(Unreadable);
        }
        let known_devices = read_known_devices(sealed).ok_or(Unreadable)?;
        let public_keys = device_secrets.public_keys();
        let mut devices = known_devices.access.devices.iter();
        let own = devices
            .find(|device| device.public_keys == public_keys && device.state == DeviceState::Active)
            .ok_or(Unreadable)?;
        let personal_key = keys.pop();
        if let Some(key) = &personal_key {
            // Otherwise it could be the family key, which everybody has.
            if key.area_id == family || key.secret.expose() == family_key.secret.expose() {
                return Err(Unreadable);
            }
            let mut private = documents.iter().filter(|area| area.area_id == key.area_id);
            let owner = private
                .next()
                .and_then(HouseholdDocumentMapper::find_private_owner);
            if owner != Some(own.member_id) {
                return Err(Unreadable);
            }
        }
        Ok(ApprovedDevice {
            member_id: own.member_id,
            device_id: own.device_id,
            device_secrets,
            family_key,
            personal_key,
            documents,
            known_devices,
        })
    }
}

/// The person a device belongs to, while nothing is held against the device.
fn find_member(known: &KnownDevices, device_id: DeviceId) -> Option<MemberId> {
    let mut devices = known.access.devices.iter();
    devices
        .find(|device| device.device_id == device_id && device.state == DeviceState::Active)
        .map(|device| device.member_id)
}

/// Checks the whole log again. Answers count only where the log itself shows
/// a dispute.
fn read_known_devices(sealed: &SealedJoinApproval) -> Option<KnownDevices> {
    let (household_anchor, entries) = DeviceLogCodec::decode_log(&sealed.device_log)?;
    let log = MessageSigner::verify_log(household_anchor, entries).ok()?;
    let given = DeviceLogCodec::decode_decisions(&sealed.decisions)?;
    let undecided = DeviceLogRules::decide_access(&log, &RemovalDecisions::default());
    let decisions = DisputedRemovals::take_over(&given, &undecided);
    let access = DeviceLogRules::decide_access(&log, &decisions);
    Some(KnownDevices {
        log,
        decisions,
        access,
        is_saved: true,
    })
}

/// The document, if its key fits and it is the area it claims to be.
fn open_area(area: &EncryptedArea, keys: &[AreaKey]) -> Option<AreaDocument> {
    let key = keys.iter().find(|key| key.area_id == area.area_id)?;
    let bytes = Encryptor::decrypt_area(key, area).ok()?;
    let document = AreaCodec::decode_area(&bytes).ok()?;
    (document.area_id == area.area_id).then_some(document)
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        device_log::{DeviceLog, EntryId, Ownership},
        device_log_merge::DeviceLogMerge,
        household::{Area, AreaId, Timestamp},
        log_identifiers::LogIdentifiers,
    };
    use mentalibra_store::secret_provider::SecretProvider;

    use super::*;
    use crate::{session::Session, setup_interactors::test_data::*};

    fn founded() -> Session {
        let session = Session::default();
        TestDevice::new()
            .launch_app(&session)
            .create_household(&draft(), PIN)
            .unwrap();
        session
    }

    fn seal(session: &Session, log: DeviceLog, new: &DeviceSecrets) -> SealedJoinApproval {
        seal_with(session, log, RemovalDecisions::default(), new)
    }

    fn seal_with(
        session: &Session,
        log: DeviceLog,
        decisions: RemovalDecisions,
        new: &DeviceSecrets,
    ) -> SealedJoinApproval {
        let access = DeviceLogRules::decide_access(&log, &decisions);
        let known = KnownDevices {
            log,
            decisions,
            access,
            is_saved: true,
        };
        let device = DeviceAccess {
            device_id: id_of(new),
            public_keys: new.public_keys(),
            // Whatever it claims: the log decides.
            ..device_access(1, MemberId::from_bytes([1; 16]), "Tablet")
        };
        let open = session.read_open_household();
        let JoinApproval::Approved(sealed) = JoinApprovalEnvelope::seal(open, &device, &known)
        else {
            panic!("rejected");
        };
        sealed
    }

    #[test]
    fn only_a_device_of_the_same_person_gets_the_private_area() {
        let session = founded();
        let phone = session.read_locked_keyring().device_secrets;
        let log = session.read_known_devices().log;
        let new = SecretProvider::draw_device_secrets();
        let count = |log| seal(&session, log, &new).areas.len();
        let own = add_to_log(&log, &phone, &new, Ownership::OwnDevice);
        assert_eq!(count(own.clone()), 2);
        assert_eq!(
            count(add_to_log(&log, &phone, &new, Ownership::NewPerson)),
            1
        );
        assert_eq!(count(log), 1, "not in the log");
        assert_eq!(
            count(remove_from_log(&own, &phone, &[id_of(&new)])),
            1,
            "removed"
        );
    }

    #[test]
    fn nobody_shares_the_private_area_while_this_device_is_missing_in_the_log() {
        let session = founded();
        let other = founded();
        let new = SecretProvider::draw_device_secrets();
        let foreign_log = other.read_known_devices().log;
        assert_eq!(seal(&session, foreign_log, &new).areas.len(), 1);
    }

    #[test]
    fn a_new_device_must_be_active_in_the_log_with_its_own_keys() {
        let session = founded();
        let phone = session.read_locked_keyring().device_secrets;
        let log = session.read_known_devices().log;
        let new = SecretProvider::draw_device_secrets();
        let own = add_to_log(&log, &phone, &new, Ownership::NewPerson);
        let open = |log| JoinApprovalEnvelope::open(&seal(&session, log, &new), new.clone());

        let approved = open(own.clone()).unwrap();
        assert_eq!(approved.device_id, id_of(&new));
        let endpoint = new.public_keys().endpoint;
        assert_eq!(approved.member_id, LogIdentifiers::member_id(&endpoint));
        assert_eq!(approved.known_devices.log, own);
        assert!(open(log.clone()).is_err(), "not in the log");
        assert!(
            open(remove_from_log(&own, &phone, &[id_of(&new)])).is_err(),
            "removed"
        );
        let mut other_sealing_key = new.clone();
        other_sealing_key.sealing = SecretProvider::draw_device_secrets().sealing;
        let altered = add_to_log(&log, &phone, &other_sealing_key, Ownership::NewPerson);
        assert!(open(altered).is_err(), "another sealing key");
    }

    /// What a changed app on the device that approves could send.
    #[test]
    fn only_the_private_area_of_this_person_comes_along() {
        let session = founded();
        let phone = session.read_locked_keyring().device_secrets;
        let log = session.read_known_devices().log;
        let new = SecretProvider::draw_device_secrets();
        let own = add_to_log(&log, &phone, &new, Ownership::OwnDevice);
        let good = seal(&session, own.clone(), &new);
        let opened = JoinApprovalEnvelope::open(&good, new.clone()).unwrap();
        let private = session.read_locked_keyring().personal_key_wrapped.area_id;
        assert_eq!(opened.personal_key.unwrap().area_id, private);

        let family = || session.read_open_household().into_family_area();
        let is_accepted = |areas: [KeyedArea; 2]| {
            let mut sealed = good.clone();
            (sealed.keys, sealed.areas) = areas
                .into_iter()
                .map(|mut area| {
                    let bytes = AreaCodec::encode_area(&mut area.document);
                    let key = KeyWrapper::wrap_for_device(&area.key, &new.public_keys().sealing);
                    (key, Encryptor::encrypt_area(&area.key, &bytes))
                })
                .unzip();
            JoinApprovalEnvelope::open(&sealed, new.clone()).is_ok()
        };
        let with_second = |document: AreaDocument| {
            let mut key = SecretProvider::draw_personal_key();
            key.area_id = document.area_id;
            is_accepted([family(), KeyedArea { document, key }])
        };
        let area_id = AreaId::from_bytes([9; 16]);
        let private_of = |member_id| {
            let area = Area { area_id, member_id };
            HouseholdDocumentMapper::write_private_document(&area, Timestamp { unix_millis: 0 })
        };
        assert!(with_second(private_of(opened.member_id)));
        assert!(!with_second(private_of(MemberId::from_bytes([1; 16]))));
        let background = HouseholdDocumentMapper::write_background_document(area_id);
        assert!(!with_second(background));
        // Then everybody in the household would know the personal key.
        let KeyedArea { key, .. } = family();
        let disguised = Area {
            area_id: key.area_id,
            member_id: opened.member_id,
        };
        let now = Timestamp { unix_millis: 0 };
        let document = HouseholdDocumentMapper::write_private_document(&disguised, now);
        assert!(!is_accepted([KeyedArea { document, key }, family()]));

        let own_area = private_of(opened.member_id);
        let mut key = family().key;
        key.area_id = area_id;
        let same_secret = KeyedArea {
            document: own_area,
            key,
        };
        assert!(!is_accepted([family(), same_secret]));

        let mut incomplete = good.clone();
        incomplete.areas.pop();
        assert!(JoinApprovalEnvelope::open(&incomplete, new.clone()).is_err());
        let mut twice = good;
        twice.areas.push(twice.areas[0].clone());
        assert!(JoinApprovalEnvelope::open(&twice, new).is_err());
    }

    #[test]
    fn answers_are_taken_over_only_about_disputes_in_the_log() {
        let session = founded();
        let phone = session.read_locked_keyring().device_secrets;
        let [robin, sam, new] = [(); 3].map(|()| SecretProvider::draw_device_secrets());
        let log = session.read_known_devices().log;
        let log = add_to_log(&log, &phone, &robin, Ownership::NewPerson);
        let log = add_to_log(&log, &phone, &sam, Ownership::NewPerson);
        // Both remove each other without knowing.
        let one = remove_from_log(&log, &robin, &[id_of(&sam)]);
        let two = remove_from_log(&log, &sam, &[id_of(&robin)]);
        let log = DeviceLogMerge::add(one, two.entries.into_values());
        let log = add_to_log(&log, &phone, &new, Ownership::NewPerson);
        let access = DeviceLogRules::decide_access(&log, &RemovalDecisions::default());
        assert_eq!(access.disputed.len(), 2);

        let answered = RemovalDecisions {
            decisions: access
                .disputed
                .iter()
                .map(|disputed| (disputed.entry_id, true))
                .collect(),
        };
        let mut given = answered.clone();
        given.decisions.insert(EntryId([7; 32]), true);
        let sealed = seal_with(&session, log.clone(), given, &new);
        let approved = JoinApprovalEnvelope::open(&sealed, new).unwrap();
        assert_eq!(approved.known_devices.decisions, answered);
        let access = DeviceLogRules::decide_access(&log, &answered);
        assert_eq!(approved.known_devices.access, access);
    }
}
