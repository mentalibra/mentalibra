//! Turns backups into bytes and back.

use mentalibra_core::device_log::Signature;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::{
    aead::NONCE_LENGTH,
    backup::{BackupFileProblem, BackupStart, FamilyBackup, PartHeader, SealedBackup, SignedPart},
};

/// Every backup file begins with this.
const MARK: &[u8] = b"mentalibra backup\n";
/// Raise it when the layout changes. The app has to go on reading the old one:
/// a backup is opened years later.
const FORMAT: u8 = 1;
/// Larger files are neither written nor read.
pub const MAX_FILE_BYTES: usize = 64 * 1024 * 1024;

/// More than the readable part of a file.
pub const START_BYTES: usize = 1024;

const SIGNATURE_LENGTH: usize = size_of::<Signature>();

/// The backup would not open again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooLarge;

/// Encodes backup files and their parts.
#[derive(Debug)]
pub struct BackupCodec;

impl BackupCodec {
    pub fn encode(backup: &SealedBackup) -> Result<Vec<u8>, TooLarge> {
        let bytes = to_bytes(backup, [MARK, &[FORMAT]].concat());
        if bytes.len() > MAX_FILE_BYTES {
            return Err(TooLarge);
        }
        Ok(bytes)
    }

    /// Reads what [`BackupCodec::encode`] wrote.
    pub fn decode(bytes: &[u8]) -> Result<SealedBackup, BackupFileProblem> {
        let content = bytes
            .strip_prefix(MARK)
            .ok_or(BackupFileProblem::NoBackup)?;
        match content.split_first() {
            Some((&FORMAT, content)) if bytes.len() <= MAX_FILE_BYTES => {
                match from_bytes::<SealedBackup>(content) {
                    // Nobody would read it, and the person would not know.
                    Some(backup) if backup.private.is_some() => Err(BackupFileProblem::NewerFormat),
                    backup => backup.ok_or(BackupFileProblem::Damaged),
                }
            }
            Some((&format, _)) if format > FORMAT => Err(BackupFileProblem::NewerFormat),
            _ => Err(BackupFileProblem::Damaged),
        }
    }

    /// What is readable without the sheet. The first [`START_BYTES`] of a file
    /// are enough to tell.
    pub fn decode_start(start: &[u8]) -> Option<BackupStart> {
        let content = start.strip_prefix(MARK)?.strip_prefix(&[FORMAT])?;
        // The fields of a part, with the length of the ciphertext instead of
        // its content.
        let (part, rest) =
            postcard::take_from_bytes::<(PartHeader, [u8; NONCE_LENGTH], u64)>(content).ok()?;
        let (header, _, ciphertext_length) = part;
        let read = u64::try_from(start.len() - rest.len()).ok()?;
        Some(BackupStart {
            sheet_id: header.sheet_id,
            // One more byte says that there is no private part.
            file_length: read.checked_add(ciphertext_length)?.checked_add(1)?,
        })
    }

    /// The bytes that bind an encrypted part to what is readable about it.
    pub fn encode_header(header: &PartHeader) -> Vec<u8> {
        to_bytes(header, Vec::new())
    }

    /// The bytes to sign.
    pub fn encode_family(family: &FamilyBackup) -> Zeroizing<Vec<u8>> {
        // Large enough from the start, so that no partial copy is left behind.
        let length = family.content.len() + family.device_log.len() + family.decisions.len();
        Zeroizing::new(to_bytes(family, Vec::with_capacity(length + 1024)))
    }

    /// Reads what [`BackupCodec::encode_family`] wrote.
    pub fn decode_family(bytes: &[u8]) -> Option<FamilyBackup> {
        from_bytes(bytes)
    }

    /// The bytes to encrypt.
    pub fn encode_signed(part: &SignedPart) -> Zeroizing<Vec<u8>> {
        Zeroizing::new([part.signature.as_slice(), &part.bytes].concat())
    }

    /// Reads what [`BackupCodec::encode_signed`] wrote.
    pub fn decode_signed(bytes: &[u8]) -> Option<SignedPart> {
        let (signature, bytes) = bytes.split_first_chunk::<SIGNATURE_LENGTH>()?;
        Some(SignedPart {
            bytes: bytes.to_vec(),
            signature: *signature,
        })
    }
}

fn to_bytes(value: &impl Serialize, start: Vec<u8>) -> Vec<u8> {
    postcard::to_extend(value, start).expect("a backup always has a byte form")
}

/// `None` unless `bytes` is exactly one `T`.
fn from_bytes<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Option<T> {
    match postcard::take_from_bytes(bytes) {
        Ok((value, [])) => Some(value),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::{BackupPartKind, SealedPart, test_data::*};

    fn backup(length: usize) -> SealedBackup {
        SealedBackup {
            family: SealedPart {
                header: header(BackupPartKind::Family),
                nonce: [6; 24],
                ciphertext: vec![7; length],
            },
            private: None,
        }
    }

    #[test]
    fn a_file_is_read_as_it_was_written() {
        let backup = backup(3);
        let bytes = BackupCodec::encode(&backup).unwrap();
        assert_eq!(BackupCodec::decode(&bytes), Ok(backup));
        let family = family();
        let read = BackupCodec::decode_family(&BackupCodec::encode_family(&family));
        assert!(read == Some(family));
    }

    #[test]
    fn a_private_part_is_not_passed_over() {
        let mut backup = backup(3);
        backup.private = Some(backup.family.clone());
        let read = BackupCodec::decode(&BackupCodec::encode(&backup).unwrap());
        assert_eq!(read, Err(BackupFileProblem::NewerFormat));
    }

    /// Backups are opened years later.
    #[test]
    fn the_layout_never_changes() {
        let bytes = BackupCodec::encode(&backup(1)).unwrap();
        let mut expected = b"mentalibra backup\n\x01\x00".to_vec();
        for (byte, count) in [(1, 16), (2, 32), (3, 32), (4, 24)] {
            expected.extend(vec![byte; count]);
        }
        expected.push(48);
        expected.extend([5; 48]);
        expected.extend([6; 24]);
        expected.extend([1, 7, 0]);
        assert_eq!(bytes, expected);
    }

    #[test]
    fn every_truncation_and_addition_is_noticed() {
        let bytes = BackupCodec::encode(&backup(3)).unwrap();
        for length in 0..bytes.len() {
            let expected = if length < MARK.len() {
                BackupFileProblem::NoBackup
            } else {
                BackupFileProblem::Damaged
            };
            let read = BackupCodec::decode(&bytes[..length]);
            assert_eq!(read, Err(expected), "{length}");
        }
        let longer = [&bytes[..], &[0]].concat();
        let read = BackupCodec::decode(&longer);
        assert_eq!(read, Err(BackupFileProblem::Damaged));
    }

    #[test]
    fn other_files_and_newer_ones_are_told_apart() {
        let read = BackupCodec::decode(b"%PDF-1.7");
        assert_eq!(read, Err(BackupFileProblem::NoBackup));
        let mut bytes = BackupCodec::encode(&backup(3)).unwrap();
        bytes[MARK.len()] = FORMAT + 1;
        let read = BackupCodec::decode(&bytes);
        assert_eq!(read, Err(BackupFileProblem::NewerFormat));
        bytes[MARK.len()] = 0;
        let read = BackupCodec::decode(&bytes);
        assert_eq!(read, Err(BackupFileProblem::Damaged));
    }

    #[test]
    fn the_start_of_a_file_names_its_sheet() {
        let backup = backup(5000);
        let bytes = BackupCodec::encode(&backup).unwrap();
        let expected = BackupStart {
            sheet_id: backup.family.header.sheet_id,
            file_length: bytes.len() as u64,
        };
        let read = BackupCodec::decode_start(&bytes[..START_BYTES]);
        assert_eq!(read, Some(expected));
        assert_eq!(BackupCodec::decode_start(&bytes[..100]), None);
        assert_eq!(BackupCodec::decode_start(b"%PDF-1.7"), None);
        // A length no file can have.
        let nonce_ends = bytes.len() - 5000 - 1 - 2;
        let endless = [&bytes[..nonce_ends], &[0xff; 9], &[1]].concat();
        assert_eq!(BackupCodec::decode_start(&endless), None);
    }

    #[test]
    fn a_huge_length_costs_no_memory() {
        let mut bytes = BackupCodec::encode(&backup(0)).unwrap();
        let end = bytes.len() - 2;
        bytes.truncate(end);
        // Four thousand million bytes, and then nothing.
        bytes.extend([0xff, 0xff, 0xff, 0xff, 0x0f]);
        let read = BackupCodec::decode(&bytes);
        assert_eq!(read, Err(BackupFileProblem::Damaged));
    }

    #[test]
    fn whatever_is_written_can_be_read() {
        // Three more bytes than here say how long it is.
        let empty = BackupCodec::encode(&backup(0)).unwrap().len() + 3;
        let largest = backup(MAX_FILE_BYTES - empty);
        let bytes = BackupCodec::encode(&largest).unwrap();
        assert_eq!(bytes.len(), MAX_FILE_BYTES);
        assert_eq!(BackupCodec::decode(&bytes), Ok(largest));
        let larger = backup(MAX_FILE_BYTES - empty + 1);
        assert_eq!(BackupCodec::encode(&larger), Err(TooLarge));
        let bytes = to_bytes(&larger, [MARK, &[FORMAT]].concat());
        let read = BackupCodec::decode(&bytes);
        assert_eq!(read, Err(BackupFileProblem::Damaged));
    }

    #[test]
    fn the_unencrypted_bytes_are_never_moved() {
        let family = FamilyBackup {
            content: vec![0; 2000],
            device_log: vec![0; 3000],
            decisions: vec![0; 4000],
            ..family()
        };
        let bytes = BackupCodec::encode_family(&family);
        assert_eq!(bytes.capacity(), 9000 + 1024);
    }

    #[test]
    fn a_signed_part_keeps_its_bytes() {
        let part = SignedPart {
            bytes: vec![1, 2],
            signature: [3; 64],
        };
        let bytes = BackupCodec::encode_signed(&part);
        assert!(BackupCodec::decode_signed(&bytes) == Some(part));
        assert!(BackupCodec::decode_signed(&bytes[..63]).is_none());
        assert!(BackupCodec::decode_family(&[1; 20]).is_none());
    }
}
