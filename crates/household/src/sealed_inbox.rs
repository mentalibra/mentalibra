//! What private calendars bring while the private area is closed.

use std::collections::BTreeSet;

use mentalibra_core::{
    household::AreaDocument,
    inbox::{InboxContent, OpenedEntry, OpenedInbox, SealedEntry},
    inbox_codec::InboxCodec,
    inbox_document_mapper::InboxDocumentMapper,
    inbox_rules::InboxRules,
};
use mentalibra_store::{
    background_key_deriver::BackgroundKeyDeriver,
    encryptor::Encryptor,
    keys::{BackgroundKeys, KeyedArea},
    save_error::SaveError,
};

use crate::{area_changes::AreaChanges, session::OpenHousehold};

/// Keeps contents in the background area, sealed. Every own device can add
/// some, only one with the open private area can read them.
#[derive(Debug, Clone)]
pub struct SealedInbox {
    area_changes: AreaChanges,
}

impl SealedInbox {
    pub const fn new(area_changes: AreaChanges) -> Self {
        Self { area_changes }
    }

    /// Replaces what waited for the same files. Also works while the app is
    /// locked. Returns whether they are kept: without the background area
    /// there is no place for them.
    pub fn add(&self, contents: &[InboxContent]) -> Result<bool, SaveError> {
        self.area_changes.save_quietly(|open| {
            // From the keyring, never from a document: another device could
            // put its own key there and read along.
            let keys = open.keyring.background.clone()?;
            let KeyedArea { document, key } = open.into_background_area()?;
            let document = Self::write(document, &keys, contents);
            Some(vec![KeyedArea { document, key }])
        })
    }

    /// The same for a background area that is being changed right now.
    pub fn write(
        background: AreaDocument,
        keys: &BackgroundKeys,
        contents: &[InboxContent],
    ) -> AreaDocument {
        let plaintexts = contents.iter().map(InboxCodec::encode_content);
        let entries: Vec<_> = plaintexts
            .map(|plaintext| Encryptor::seal_for_inbox(keys, &plaintext))
            .collect();
        InboxDocumentMapper::write(background, &entries)
    }

    /// Everything that waits. `None` unless the private area is open.
    ///
    /// That an entry opens does not mean that it may be taken over: it has to
    /// belong to a calendar that is private. The private area may have been
    /// locked by the time this returns.
    pub fn open(open: OpenHousehold) -> Option<OpenedInbox> {
        let personal_key_id = open.keyring.personal_key_wrapped.area_id;
        let mut keys = open.area_keys.iter();
        let personal_key = keys.find(|key| key.area_id == personal_key_id)?;
        let secret = BackgroundKeyDeriver::derive_inbox_secret(personal_key);
        let area = open.into_background_area()?;
        let area_id = area.key.area_id;
        let mut entries = Vec::new();
        let mut damaged = BTreeSet::new();
        for entry in InboxDocumentMapper::list(&area.document) {
            let opened = entry.sealed.and_then(|sealed| {
                let plaintext = Encryptor::open_from_inbox(&secret, area_id, &sealed)?;
                let content = InboxCodec::decode_content(&plaintext)?;
                Some(OpenedEntry { content, sealed })
            });
            match opened {
                Some(opened) => entries.push(opened),
                None => {
                    damaged.insert(entry.entry_id);
                }
            }
        }
        Some(OpenedInbox {
            entries,
            damaged_entry_ids: damaged.into_iter().collect(),
        })
    }

    /// Only call it with what is saved in the private area already. If
    /// anything else waits for the same file by now, all of it stays.
    pub fn remove(&self, taken_over: &[SealedEntry]) -> Result<(), SaveError> {
        if taken_over.is_empty() {
            return Ok(());
        }
        self.area_changes.save_quietly(|open| {
            let KeyedArea { document, key } = open.into_background_area()?;
            let waiting = InboxDocumentMapper::list(&document);
            let finished = InboxRules::select_finished(&waiting, taken_over);
            let document = InboxDocumentMapper::remove(document, finished);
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
            source: EventSource::Feed(FeedId::from_bytes([1; 16])),
            href: format!("/{id}.ics"),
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

    fn id_of(content: &InboxContent) -> InboxEntryId {
        InboxCodec::encode_content(content).entry_id
    }

    /// In the order of the inbox.
    fn sorted(mut contents: Vec<InboxContent>) -> Vec<InboxContent> {
        contents.sort_by_key(id_of);
        contents
    }

    fn contents_of(inbox: OpenedInbox) -> Vec<InboxContent> {
        assert_eq!(inbox.damaged_entry_ids, []);
        inbox
            .entries
            .into_iter()
            .map(|entry| entry.content)
            .collect()
    }

    fn sealed_in(inbox: OpenedInbox) -> Vec<SealedEntry> {
        inbox
            .entries
            .into_iter()
            .map(|entry| entry.sealed)
            .collect()
    }

    fn inbox(home: &TestHome) -> SealedInbox {
        SealedInbox::new(home.changes())
    }

    /// Nothing unless the private area is open.
    fn open(home: &TestHome) -> OpenedInbox {
        let open = home.session.read_syncable_household();
        open.and_then(SealedInbox::open).unwrap_or_default()
    }

    fn phone() -> TestHome {
        TestHome::founded(loopback_peers(1).remove(0))
    }

    fn background(home: &TestHome) -> KeyedArea {
        let keys = home.session.read_locked_keyring().background.unwrap();
        home.open_area(keys.area_key.area_id)
    }

    fn waiting(home: &TestHome) -> Vec<SealedEntry> {
        let waiting = InboxDocumentMapper::list(&background(home).document);
        waiting
            .into_iter()
            .filter_map(|entry| entry.sealed)
            .collect()
    }

    /// What a device that got hold of the area could do to an entry.
    fn alter(home: &TestHome, id: InboxEntryId, change: impl FnOnce(&mut SealedEntry)) {
        let mut area = background(home);
        let mut entries = waiting(home).into_iter();
        let mut entry = entries.find(|entry| entry.entry_id == id).unwrap();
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
        assert_eq!(open(&home), OpenedInbox::default());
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
        assert_eq!(contents_of(open(&home)), sorted(contents.to_vec()));
        home.session.forget_private_area();
        assert_eq!(open(&home), OpenedInbox::default());
    }

    #[test]
    fn nothing_is_kept_without_a_household() {
        let home = TestHome::new(loopback_peers(1).remove(0));
        assert!(!inbox(&home).add(&[content(1, "v1")]).unwrap());
        assert_eq!(open(&home), OpenedInbox::default());
    }

    #[test]
    fn only_what_was_taken_over_is_removed() {
        let home = phone();
        let inbox = inbox(&home);
        inbox.add(&[content(1, "v1"), content(2, "v1")]).unwrap();
        let taken_over = sealed_in(open(&home));
        // Fetched again in the meantime.
        inbox.add(&[content(2, "v2")]).unwrap();
        inbox.remove(&[]).unwrap();
        assert_eq!(waiting(&home).len(), 2);
        inbox.remove(&taken_over).unwrap();
        assert_eq!(contents_of(open(&home)), [content(2, "v2")]);

        // Also after a restart.
        let mut app = home.device.launch_app(&home.session);
        app.start();
        app.unlock_app(PIN).unwrap();
        assert_eq!(contents_of(open(&home)), [content(2, "v2")]);
    }

    /// The first fetch could not read everything.
    #[test]
    fn the_same_version_fetched_again_is_not_removed_with_the_first_one() {
        let home = phone();
        let inbox = inbox(&home);
        let mut incomplete = content(1, "v1");
        incomplete.is_complete = false;
        inbox.add(&[incomplete]).unwrap();
        let taken_over = sealed_in(open(&home));
        inbox.add(&[content(1, "v1")]).unwrap();
        inbox.remove(&taken_over).unwrap();
        assert_eq!(contents_of(open(&home)), [content(1, "v1")]);
    }

    #[test]
    fn what_is_no_entry_at_all_is_reported_too() {
        let home = phone();
        let inbox = inbox(&home);
        inbox.add(&[content(1, "v1")]).unwrap();
        let mut area = background(&home);
        let id = id_of(&content(2, "v1"));
        let document = &mut area.document.document;
        document
            .put(ROOT, format!("inbox:{id}:sealed"), vec![1, 2])
            .unwrap();
        home.changes().commit(area).unwrap();
        let opened = open(&home);
        assert_eq!(opened.entries.len(), 1);
        assert_eq!(opened.damaged_entry_ids, [id]);
        inbox.remove(&sealed_in(opened)).unwrap();
        assert_eq!(open(&home).damaged_entry_ids, [id]);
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
            alter(&home, id_of(&contents[0]), damage);
            let opened = open(&home);
            assert_eq!(opened.damaged_entry_ids, [id_of(&contents[0])]);
            assert_eq!(opened.entries.len(), 1);
            assert_eq!(opened.entries[0].content, contents[1]);
            inbox.remove(&sealed_in(opened)).unwrap();
            assert_eq!(waiting(&home).len(), 1);

            // The next fetch heals it.
            inbox.add(&contents[..1]).unwrap();
            assert_eq!(contents_of(open(&home)), contents[..1]);
        }
    }

    /// Moves an entry with everything in it to another file.
    #[test]
    fn an_entry_cannot_be_passed_off_as_another_one() {
        let home = phone();
        let inbox = inbox(&home);
        inbox.add(&[content(1, "v1")]).unwrap();
        let other_id = id_of(&content(2, "v1"));
        alter(&home, id_of(&content(1, "v1")), |entry| {
            entry.entry_id = other_id;
        });
        let opened = open(&home);
        assert_eq!(opened.entries.len(), 1);
        assert_eq!(opened.entries[0].content, content(1, "v1"));
        assert_eq!(opened.damaged_entry_ids, [other_id]);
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
        assert_eq!(contents_of(open(&home)), [content(1, "v1")]);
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
        let is_there = || open(&laptop).entries.len() == 2;
        phone.sync_until(|| is_there() && robin.has_note("milk").0);
        assert_eq!(contents_of(open(&laptop)), sorted(contents.to_vec()));

        // One device takes over what the other one replaces.
        let taken_over = sealed_in(open(&laptop));
        inbox(&laptop).remove(&taken_over).unwrap();
        inbox(&phone).add(&[content(2, "v2")]).unwrap();
        let new = [content(2, "v2")];
        let has_new = |home| contents_of(open(home)) == new;
        phone.sync_until(|| has_new(&phone) && has_new(&laptop));

        let area_id = background(&phone).key.area_id;
        assert!(!robin.session.is_area_held(area_id));
        let open = robin.session.read_open_household();
        for area in &open.documents {
            assert_eq!(InboxDocumentMapper::list(area), []);
        }
    }
}
