//! A backup, sealed so that only the sheets on paper open it.

use mentalibra_core::{
    area_codec::AreaCodec,
    device_log::{EntryId, SignedEntry},
    device_log_codec::DeviceLogCodec,
    household::RecoveryCode,
};

use crate::{
    backup::{
        BackupAuthor, BackupContent, BackupPartKind, FamilyBackup, OpenProblem, OpenedFamily,
        OpenedPrivate, SealedBackup, SealedPart, SealedPersonalKey, SignedPart,
    },
    backup_codec::BackupCodec,
    backup_part_rules::BackupPartRules,
    encryptor::Encryptor,
    key_wrapper::KeyWrapper,
    message_signer::MessageSigner,
    secret_provider::SecretProvider,
};

/// A household writes a few entries a year. With many more, reading them would
/// keep a phone busy for a long time. Tests do not wait for that many.
const MAX_LOG_ENTRIES: usize = if cfg!(test) { 20 } else { 5000 };

/// Why nothing was sealed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SealProblem {
    /// The public key of the sheet would protect nothing.
    UnusableSheet,
    /// The content fails a check that [`BackupEnvelope::open`] makes, too.
    WouldNotOpen,
}

/// Seals what a backup holds and opens it again.
#[derive(Debug)]
pub struct BackupEnvelope;

impl BackupEnvelope {
    /// Needs only the public part of the sheet, never its code. Checks
    /// everything first that can be checked without the code: better no backup
    /// now than one that does not open later.
    pub fn seal(content: &BackupContent) -> Result<SealedBackup, SealProblem> {
        let own_key = content.device_secrets.public_keys().endpoint;
        DeviceLogCodec::decode_log(&content.family.device_log)
            .and_then(|(anchor, entries)| find_author(&content.family, anchor, entries))
            .filter(|author| author.device.public_keys.endpoint == own_key)
            .and_then(|author| read_content(&content.family, author))
            .ok_or(SealProblem::WouldNotOpen)?;
        seal_unchecked(content)
    }

    /// Opens the family part. Beyond the code of the sheet, the file has to
    /// come from a device of the household to which the sheet belongs. What
    /// takes long to read comes last, once all of that is certain.
    pub fn open(part: &SealedPart, code: &RecoveryCode) -> Result<OpenedFamily, OpenProblem> {
        let signed = decrypt_part(part, BackupPartKind::Family, code)?;
        read_family(&signed, code).ok_or(OpenProblem::Damaged)
    }

    /// Opens the private part. `family` comes from the same file: its checks say
    /// that the device belonged to the household, and to whom.
    pub fn open_private(
        part: &SealedPart,
        code: &RecoveryCode,
        family: &OpenedFamily,
    ) -> Result<OpenedPrivate, OpenProblem> {
        let signed = decrypt_part(part, BackupPartKind::Private, code)?;
        read_private(&signed, code, family).ok_or(OpenProblem::Damaged)
    }
}

fn seal_unchecked(content: &BackupContent) -> Result<SealedBackup, SealProblem> {
    let secret = &content.device_secrets.endpoint;
    let seal_part = |kind, bytes, sheet| {
        let signed = MessageSigner::sign_part(kind, bytes, secret);
        let key = SecretProvider::draw_backup_key();
        let header =
            KeyWrapper::wrap_backup_key(&key, kind, sheet).ok_or(SealProblem::UnusableSheet)?;
        let bytes = BackupCodec::encode_signed(&signed);
        Ok(Encryptor::encrypt_part(&key, header, &bytes))
    };
    let mut family = BackupCodec::encode_family(&content.family);
    let family = std::mem::take(&mut *family);
    let private = content.private.as_ref().map(|private| {
        let bytes = BackupCodec::encode_private(private);
        seal_part(BackupPartKind::Private, bytes, &private.personal_key.sheet)
    });
    Ok(SealedBackup {
        family: seal_part(BackupPartKind::Family, family, &content.sheet)?,
        private: private.transpose()?,
    })
}

fn decrypt_part(
    part: &SealedPart,
    kind: BackupPartKind,
    code: &RecoveryCode,
) -> Result<SignedPart, OpenProblem> {
    if part.header.kind != kind {
        return Err(OpenProblem::Damaged);
    }
    let key =
        KeyWrapper::unwrap_backup_key(code, &part.header).map_err(|_| OpenProblem::OtherSheet)?;
    Encryptor::decrypt_part(&key, part)
        .and_then(|bytes| BackupCodec::decode_signed(&bytes))
        .ok_or(OpenProblem::Damaged)
}

fn read_private(
    signed: &SignedPart,
    code: &RecoveryCode,
    family: &OpenedFamily,
) -> Option<OpenedPrivate> {
    let endpoint = &family.saved_by.device.public_keys.endpoint;
    if !MessageSigner::verify_part(BackupPartKind::Private, signed, endpoint) {
        return None;
    }
    let private = BackupCodec::decode_private(&signed.bytes)?;
    let SealedPersonalKey { sheet, wrapped_key } = &private.personal_key;
    let key = KeyWrapper::unwrap_with_recovery_code(code, sheet, wrapped_key).ok()?;
    let bytes = Encryptor::decrypt_area(&key, &private.area).ok()?;
    let document = AreaCodec::decode_area(&bytes).ok()?;
    let document = BackupPartRules::check_private(&private, family, document)?;
    Some(OpenedPrivate {
        member_id: private.member_id,
        document,
    })
}

fn read_family(signed: &SignedPart, code: &RecoveryCode) -> Option<OpenedFamily> {
    let family = BackupCodec::decode_family(&signed.bytes)?;
    let (household_anchor, entries) = DeviceLogCodec::decode_log(&family.device_log)?;
    if KeyWrapper::seal_household(code, household_anchor) != family.household_seal {
        return None;
    }
    let saved_by = find_author(&family, household_anchor, entries)?;
    let endpoint = &saved_by.device.public_keys.endpoint;
    MessageSigner::verify_part(BackupPartKind::Family, signed, endpoint)
        .then(|| read_content(&family, saved_by))?
}

fn find_author(
    family: &FamilyBackup,
    household_anchor: EntryId,
    entries: Vec<SignedEntry>,
) -> Option<BackupAuthor> {
    if entries.len() > MAX_LOG_ENTRIES {
        return None;
    }
    let log = MessageSigner::verify_log(household_anchor, entries).ok()?;
    let decisions = DeviceLogCodec::decode_decisions(&family.decisions)?;
    BackupPartRules::find_author(family, &log, &decisions)
}

fn read_content(family: &FamilyBackup, saved_by: BackupAuthor) -> Option<OpenedFamily> {
    let document = AreaCodec::decode_area(&family.content).ok()?;
    let document = BackupPartRules::check_family(family, document)?;
    Some(OpenedFamily {
        backup_id: family.backup_id,
        saved_at: family.saved_at,
        saved_by,
        document,
    })
}

#[cfg(test)]
pub(crate) mod test_data {
    use mentalibra_core::{
        device_log::{DeviceLog, LogChange, LogEntry, LogSheet, RemovalDecisions},
        household::{AreaDocument, CodeLine, Timestamp},
    };

    use super::*;
    use crate::{
        backup::{BackupId, PrivateBackup},
        household_store::test_data::founding_documents,
        keys::NewHouseholdKeys,
    };

    pub fn recovery_code() -> RecoveryCode {
        let digits = SecretProvider::draw_recovery_digits();
        RecoveryCode {
            lines: vec![CodeLine {
                line_number: 1,
                digits: digits.iter().map(ToString::to_string).collect(),
            }],
        }
    }

    /// A household right after it was founded.
    pub struct TestHousehold {
        pub keys: NewHouseholdKeys,
        pub log: DeviceLog,
        pub documents: Vec<AreaDocument>,
        pub code: RecoveryCode,
        pub sheet: LogSheet,
    }

    pub const BACKUP_ID: BackupId = BackupId([7; 16]);

    /// The private area, with a sheet that has this code.
    pub fn private_backup(household: &TestHousehold, code: &RecoveryCode) -> PrivateBackup {
        let mut area = household.documents[1].clone();
        let sheet = KeyWrapper::create_sheet(code);
        let key = &household.keys.personal_key;
        PrivateBackup {
            backup_id: BACKUP_ID,
            member_id: household.keys.ids.member_id,
            personal_key: SealedPersonalKey {
                sheet,
                wrapped_key: KeyWrapper::wrap_for_recovery_sheet(key, &sheet).unwrap(),
            },
            area: Encryptor::encrypt_area(key, &AreaCodec::encode_area(&mut area)),
        }
    }

    impl TestHousehold {
        pub fn new() -> Self {
            let keys = SecretProvider::draw_new_household_keys();
            let founding = LogEntry {
                household_anchor: None,
                author: keys.ids.device_public_keys.endpoint,
                parents: Vec::new(),
                affects_access: true,
                change: LogChange::Founded {
                    device_name: "Test phone".into(),
                    public_keys: keys.ids.device_public_keys,
                    nonce: keys.founding_nonce,
                },
                written_at: Timestamp { unix_millis: 1 },
            };
            let founding =
                MessageSigner::sign_entry(&founding, &keys.device_secrets.endpoint).unwrap();
            let code = recovery_code();
            Self {
                log: MessageSigner::verify_log(founding.entry_id, vec![founding.signed]).unwrap(),
                documents: founding_documents(&keys),
                sheet: KeyWrapper::create_sheet(&code),
                code,
                keys,
            }
        }

        /// What the device of the household puts into a backup.
        pub fn content(&self) -> BackupContent {
            let mut family = self.documents[0].clone();
            let anchor = self.log.household_anchor;
            BackupContent {
                sheet: self.sheet,
                family: FamilyBackup {
                    backup_id: BACKUP_ID,
                    saved_at: Timestamp { unix_millis: 5 },
                    device_id: self.keys.ids.device_id,
                    member_id: self.keys.ids.member_id,
                    area_id: family.area_id,
                    content: AreaCodec::encode_area(&mut family),
                    device_log: DeviceLogCodec::encode_log(&self.log),
                    decisions: DeviceLogCodec::encode_decisions(&RemovalDecisions::default()),
                    household_seal: KeyWrapper::seal_household(&self.code, anchor),
                },
                private: None,
                device_secrets: self.keys.device_secrets.clone(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        device_log::{JoinOffer, LogChange, LogEntry, Ownership, RemovalDecisions},
        device_log_merge::DeviceLogMerge,
        household::{Area, AreaDocument, AreaId, DeviceId, MemberId, Timestamp},
        household_document_mapper::HouseholdDocumentMapper,
        log_identifiers::LogIdentifiers,
    };

    use super::{test_data::*, *};
    use crate::{
        backup::{BackupId, PrivateBackup},
        keys::{AreaKey, DeviceSecrets},
    };

    fn seal_and_open(
        household: &TestHousehold,
        change: impl FnOnce(&mut BackupContent),
    ) -> Result<OpenedFamily, OpenProblem> {
        let mut content = household.content();
        change(&mut content);
        let sealed = seal_unchecked(&content).unwrap();
        let opened = BackupEnvelope::open(&sealed.family, &household.code);
        // Whatever does not open is not sealed either. Only the code tells a
        // wrong seal of the household.
        let expected = opened
            .as_ref()
            .map(drop)
            .map_err(|_| SealProblem::WouldNotOpen);
        assert_eq!(BackupEnvelope::seal(&content).map(drop), expected);
        opened
    }

    /// The next entry of the log, by the device that founded the household.
    fn write(household: &mut TestHousehold, change: LogChange) {
        let anchor = household.log.household_anchor;
        let entry = LogEntry {
            household_anchor: Some(anchor),
            author: household.keys.ids.device_public_keys.endpoint,
            parents: vec![last_entry(household)],
            affects_access: true,
            change,
            written_at: Timestamp { unix_millis: 2 },
        };
        let secret = &household.keys.device_secrets.endpoint;
        let written = MessageSigner::sign_entry(&entry, secret).unwrap().signed;
        let entries = household.log.entries.values();
        let mut entries: Vec<_> = entries.map(|entry| entry.signed.clone()).collect();
        entries.push(written);
        household.log = MessageSigner::verify_log(anchor, entries).unwrap();
    }

    fn last_entry(household: &TestHousehold) -> EntryId {
        let entries = || household.log.entries.values();
        let is_last = |id| !entries().any(|entry| entry.entry.parents.contains(&id));
        entries()
            .map(|entry| entry.entry_id)
            .find(|id| is_last(*id))
            .unwrap()
    }

    /// Lets in the first device of somebody new.
    fn add_device(household: &mut TestHousehold) -> DeviceSecrets {
        let secrets = SecretProvider::draw_device_secrets();
        let offer = JoinOffer {
            household_anchor: household.log.household_anchor,
            added_by: household.keys.ids.device_public_keys.endpoint,
            ownership: Ownership::NewPerson,
        };
        let change = LogChange::DeviceAdded {
            device_name: "Tablet".into(),
            public_keys: secrets.public_keys(),
            ownership: offer.ownership,
            consent: MessageSigner::sign_consent(&offer, &secrets),
        };
        write(household, change);
        secrets
    }

    /// Whose device made the backup.
    fn save_as(content: &mut BackupContent, secrets: &DeviceSecrets) {
        let endpoint = secrets.public_keys().endpoint;
        content.family.device_id = LogIdentifiers::device_id(&endpoint);
        content.family.member_id = LogIdentifiers::member_id(&endpoint);
        content.device_secrets = secrets.clone();
    }

    #[test]
    fn the_sheet_opens_what_was_sealed_without_its_code() {
        let mut household = TestHousehold::new();
        let tablet = add_device(&mut household);
        let mut content = household.content();
        save_as(&mut content, &tablet);
        let sealed = BackupEnvelope::seal(&content).unwrap();
        assert_eq!(sealed.private, None);
        let opened = BackupEnvelope::open(&sealed.family, &household.code).unwrap();
        assert_eq!(opened.backup_id, content.family.backup_id);
        assert_eq!(opened.saved_at, content.family.saved_at);
        assert_eq!(opened.saved_by.device.device_id, content.family.device_id);
        assert_eq!(opened.saved_by.device.name, "Tablet");
        assert_eq!(
            HouseholdDocumentMapper::read_household(&[opened.document]),
            HouseholdDocumentMapper::read_household(&household.documents)
        );
        let other = BackupEnvelope::open(&sealed.family, &recovery_code());
        assert_eq!(other.unwrap_err(), OpenProblem::OtherSheet);
    }

    #[test]
    fn a_file_tells_nothing_about_the_household() {
        let household = TestHousehold::new();
        let content = household.content();
        let bytes = BackupCodec::encode(&BackupEnvelope::seal(&content).unwrap()).unwrap();
        let ids = &household.keys.ids;
        let hidden: [&[u8]; 6] = [
            b"Sample household",
            &ids.device_id.to_bytes(),
            &ids.member_id.to_bytes(),
            &ids.family_area_id.to_bytes(),
            &household.log.household_anchor.0,
            // Whoever had this could make files for the sheet.
            &household.sheet.sealing_public_key,
        ];
        for hidden in hidden {
            assert!(!bytes.windows(hidden.len()).any(|part| part == hidden));
        }
    }

    #[test]
    fn every_change_to_the_file_is_noticed() {
        let household = TestHousehold::new();
        let sealed = BackupEnvelope::seal(&household.content()).unwrap();
        let bytes = BackupCodec::encode(&sealed).unwrap();
        let header = bytes.len() - sealed.family.ciphertext.len();
        // Everything readable, and a sample of the rest.
        let places = (0..header).chain((header..bytes.len()).step_by(97));
        for place in places.chain([bytes.len() - 2, bytes.len() - 1]) {
            let mut altered = bytes.clone();
            altered[place] ^= 1;
            let opened = BackupCodec::decode(&altered)
                .ok()
                .and_then(|backup| BackupEnvelope::open(&backup.family, &household.code).ok());
            assert!(opened.is_none(), "{place}");
        }
    }

    #[test]
    fn a_part_is_never_taken_for_another_one() {
        let household = TestHousehold::new();
        let content = household.content();
        let kind = BackupPartKind::Private;
        let bytes = BackupCodec::encode_family(&content.family);
        let secret = &content.device_secrets.endpoint;
        let signed = MessageSigner::sign_part(kind, bytes.to_vec(), secret);
        let key = SecretProvider::draw_backup_key();
        let sealed = |kind| {
            let header = KeyWrapper::wrap_backup_key(&key, kind, &household.sheet).unwrap();
            Encryptor::encrypt_part(&key, header, &BackupCodec::encode_signed(&signed))
        };
        for part in [sealed(kind), sealed(BackupPartKind::Family)] {
            let opened = BackupEnvelope::open(&part, &household.code);
            assert_eq!(opened.unwrap_err(), OpenProblem::Damaged);
        }
        let mut renamed = sealed(kind);
        renamed.header.kind = BackupPartKind::Family;
        let opened = BackupEnvelope::open(&renamed, &household.code);
        assert_eq!(opened.unwrap_err(), OpenProblem::OtherSheet);
    }

    /// Whoever once belonged to the household knows the public part of the
    /// sheet, but not its code.
    #[test]
    fn an_invented_household_is_refused() {
        let household = TestHousehold::new();
        let invented = TestHousehold::new();
        let mut content = invented.content();
        content.sheet = household.sheet;
        let anchor = household.log.household_anchor;
        let seals = [
            content.family.household_seal,
            KeyWrapper::seal_household(&household.code, anchor),
        ];
        for seal in seals {
            content.family.household_seal = seal;
            let sealed = BackupEnvelope::seal(&content).unwrap();
            let opened = BackupEnvelope::open(&sealed.family, &household.code);
            assert_eq!(opened.unwrap_err(), OpenProblem::Damaged);
        }
    }

    #[test]
    fn only_a_device_of_the_household_makes_backups() {
        let mut household = TestHousehold::new();
        let stranger = SecretProvider::draw_device_secrets();
        let opened = seal_and_open(&household, |content| save_as(content, &stranger));
        assert_eq!(opened.unwrap_err(), OpenProblem::Damaged, "unknown");
        let opened = seal_and_open(&household, |content| content.device_secrets = stranger);
        assert_eq!(opened.unwrap_err(), OpenProblem::Damaged, "signature");

        let tablet = add_device(&mut household);
        seal_and_open(&household, |content| save_as(content, &tablet)).unwrap();
        let removal = LogChange::DevicesRemoved {
            device_ids: vec![LogIdentifiers::device_id(&tablet.public_keys().endpoint)],
        };
        write(&mut household, removal);
        let opened = seal_and_open(&household, |content| save_as(content, &tablet));
        assert_eq!(opened.unwrap_err(), OpenProblem::Damaged, "removed");
    }

    /// Two devices removed each other, and the file itself says who was right.
    #[test]
    fn an_author_who_vouches_for_itself_is_marked() {
        let mut household = TestHousehold::new();
        let tablet = add_device(&mut household);
        assert!(
            !seal_and_open(&household, |_| {})
                .unwrap()
                .saved_by
                .is_disputed
        );
        let anchor = household.log.household_anchor;
        let last = last_entry(&household);
        let phone = household.keys.device_secrets.clone();
        let removal = |author: &DeviceSecrets, target: &DeviceSecrets| {
            let target = target.public_keys().endpoint;
            let entry = LogEntry {
                household_anchor: Some(anchor),
                author: author.public_keys().endpoint,
                parents: vec![last],
                affects_access: true,
                change: LogChange::DevicesRemoved {
                    device_ids: vec![LogIdentifiers::device_id(&target)],
                },
                written_at: Timestamp { unix_millis: 3 },
            };
            MessageSigner::sign_entry(&entry, &author.endpoint).unwrap()
        };
        let by_phone = removal(&phone, &tablet);
        let by_tablet = removal(&tablet, &phone);
        let decisions = RemovalDecisions {
            decisions: [(by_phone.entry_id, false), (by_tablet.entry_id, true)].into(),
        };
        household.log = DeviceLogMerge::add(household.log, vec![by_phone, by_tablet]);
        let opened = seal_and_open(&household, |content| save_as(content, &tablet));
        assert_eq!(opened.unwrap_err(), OpenProblem::Damaged, "undecided");
        let opened = seal_and_open(&household, |content| {
            save_as(content, &tablet);
            content.family.decisions = DeviceLogCodec::encode_decisions(&decisions);
        });
        assert!(opened.unwrap().saved_by.is_disputed);
    }

    type Change = Box<dyn Fn(&mut FamilyBackup)>;

    #[test]
    fn what_does_not_belong_together_is_damaged() {
        let household = TestHousehold::new();
        let member_id = household.keys.ids.member_id;
        let empty = household.documents[0].clone();
        let mut empty = HouseholdDocumentMapper::remove_member(empty, member_id);
        let empty = AreaCodec::encode_area(&mut empty);
        let private = AreaCodec::encode_area(&mut household.documents[1].clone());
        let private_id = household.documents[1].area_id;
        let changes: [(&str, Change); 8] = [
            (
                "member",
                Box::new(|f| f.member_id = MemberId::from_bytes([1; 16])),
            ),
            (
                "device",
                Box::new(|f| f.device_id = DeviceId::from_bytes([1; 16])),
            ),
            (
                "area",
                Box::new(|f| f.area_id = AreaId::from_bytes([1; 16])),
            ),
            ("content", Box::new(|f| f.content = vec![1; 9])),
            ("nobody", Box::new(move |f| f.content = empty.clone())),
            (
                "private",
                Box::new(move |f| {
                    f.content = private.clone();
                    f.area_id = private_id;
                }),
            ),
            ("log", Box::new(|f| f.device_log.truncate(40))),
            ("answers", Box::new(|f| f.decisions = vec![9; 3])),
        ];
        for (name, change) in changes {
            let opened = seal_and_open(&household, |content| change(&mut content.family));
            assert_eq!(opened.unwrap_err(), OpenProblem::Damaged, "{name}");
        }
    }

    #[test]
    fn a_log_without_an_end_is_not_read() {
        let mut household = TestHousehold::new();
        let anchor = household.log.household_anchor;
        let author = household.keys.ids.device_public_keys.endpoint;
        let secret = &household.keys.device_secrets.endpoint;
        let mut entries = vec![household.log.entries[&anchor].signed.clone()];
        let mut last = anchor;
        let mut write = |entries: &mut Vec<_>| {
            let entry = LogEntry {
                household_anchor: Some(anchor),
                author,
                parents: vec![last],
                affects_access: true,
                change: LogChange::SheetReplaced(household.sheet),
                written_at: Timestamp { unix_millis: 2 },
            };
            let entry = MessageSigner::sign_entry(&entry, secret).unwrap();
            last = entry.entry_id;
            entries.push(entry.signed);
        };
        while entries.len() < MAX_LOG_ENTRIES {
            write(&mut entries);
        }
        household.log = MessageSigner::verify_log(anchor, entries.clone()).unwrap();
        seal_and_open(&household, |_| {}).unwrap();
        write(&mut entries);
        household.log = MessageSigner::verify_log(anchor, entries).unwrap();
        let opened = seal_and_open(&household, |_| {});
        assert_eq!(opened.unwrap_err(), OpenProblem::Damaged);
    }

    #[test]
    fn a_sheet_that_protects_nothing_is_refused() {
        let mut content = TestHousehold::new().content();
        content.sheet.sealing_public_key = [0; 32];
        assert_eq!(
            BackupEnvelope::seal(&content),
            Err(SealProblem::UnusableSheet)
        );
    }

    fn open_private(
        household: &TestHousehold,
        code: &RecoveryCode,
        private: PrivateBackup,
    ) -> Result<OpenedPrivate, OpenProblem> {
        let mut content = household.content();
        content.private = Some(private);
        let sealed = BackupEnvelope::seal(&content).unwrap();
        let family = BackupEnvelope::open(&sealed.family, &household.code).unwrap();
        BackupEnvelope::open_private(&sealed.private.unwrap(), code, &family)
    }

    #[test]
    fn the_personal_sheet_opens_the_private_part() {
        let (household, code) = (TestHousehold::new(), recovery_code());
        let private = private_backup(&household, &code);
        let opened = open_private(&household, &code, private).unwrap();
        assert_eq!(opened.member_id, household.keys.ids.member_id);
        assert_eq!(opened.document.area_id, household.documents[1].area_id);
        let owner = HouseholdDocumentMapper::find_private_owner(&opened.document);
        assert_eq!(owner, Some(opened.member_id));
    }

    #[test]
    fn neither_sheet_opens_the_part_of_the_other() {
        let (household, code) = (TestHousehold::new(), recovery_code());
        let mut content = household.content();
        content.private = Some(private_backup(&household, &code));
        let sealed = BackupEnvelope::seal(&content).unwrap();
        let family = BackupEnvelope::open(&sealed.family, &household.code).unwrap();
        let private = sealed.private.unwrap();
        let open_private = |part: &SealedPart, code| {
            BackupEnvelope::open_private(part, code, &family).unwrap_err()
        };
        assert_eq!(
            open_private(&private, &household.code),
            OpenProblem::OtherSheet
        );
        let opened = BackupEnvelope::open(&sealed.family, &code);
        assert_eq!(opened.unwrap_err(), OpenProblem::OtherSheet);
        // Somebody exchanged the parts.
        assert_eq!(
            open_private(&sealed.family, &household.code),
            OpenProblem::Damaged
        );
        let opened = BackupEnvelope::open(&private, &code);
        assert_eq!(opened.unwrap_err(), OpenProblem::Damaged);
        let mut renamed = private;
        renamed.header.kind = BackupPartKind::Family;
        let opened = BackupEnvelope::open(&renamed, &code);
        assert_eq!(opened.unwrap_err(), OpenProblem::OtherSheet);
    }

    /// The tablet of another person belongs to the household, too.
    #[test]
    fn only_the_device_of_the_family_part_makes_the_private_part() {
        let (mut household, code) = (TestHousehold::new(), recovery_code());
        let tablet = add_device(&mut household);
        let mut content = household.content();
        content.private = Some(private_backup(&household, &code));
        let by_phone = BackupEnvelope::seal(&content).unwrap();
        save_as(&mut content, &tablet);
        let by_tablet = BackupEnvelope::seal(&content).unwrap();
        let family = BackupEnvelope::open(&by_phone.family, &household.code).unwrap();
        let open =
            |part: Option<SealedPart>| BackupEnvelope::open_private(&part.unwrap(), &code, &family);
        assert_eq!(
            open(by_tablet.private).unwrap_err(),
            OpenProblem::Damaged,
            "another device"
        );
        open(by_phone.private).unwrap();
    }

    type PrivateChange = Box<dyn Fn(&mut PrivateBackup)>;

    #[test]
    fn a_private_part_that_does_not_belong_together_is_damaged() {
        let (household, code) = (TestHousehold::new(), recovery_code());
        let own_key = household.keys.personal_key.clone();
        let key = own_key.clone();
        let encrypt = move |document: &AreaDocument| {
            let bytes = AreaCodec::encode_area(&mut document.clone());
            Encryptor::encrypt_area(&key, &bytes)
        };
        let family = encrypt(&household.documents[0]);
        let foreign = encrypt(&TestHousehold::new().documents[1]);
        // An area that calls itself `inside` in a file that says `outside`.
        let personal_key = household.keys.personal_key.clone();
        let member_id = household.keys.ids.member_id;
        let rename = move |outside, inside| -> PrivateChange {
            let area = Area {
                area_id: inside,
                member_id,
            };
            let now = Timestamp { unix_millis: 1 };
            let mut document = HouseholdDocumentMapper::write_private_document(&area, now);
            let key = AreaKey {
                area_id: outside,
                ..personal_key.clone()
            };
            let area = Encryptor::encrypt_area(&key, &AreaCodec::encode_area(&mut document));
            Box::new(move |p| {
                let wrapped = KeyWrapper::wrap_for_recovery_sheet(&key, &p.personal_key.sheet);
                p.personal_key.wrapped_key = wrapped.unwrap();
                p.area = area.clone();
            })
        };
        let new_id = AreaId::from_bytes([9; 16]);
        let family_id = household.documents[0].area_id;
        let mut consistent = private_backup(&household, &code);
        rename(new_id, new_id)(&mut consistent);
        open_private(&household, &code, consistent).unwrap();
        let other_key = SecretProvider::draw_personal_key();
        let rewrapped = private_backup(&household, &recovery_code()).personal_key;
        let changes: [(&str, PrivateChange); 10] = [
            (
                "another file",
                Box::new(|p| p.backup_id = BackupId([8; 16])),
            ),
            (
                "member",
                Box::new(|p| p.member_id = MemberId::from_bytes([1; 16])),
            ),
            ("family area", Box::new(move |p| p.area = family.clone())),
            ("foreign area", Box::new(move |p| p.area = foreign.clone())),
            ("two names", rename(new_id, AreaId::from_bytes([8; 16]))),
            ("in place of the family area", rename(family_id, family_id)),
            (
                "content",
                Box::new(move |p| p.area = Encryptor::encrypt_area(&own_key, &[1; 9])),
            ),
            (
                "other key",
                Box::new(move |p| {
                    let sheet = &p.personal_key.sheet;
                    let wrapped = KeyWrapper::wrap_for_recovery_sheet(&other_key, sheet);
                    p.personal_key.wrapped_key = wrapped.unwrap();
                }),
            ),
            (
                "key for another sheet",
                Box::new(move |p| p.personal_key.wrapped_key = rewrapped.wrapped_key.clone()),
            ),
            ("version", Box::new(|p| p.area.key_version += 1)),
        ];
        for (name, change) in changes {
            let mut private = private_backup(&household, &code);
            change(&mut private);
            let opened = open_private(&household, &code, private);
            assert_eq!(opened.unwrap_err(), OpenProblem::Damaged, "{name}");
        }
    }

    #[test]
    fn every_change_to_the_private_part_is_noticed() {
        let (household, code) = (TestHousehold::new(), recovery_code());
        let mut content = household.content();
        content.private = Some(private_backup(&household, &code));
        let sealed = BackupEnvelope::seal(&content).unwrap();
        let family = BackupEnvelope::open(&sealed.family, &household.code).unwrap();
        let start = BackupCodec::encode(&sealed).unwrap().len();
        let private = sealed.private.as_ref().unwrap();
        let header = BackupCodec::encode_header(&private.header).len();
        let start = start - header - private.nonce.len() - 2 - private.ciphertext.len();
        let bytes = BackupCodec::encode(&sealed).unwrap();
        let encrypted = start + header + private.nonce.len();
        let places = (start..encrypted).chain((encrypted..bytes.len()).step_by(41));
        for place in places {
            let mut altered = bytes.clone();
            altered[place] ^= 1;
            let opened = BackupCodec::decode(&altered)
                .ok()
                .and_then(|backup| backup.private)
                .and_then(|part| BackupEnvelope::open_private(&part, &code, &family).ok());
            assert!(opened.is_none(), "{place}");
        }
    }

    #[test]
    fn a_file_tells_nothing_about_the_private_area() {
        let (household, code) = (TestHousehold::new(), recovery_code());
        let mut content = household.content();
        let private = private_backup(&household, &code);
        let sheet = private.personal_key.sheet;
        let area_id = private.area.area_id.to_bytes();
        content.private = Some(private);
        let bytes = BackupCodec::encode(&BackupEnvelope::seal(&content).unwrap()).unwrap();
        let hidden: [&[u8]; 3] = [&area_id, &sheet.sealing_public_key, &sheet.proof_public_key];
        for hidden in hidden {
            assert!(!bytes.windows(hidden.len()).any(|part| part == hidden));
        }
    }
}
