//! Encrypts whole files: area documents and the keyring.

use mentalibra_core::{
    household::{AreaId, InboxEntryId, StoreProblem},
    inbox::{InboxPlaintext, SealedEntry},
};
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroizing;

use crate::{
    aead,
    backup::{BackupKey, PartHeader, SealedPart},
    backup_codec::BackupCodec,
    key_wrapper::derive_wrapping_key,
    keys::{AreaKey, BackgroundKeys, EncryptedArea, InboxSecret, MasterKey, ProtectedBlob},
    secret_provider::draw_bytes,
};

/// Version of both file layouts.
const FORMAT: u8 = 1;

const KEYRING_CONTEXT: &[u8] = b"mentalibra keyring 1";
const AREA_CONTEXT: &[u8] = b"mentalibra area 1";
const PART_CONTEXT: &[u8] = b"mentalibra backup part 1";
/// Raise the number if the content or its meaning changes in a way older apps
/// would get wrong. They report the entry as unreadable then.
const INBOX_CONTEXT: &[u8] = b"mentalibra inbox entry 1";

/// Encrypts and decrypts bytes.
#[derive(Debug)]
pub struct Encryptor;

impl Encryptor {
    /// Encrypts bytes for this device only.
    pub fn seal_bytes(bytes: &[u8], master_key: &MasterKey) -> ProtectedBlob {
        let header = keyring_header(FORMAT);
        let (nonce, ciphertext) = aead::seal(&master_key.0, &header, bytes);
        ProtectedBlob {
            format: FORMAT,
            nonce,
            ciphertext,
        }
    }

    /// Opens what [`Encryptor::seal_bytes`] encrypted.
    pub fn open_sealed_bytes(
        blob: &ProtectedBlob,
        master_key: &MasterKey,
    ) -> Result<Zeroizing<Vec<u8>>, StoreProblem> {
        let header = keyring_header(blob.format);
        aead::open(&master_key.0, &header, &blob.nonce, &blob.ciphertext)
            .ok_or(StoreProblem::KeyringDamaged)
    }

    /// Encrypts an area document and binds it to its area and key version.
    pub fn encrypt_area(key: &AreaKey, bytes: &[u8]) -> EncryptedArea {
        let header = area_header(FORMAT, key.area_id, key.version);
        let (nonce, ciphertext) = aead::seal(&key.secret, &header, bytes);
        EncryptedArea {
            format: FORMAT,
            area_id: key.area_id,
            key_version: key.version,
            nonce,
            ciphertext,
        }
    }

    /// Opens what [`Encryptor::encrypt_area`] encrypted.
    pub fn decrypt_area(
        key: &AreaKey,
        area: &EncryptedArea,
    ) -> Result<Zeroizing<Vec<u8>>, StoreProblem> {
        // A newer app wrote it. That must not look like damage.
        if area.format > FORMAT {
            return Err(StoreProblem::UnknownFormat);
        }
        let header = area_header(area.format, area.area_id, area.key_version);
        aead::open(&key.secret, &header, &area.nonce, &area.ciphertext)
            .ok_or(StoreProblem::AreaDamaged(key.area_id))
    }

    /// Encrypts one part of a backup and binds it to its header.
    pub fn encrypt_part(key: &BackupKey, header: PartHeader, bytes: &[u8]) -> SealedPart {
        let (nonce, ciphertext) = aead::seal(&key.0, &part_header(&header), bytes);
        SealedPart {
            header,
            nonce,
            ciphertext,
        }
    }

    /// Opens what [`Encryptor::encrypt_part`] encrypted. `None` if anything
    /// in it was altered.
    pub fn decrypt_part(key: &BackupKey, part: &SealedPart) -> Option<Zeroizing<Vec<u8>>> {
        let header = part_header(&part.header);
        aead::open(&key.0, &header, &part.nonce, &part.ciphertext)
    }

    /// Encrypts a content so that only the open private area can read it, not
    /// even this device while it is locked. Binds it to its place.
    ///
    /// Everybody who knows the public key can do this: that an entry opens
    /// does not prove who sealed it.
    pub fn seal_for_inbox(keys: &BackgroundKeys, plaintext: &InboxPlaintext) -> SealedEntry {
        let recipient = PublicKey::from(keys.inbox_public_key);
        let ephemeral = StaticSecret::from(draw_bytes::<32>());
        let ephemeral_public = PublicKey::from(&ephemeral);
        let shared = ephemeral.diffie_hellman(&recipient);
        let key = derive_wrapping_key(INBOX_CONTEXT, &shared, &ephemeral_public, &recipient);
        let header = inbox_header(keys.area_key.area_id, plaintext.entry_id);
        let (nonce, ciphertext) = aead::seal(&key, &header, &plaintext.bytes);
        SealedEntry {
            entry_id: plaintext.entry_id,
            source: plaintext.source,
            state: plaintext.state.clone(),
            ephemeral_public_key: ephemeral_public.to_bytes(),
            nonce,
            ciphertext,
        }
    }

    /// Opens what [`Encryptor::seal_for_inbox`] encrypted. `None` if it was
    /// altered, moved, or sealed for somebody else.
    pub fn open_from_inbox(
        secret: &InboxSecret,
        area_id: AreaId,
        entry: &SealedEntry,
    ) -> Option<InboxPlaintext> {
        let secret = StaticSecret::from(*secret.0.expose());
        let ephemeral_public = PublicKey::from(entry.ephemeral_public_key);
        let shared = secret.diffie_hellman(&ephemeral_public);
        // Then everybody would know the key.
        if !shared.was_contributory() {
            return None;
        }
        let recipient = PublicKey::from(&secret);
        let key = derive_wrapping_key(INBOX_CONTEXT, &shared, &ephemeral_public, &recipient);
        let header = inbox_header(area_id, entry.entry_id);
        let bytes = aead::open(&key, &header, &entry.nonce, &entry.ciphertext)?;
        Some(InboxPlaintext {
            entry_id: entry.entry_id,
            source: entry.source,
            state: entry.state.clone(),
            bytes: bytes.to_vec(),
        })
    }
}

/// Binds an entry to its area and its place in it.
fn inbox_header(area_id: AreaId, entry_id: InboxEntryId) -> Vec<u8> {
    [INBOX_CONTEXT, &area_id.to_bytes(), &entry_id.to_bytes()].concat()
}

fn part_header(header: &PartHeader) -> Vec<u8> {
    [PART_CONTEXT, &BackupCodec::encode_header(header)].concat()
}

fn keyring_header(format: u8) -> Vec<u8> {
    [KEYRING_CONTEXT, &[format]].concat()
}

/// Binds an area document to its place, so that swapped files are noticed.
fn area_header(format: u8, area_id: AreaId, key_version: u32) -> Vec<u8> {
    [
        AREA_CONTEXT,
        &[format],
        &area_id.to_bytes(),
        &key_version.to_be_bytes(),
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{event::EventSource, household::FeedId, inbox::ObjectState};

    use super::*;
    use crate::{
        background_key_deriver::BackgroundKeyDeriver,
        backup::{BackupPartKind, test_data::header},
        keys::Secret,
        secret_provider::draw_bytes,
    };

    const PLAINTEXT: &[u8] = b"made-up test content";

    fn master_key() -> MasterKey {
        MasterKey(Secret::new(draw_bytes()))
    }

    fn area_key() -> AreaKey {
        AreaKey {
            area_id: AreaId::from_bytes([2; 16]),
            version: 7,
            secret: Secret::new(draw_bytes()),
        }
    }

    #[test]
    fn a_part_of_a_backup_is_bound_to_its_header() {
        let key = BackupKey(Secret::new(draw_bytes()));
        let mut part = Encryptor::encrypt_part(&key, header(BackupPartKind::Family), PLAINTEXT);
        let opened = Encryptor::decrypt_part(&key, &part).unwrap();
        assert_eq!(opened.as_slice(), PLAINTEXT);
        part.header.salt[0] ^= 1;
        assert!(Encryptor::decrypt_part(&key, &part).is_none());
    }

    #[test]
    fn sealed_bytes_open_again() {
        let key = master_key();
        let blob = Encryptor::seal_bytes(PLAINTEXT, &key);
        let opened = Encryptor::open_sealed_bytes(&blob, &key).unwrap();
        assert_eq!(opened.as_slice(), PLAINTEXT);
    }

    #[test]
    fn other_device_or_altered_blob_is_damaged() {
        let key = master_key();
        let blob = Encryptor::seal_bytes(PLAINTEXT, &key);
        assert_eq!(
            Encryptor::open_sealed_bytes(&blob, &master_key()).err(),
            Some(StoreProblem::KeyringDamaged)
        );
        let changes: [fn(&mut ProtectedBlob); 3] = [
            |b| b.format += 1,
            |b| b.nonce[0] ^= 1,
            |b| b.ciphertext[0] ^= 1,
        ];
        for (index, change) in changes.into_iter().enumerate() {
            let mut changed = blob.clone();
            change(&mut changed);
            assert_eq!(
                Encryptor::open_sealed_bytes(&changed, &key).err(),
                Some(StoreProblem::KeyringDamaged),
                "change {index}"
            );
        }
    }

    #[test]
    fn encrypted_area_opens_again() {
        let key = area_key();
        let area = Encryptor::encrypt_area(&key, PLAINTEXT);
        assert_eq!((area.area_id, area.key_version), (key.area_id, 7));
        let opened = Encryptor::decrypt_area(&key, &area).unwrap();
        assert_eq!(opened.as_slice(), PLAINTEXT);
    }

    #[test]
    fn a_newer_layout_is_not_taken_for_damage() {
        let key = area_key();
        let mut area = Encryptor::encrypt_area(&key, PLAINTEXT);
        area.format += 1;
        let problem = Encryptor::decrypt_area(&key, &area).err();
        assert_eq!(problem, Some(StoreProblem::UnknownFormat));
    }

    #[test]
    fn every_part_of_an_encrypted_area_is_protected() {
        let key = area_key();
        let damaged = Some(StoreProblem::AreaDamaged(key.area_id));
        let changes: [fn(&mut EncryptedArea); 5] = [
            |a| a.format -= 1,
            |a| a.area_id = AreaId::from_bytes([9; 16]),
            |a| a.key_version += 1,
            |a| a.nonce[0] ^= 1,
            |a| a.ciphertext[0] ^= 1,
        ];
        for (index, change) in changes.into_iter().enumerate() {
            let mut area = Encryptor::encrypt_area(&key, PLAINTEXT);
            change(&mut area);
            assert_eq!(
                Encryptor::decrypt_area(&key, &area).err(),
                damaged,
                "change {index}"
            );
        }
        let area = Encryptor::encrypt_area(&key, PLAINTEXT);
        assert_eq!(Encryptor::decrypt_area(&area_key(), &area).err(), damaged);
    }

    #[test]
    fn same_content_never_looks_the_same() {
        let key = area_key();
        let one = Encryptor::encrypt_area(&key, PLAINTEXT);
        let other = Encryptor::encrypt_area(&key, PLAINTEXT);
        assert_ne!(one.nonce, other.nonce);
        assert_ne!(one.ciphertext, other.ciphertext);
    }

    fn plaintext() -> InboxPlaintext {
        InboxPlaintext {
            entry_id: InboxEntryId::from_bytes([4; 16]),
            source: EventSource::Feed(FeedId::from_bytes([5; 16])),
            state: ObjectState::Present("v1".into()),
            bytes: PLAINTEXT.to_vec(),
        }
    }

    #[test]
    fn an_inbox_entry_opens_only_with_the_personal_key() {
        let personal_key = area_key();
        let keys = BackgroundKeyDeriver::derive(&personal_key);
        let area_id = keys.area_key.area_id;
        let sealed = Encryptor::seal_for_inbox(&keys, &plaintext());
        let secret = BackgroundKeyDeriver::derive_inbox_secret(&personal_key);
        let opened = Encryptor::open_from_inbox(&secret, area_id, &sealed);
        assert_eq!(opened, Some(plaintext()));

        let others = BackgroundKeyDeriver::derive_inbox_secret(&area_key());
        for wrong in [others, InboxSecret(keys.area_key.secret)] {
            assert_eq!(Encryptor::open_from_inbox(&wrong, area_id, &sealed), None);
        }
    }

    #[test]
    fn an_altered_or_moved_inbox_entry_does_not_open() {
        let personal_key = area_key();
        let keys = BackgroundKeyDeriver::derive(&personal_key);
        let area_id = keys.area_key.area_id;
        let secret = BackgroundKeyDeriver::derive_inbox_secret(&personal_key);
        let sealed = Encryptor::seal_for_inbox(&keys, &plaintext());
        let alter = |change: fn(&mut SealedEntry)| {
            let mut altered = sealed.clone();
            change(&mut altered);
            altered
        };
        for altered in [
            alter(|entry| entry.ciphertext[0] ^= 1),
            alter(|entry| entry.ciphertext.truncate(20)),
            alter(|entry| entry.ciphertext.clear()),
            alter(|entry| entry.nonce[0] ^= 1),
            alter(|entry| entry.ephemeral_public_key[0] ^= 1),
            alter(|entry| entry.ephemeral_public_key = [0; 32]),
            alter(|entry| entry.entry_id = InboxEntryId::from_bytes([6; 16])),
        ] {
            assert_eq!(Encryptor::open_from_inbox(&secret, area_id, &altered), None);
        }
        let elsewhere = AreaId::from_bytes([7; 16]);
        assert_eq!(
            Encryptor::open_from_inbox(&secret, elsewhere, &sealed),
            None
        );
    }

    /// Of low order, so that both sides get the same secret as everybody.
    #[test]
    fn an_inbox_entry_with_a_key_that_hides_nothing_does_not_open() {
        let personal_key = area_key();
        let keys = BackgroundKeyDeriver::derive(&personal_key);
        let area_id = keys.area_key.area_id;
        let plaintext = plaintext();
        let useless = PublicKey::from([0; 32]);
        let shared = StaticSecret::from([1; 32]).diffie_hellman(&useless);
        let recipient = PublicKey::from(keys.inbox_public_key);
        let key = derive_wrapping_key(INBOX_CONTEXT, &shared, &useless, &recipient);
        let header = inbox_header(area_id, plaintext.entry_id);
        let (nonce, ciphertext) = aead::seal(&key, &header, &plaintext.bytes);
        let forged = SealedEntry {
            ephemeral_public_key: [0; 32],
            nonce,
            ciphertext,
            ..Encryptor::seal_for_inbox(&keys, &plaintext)
        };
        let secret = BackgroundKeyDeriver::derive_inbox_secret(&personal_key);
        assert_eq!(Encryptor::open_from_inbox(&secret, area_id, &forged), None);
    }

    #[test]
    fn the_same_content_never_looks_the_same_in_the_inbox() {
        let keys = BackgroundKeyDeriver::derive(&area_key());
        let [one, other] = [(); 2].map(|()| Encryptor::seal_for_inbox(&keys, &plaintext()));
        assert_ne!(one.ephemeral_public_key, other.ephemeral_public_key);
        assert_ne!(one.nonce, other.nonce);
        assert_ne!(one.ciphertext, other.ciphertext);
    }
}
