//! What an approved device gets, sealed so that nobody else can open it.

use mentalibra_core::{
    area_codec::AreaCodec,
    device_log::{DeviceState, RemovalDecisions},
    device_log_codec::DeviceLogCodec,
    device_log_rules::DeviceLogRules,
    disputed_removals::DisputedRemovals,
    household::{AreaDocument, Device, DeviceId, MemberId},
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
    /// Another device of the same member gets every open area, somebody new
    /// only the family area. Whose it is follows from the device log alone.
    pub fn seal(open: OpenHousehold, device: &Device, known: &KnownDevices) -> JoinApproval {
        let family = open.keyring.family_key.area_id;
        let own_member = find_member(known, open.keyring.device_id);
        let mut shared = open.documents;
        if own_member.is_none() || find_member(known, device.device_id) != own_member {
            shared.retain(|area| area.area_id == family);
        }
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
    pub fn seal_family(family: &KeyedArea, device: &Device, known: &KnownDevices) -> JoinApproval {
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
        Ok(ApprovedDevice {
            member_id: own.member_id,
            device_id: own.device_id,
            device_secrets,
            family_key,
            personal_key: keys.pop(),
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
        device_log::{DeviceLog, EntryId, JoinOffer, LogChange, Ownership},
        device_log_merge::DeviceLogMerge,
        household::Timestamp,
        log_identifiers::LogIdentifiers,
    };
    use mentalibra_store::secret_provider::SecretProvider;

    use super::*;
    use crate::{
        log_entry_factory::LogEntryFactory,
        session::Session,
        setup_interactors::test_data::{PIN, TestDevice, draft},
    };

    const NOW: Timestamp = Timestamp { unix_millis: 9 };

    fn founded() -> Session {
        let session = Session::default();
        TestDevice::new()
            .launch_app(&session)
            .create_household(&draft(), PIN)
            .unwrap();
        session
    }

    fn id_of(secrets: &DeviceSecrets) -> DeviceId {
        LogIdentifiers::device_id(&secrets.public_keys().endpoint)
    }

    /// The log after `author` wrote the change, knowing all of `log`.
    fn write(log: &DeviceLog, author: &DeviceSecrets, change: LogChange) -> DeviceLog {
        let endpoint = author.public_keys().endpoint;
        let entries = LogEntryFactory::create(log, vec![change], endpoint, NOW);
        let signed = entries
            .iter()
            .map(|entry| MessageSigner::sign_entry(entry, &author.endpoint).unwrap());
        DeviceLogMerge::add(log.clone(), signed)
    }

    fn add(
        log: &DeviceLog,
        author: &DeviceSecrets,
        new: &DeviceSecrets,
        ownership: Ownership,
    ) -> DeviceLog {
        let offer = JoinOffer {
            household_anchor: log.household_anchor,
            added_by: author.public_keys().endpoint,
            ownership,
        };
        let consent = MessageSigner::sign_consent(&offer, new);
        let change =
            LogEntryFactory::create_addition("Tablet", new.public_keys(), ownership, consent);
        write(log, author, change)
    }

    fn remove(log: &DeviceLog, author: &DeviceSecrets, target: &DeviceSecrets) -> DeviceLog {
        let changes = LogEntryFactory::create_removal(&[id_of(target)]);
        write(log, author, changes[0].clone())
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
        let device = Device {
            device_id: id_of(new),
            // Whatever the family area claims: the log decides.
            member_id: MemberId::from_bytes([1; 16]),
            name: "Tablet".into(),
            public_keys: new.public_keys(),
            removal: None,
            joined_with_sheet: None,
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
        let own = add(&log, &phone, &new, Ownership::OwnDevice);
        assert_eq!(count(own.clone()), 2);
        assert_eq!(count(add(&log, &phone, &new, Ownership::NewPerson)), 1);
        assert_eq!(count(log), 1, "not in the log");
        assert_eq!(count(remove(&own, &phone, &new)), 1, "removed");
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
        let own = add(&log, &phone, &new, Ownership::NewPerson);
        let open = |log| JoinApprovalEnvelope::open(&seal(&session, log, &new), new.clone());

        let approved = open(own.clone()).unwrap();
        assert_eq!(approved.device_id, id_of(&new));
        let endpoint = new.public_keys().endpoint;
        assert_eq!(approved.member_id, LogIdentifiers::member_id(&endpoint));
        assert_eq!(approved.known_devices.log, own);
        assert!(open(log.clone()).is_err(), "not in the log");
        assert!(open(remove(&own, &phone, &new)).is_err(), "removed");
        let mut other_sealing_key = new.clone();
        other_sealing_key.sealing = SecretProvider::draw_device_secrets().sealing;
        let altered = add(&log, &phone, &other_sealing_key, Ownership::NewPerson);
        assert!(open(altered).is_err(), "another sealing key");
    }

    #[test]
    fn answers_are_taken_over_only_about_disputes_in_the_log() {
        let session = founded();
        let phone = session.read_locked_keyring().device_secrets;
        let [robin, sam, new] = [(); 3].map(|()| SecretProvider::draw_device_secrets());
        let log = session.read_known_devices().log;
        let log = add(&log, &phone, &robin, Ownership::NewPerson);
        let log = add(&log, &phone, &sam, Ownership::NewPerson);
        // Both remove each other without knowing.
        let one = remove(&log, &robin, &sam);
        let two = remove(&log, &sam, &robin);
        let log = DeviceLogMerge::add(one, two.entries.into_values());
        let log = add(&log, &phone, &new, Ownership::NewPerson);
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
