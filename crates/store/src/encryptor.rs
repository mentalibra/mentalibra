//! Encrypts whole files: area documents and the keyring.

use mentalibra_core::household::{AreaId, StoreProblem};
use zeroize::Zeroizing;

use crate::{
    aead,
    backup::{BackupKey, PartHeader, SealedPart},
    backup_codec::BackupCodec,
    keys::{AreaKey, EncryptedArea, MasterKey, ProtectedBlob},
};

/// Version of both file layouts.
const FORMAT: u8 = 1;

const KEYRING_CONTEXT: &[u8] = b"mentalibra keyring 1";
const AREA_CONTEXT: &[u8] = b"mentalibra area 1";
const PART_CONTEXT: &[u8] = b"mentalibra backup part 1";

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
    use super::*;
    use crate::{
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
}
