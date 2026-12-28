//! What private calendars bring while the private area is closed.

use std::collections::BTreeSet;

use mentalibra_core::{
    inbox::{InboxContent, OpenedInbox},
    inbox_codec::InboxCodec,
    inbox_document_mapper::InboxDocumentMapper,
};
use mentalibra_store::{
    background_key_deriver::BackgroundKeyDeriver, encryptor::Encryptor, keys::KeyedArea,
    save_error::SaveError,
};

use crate::{area_changes::AreaChanges, session::Session};

/// Keeps contents in the background area, sealed. Every own device can add
/// some, only one with the open private area can read them.
#[derive(Debug, Clone)]
pub struct SealedInbox {
    session: Session,
    area_changes: AreaChanges,
}

impl SealedInbox {
    pub const fn new(session: Session, area_changes: AreaChanges) -> Self {
        Self {
            session,
            area_changes,
        }
    }

    /// Replaces what waited for the same files. Also works while the app is
    /// locked. Returns whether they are kept: without the background area
    /// there is no place for them.
    pub fn add(&self, contents: &[InboxContent]) -> Result<bool, SaveError> {
        self.area_changes.save_quietly(|open| {
            // From the keyring, never from a document: another device could
            // put its own key there and read along.
            let keys = open.keyring.background.clone()?;
            let area = open.into_area(keys.area_key.area_id)?;
            let plaintexts = contents.iter().map(InboxCodec::encode_content);
            let entries: Vec<_> = plaintexts
                .map(|plaintext| Encryptor::seal_for_inbox(&keys, &plaintext))
                .collect();
            Some(vec![KeyedArea {
                document: InboxDocumentMapper::write(area.document, &entries),
                key: area.key,
            }])
        })
    }

    /// Everything that waits. Nothing unless the private area is open.
    ///
    /// That an entry opens does not mean that it may be taken over: it has to
    /// belong to a calendar that is private.
    pub fn open(&self) -> OpenedInbox {
        self.read_all().unwrap_or_default()
    }

    fn read_all(&self) -> Option<OpenedInbox> {
        let open = self.session.read_syncable_household()?;
        let area_id = open.keyring.background.as_ref()?.area_key.area_id;
        let personal_key_id = open.keyring.personal_key_wrapped.area_id;
        let mut keys = open.area_keys.iter();
        let personal_key = keys.find(|key| key.area_id == personal_key_id)?;
        let secret = BackgroundKeyDeriver::derive_inbox_secret(personal_key);
        let area = open.into_area(area_id)?;
        let mut contents = Vec::new();
        let mut damaged = BTreeSet::new();
        for entry in InboxDocumentMapper::list(&area.document) {
            let plaintext = Encryptor::open_from_inbox(&secret, area_id, &entry);
            match plaintext.and_then(|plaintext| InboxCodec::decode_content(&plaintext)) {
                Some(content) => contents.push(content),
                None => {
                    damaged.insert(entry.entry_id);
                }
            }
        }
        Some(OpenedInbox {
            contents,
            damaged_entry_ids: damaged.into_iter().collect(),
        })
    }

    /// Only call it with what is saved in the private area already. If a file
    /// has another version waiting by now, or a damaged one, that stays.
    pub fn remove(&self, taken_over: &[InboxContent]) -> Result<(), SaveError> {
        if taken_over.is_empty() {
            return Ok(());
        }
        self.area_changes.save_quietly(|open| {
            let area_id = open.keyring.background.as_ref()?.area_key.area_id;
            let KeyedArea { document, key } = open.into_area(area_id)?;
            let document = InboxDocumentMapper::remove(document, taken_over);
            Some(vec![KeyedArea { document, key }])
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use automerge::{ROOT, transaction::Transactable};
    use jiff::civil::date;
    use mentalibra_core::{
        event::{EventContent, EventSource, EventTime},
        feed::ImportedEvent,
        household::{EventId, FeedId, InboxEntryId},
        inbox::{ObjectState, SealedEntry},
    };
    use mentalibra_store::keys::{InboxSecret, Secret};
    use mentalibra_sync::sync_peer_provider::test_data::loopback_peers;

    use super::*;
    use crate::{
        household_invitation_rules::HouseholdInvitationPurpose,
        setup_interactors::test_data::PIN,
        sync_interactors::test_data::{TestHome, robin},
    };

    const TITLE: &str = "Made-up appointment";

    fn content(id: u8, version: &str) -> InboxContent {
        let day = date(2026, 12, 28);
        InboxContent {
            entry_id: InboxEntryId::from_bytes([id; 16]),
            source: EventSource::Feed(FeedId::from_bytes([1; 16])),
            href: "/made-up.ics".into(),
            state: ObjectState::Present(version.into()),
            events: vec![ImportedEvent {
                event_id: EventId::from_bytes([id; 16]),
                content: EventContent {
                    title: TITLE.into(),
                    place: None,
                    time: EventTime::AllDay {
                        first_day: day,
                        last_day: day,
                    },
                    recurrence: None,
                    excluded_days: BTreeSet::new(),
                },
            }],
            is_complete: true,
        }
    }

    fn opened(contents: &[InboxContent]) -> OpenedInbox {
        OpenedInbox {
            contents: contents.to_vec(),
            damaged_entry_ids: Vec::new(),
        }
    }

    fn inbox(home: &TestHome) -> SealedInbox {
        SealedInbox::new(home.session.clone(), home.changes())
    }

    fn phone() -> TestHome {
        TestHome::founded(loopback_peers(1).remove(0))
    }

    fn background(home: &TestHome) -> KeyedArea {
        let keys = home.session.read_locked_keyring().background.unwrap();
        home.open_area(keys.area_key.area_id)
    }

    fn waiting(home: &TestHome) -> Vec<SealedEntry> {
        InboxDocumentMapper::list(&background(home).document)
    }

    /// What a device that got hold of the area could do to the first entry.
    fn alter(home: &TestHome, change: impl FnOnce(&mut SealedEntry)) {
        let mut area = background(home);
        let mut entry = waiting(home).remove(0);
        change(&mut entry);
        area.document = InboxDocumentMapper::write(area.document, &[entry]);
        home.changes().commit(area).unwrap();
    }

    /// Everything saved on the device, still encrypted, and what a locked app
    /// can decrypt of it.
    fn assert_nothing_is_readable(home: &TestHome) {
        let mut folders = vec![home.device.folder.path().to_owned()];
        let mut files = Vec::new();
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    files.push(fs::read(path).unwrap());
                }
            }
        }
        assert!(files.len() > 2);
        files.push(background(home).document.document.save());
        for sealed in waiting(home) {
            files.push(sealed.ciphertext);
        }
        let is_in = |file: &Vec<u8>| {
            let mut parts = file.windows(TITLE.len());
            parts.any(|part| part == TITLE.as_bytes())
        };
        assert!(!files.iter().any(is_in));
    }

    #[test]
    fn a_locked_device_adds_what_only_the_open_private_area_reads() {
        let home = phone();
        let inbox = inbox(&home);
        let mut app = home.device.launch_app(&home.session);
        app.start();
        assert!(!home.session.is_open());
        let contents = [content(1, "v1"), content(2, "v1")];
        assert!(inbox.add(&contents).unwrap());
        assert_eq!(waiting(&home).len(), 2);
        assert_eq!(inbox.open(), OpenedInbox::default());
        assert_nothing_is_readable(&home);

        // No secret that the locked device has opens an entry.
        let keyring = home.session.read_locked_keyring();
        let area_key = keyring.background.unwrap().area_key;
        let derived = [&keyring.family_key, &area_key].map(|key| {
            let InboxSecret(secret) = BackgroundKeyDeriver::derive_inbox_secret(key);
            secret
        });
        let own = [
            keyring.device_secrets.sealing,
            keyring.device_secrets.endpoint,
            keyring.family_key.secret,
            area_key.secret,
        ];
        for secret in derived.into_iter().chain(own) {
            let secret = InboxSecret(secret);
            for entry in waiting(&home) {
                let opened = Encryptor::open_from_inbox(&secret, area_key.area_id, &entry);
                assert_eq!(opened, None);
            }
        }

        app.unlock_app(PIN).unwrap();
        assert_eq!(inbox.open(), opened(&contents));
        home.session.forget_private_area();
        assert_eq!(inbox.open(), OpenedInbox::default());
    }

    #[test]
    fn nothing_is_kept_without_a_household() {
        let home = TestHome::new(loopback_peers(1).remove(0));
        assert!(!inbox(&home).add(&[content(1, "v1")]).unwrap());
        assert_eq!(inbox(&home).open(), OpenedInbox::default());
    }

    #[test]
    fn only_what_was_taken_over_is_removed() {
        let home = phone();
        let inbox = inbox(&home);
        inbox.add(&[content(1, "v1"), content(2, "v1")]).unwrap();
        let taken_over = inbox.open().contents;
        // Fetched again in the meantime.
        inbox.add(&[content(2, "v2")]).unwrap();
        inbox.remove(&[]).unwrap();
        assert_eq!(waiting(&home).len(), 2);
        inbox.remove(&taken_over).unwrap();
        assert_eq!(inbox.open(), opened(&[content(2, "v2")]));

        // Also after a restart.
        let mut app = home.device.launch_app(&home.session);
        app.start();
        app.unlock_app(PIN).unwrap();
        assert_eq!(inbox.open(), opened(&[content(2, "v2")]));
    }

    #[test]
    fn a_damaged_entry_is_reported_and_stays_and_the_others_arrive() {
        let foreign = BackgroundKeyDeriver::derive(&background(&phone()).key);
        let foreign =
            Encryptor::seal_for_inbox(&foreign, &InboxCodec::encode_content(&content(1, "v1")));
        let damages: [&dyn Fn(&mut SealedEntry); 5] = [
            &|entry| entry.ciphertext[0] ^= 1,
            &|entry| entry.ciphertext.truncate(30),
            &|entry| *entry = foreign.clone(),
            &|entry| entry.state = ObjectState::Gone,
            &|entry| entry.source = EventSource::Feed(FeedId::from_bytes([9; 16])),
        ];
        for damage in damages {
            let home = phone();
            let inbox = inbox(&home);
            let contents = [content(1, "v1"), content(2, "v1")];
            inbox.add(&contents).unwrap();
            alter(&home, damage);
            let expected = OpenedInbox {
                contents: vec![content(2, "v1")],
                damaged_entry_ids: vec![content(1, "v1").entry_id],
            };
            assert_eq!(inbox.open(), expected);
            inbox.remove(&expected.contents).unwrap();
            assert_eq!(waiting(&home).len(), 1);

            // The next fetch heals it.
            inbox.add(&contents[..1]).unwrap();
            assert_eq!(inbox.open(), opened(&contents[..1]));
        }
    }

    /// Moves an entry with everything in it to another file.
    #[test]
    fn an_entry_cannot_be_passed_off_as_another_one() {
        let home = phone();
        let inbox = inbox(&home);
        inbox.add(&[content(1, "v1")]).unwrap();
        let other_id = content(2, "v1").entry_id;
        alter(&home, |entry| entry.entry_id = other_id);
        let expected = OpenedInbox {
            contents: vec![content(1, "v1")],
            damaged_entry_ids: vec![other_id],
        };
        assert_eq!(inbox.open(), expected);
    }

    /// Robin writes a key of their own wherever this app might look for one.
    #[test]
    fn a_key_in_a_document_is_never_used_for_sealing() {
        let home = phone();
        let thief = BackgroundKeyDeriver::derive(&background(&home).key);
        let thief_secret = BackgroundKeyDeriver::derive_inbox_secret(&background(&home).key);
        for mut area in [home.open_areas().0, background(&home)] {
            let document = &mut area.document.document;
            for key in ["inbox_public_key", "background_keys", "inbox:key"] {
                let public_key = thief.inbox_public_key.to_vec();
                document.put(ROOT, key, public_key).unwrap();
            }
            home.changes().commit(area).unwrap();
        }
        let inbox = inbox(&home);
        inbox.add(&[content(1, "v1")]).unwrap();
        assert_eq!(inbox.open(), opened(&[content(1, "v1")]));
        let area_id = background(&home).key.area_id;
        for entry in waiting(&home) {
            for secret in [&thief_secret, &InboxSecret(Secret::new([0; 32]))] {
                let opened = Encryptor::open_from_inbox(secret, area_id, &entry);
                assert_eq!(opened, None);
            }
        }
    }

    #[test]
    fn entries_reach_the_own_devices_and_nobody_else() {
        let mut peers = loopback_peers(3).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let own = HouseholdInvitationPurpose::OwnDevice;
        let laptop = phone.invite(peers.next().unwrap(), own);
        let robin = phone.invite(peers.next().unwrap(), robin());
        for home in [&phone, &laptop, &robin] {
            home.sync.start_answering();
        }
        let contents = [content(1, "v1"), content(2, "v1")];
        inbox(&phone).add(&contents).unwrap();
        phone.note_for_family("milk");
        phone.sync_until(|| inbox(&laptop).open() == opened(&contents) && robin.has_note("milk").0);

        // One device takes over what the other one replaces.
        inbox(&laptop).remove(&contents).unwrap();
        inbox(&phone).add(&[content(2, "v2")]).unwrap();
        let new = opened(&[content(2, "v2")]);
        phone.sync_until(|| {
            [&phone, &laptop]
                .iter()
                .all(|home| inbox(home).open() == new)
        });

        let area_id = background(&phone).key.area_id;
        assert!(!robin.session.is_area_held(area_id));
        let open = robin.session.read_open_household();
        for area in &open.documents {
            assert_eq!(InboxDocumentMapper::list(area), []);
        }
    }
}
