//! Turns backups into bytes and back.

use mentalibra_core::device_log::Signature;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::backup::{
    BackupFileProblem, FamilyBackup, PartHeader, PrivateBackup, SealedBackup, SignedPart,
};

/// Every backup file begins with this.
const MARK: &[u8] = b"mentalibra backup\n";
/// Raise it when the layout changes. The app has to go on reading the old one:
/// a backup is opened years later.
const FORMAT: u8 = 2;
/// A file without a private part stays as it was, so that an app that knows
/// nothing of private parts opens it.
const FORMAT_WITHOUT_PRIVATE_PART: u8 = 1;
/// Larger files are neither written nor read.
pub const MAX_FILE_BYTES: usize = 64 * 1024 * 1024;

const SIGNATURE_LENGTH: usize = size_of::<Signature>();

/// The backup would not open again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooLarge;

/// Encodes backup files and their parts.
#[derive(Debug)]
pub struct BackupCodec;

impl BackupCodec {
    pub fn encode(backup: &SealedBackup) -> Result<Vec<u8>, TooLarge> {
        let bytes = to_bytes(backup, [MARK, &[find_format(backup)]].concat());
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
            Some((&format, _)) if format > FORMAT => Err(BackupFileProblem::NewerFormat),
            Some((&format, content)) if bytes.len() <= MAX_FILE_BYTES => {
                from_bytes::<SealedBackup>(content)
                    .filter(|backup| find_format(backup) == format)
                    .ok_or(BackupFileProblem::Damaged)
            }
            _ => Err(BackupFileProblem::Damaged),
        }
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

    /// The bytes to sign.
    pub fn encode_private(private: &PrivateBackup) -> Vec<u8> {
        to_bytes(private, Vec::new())
    }

    /// Reads what [`BackupCodec::encode_private`] wrote.
    pub fn decode_private(bytes: &[u8]) -> Option<PrivateBackup> {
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

const fn find_format(backup: &SealedBackup) -> u8 {
    match backup.private {
        Some(_) => FORMAT,
        None => FORMAT_WITHOUT_PRIVATE_PART,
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
    use mentalibra_core::{
        device_log::LogSheet,
        household::{AreaId, MemberId, SheetId, WrappedKey},
    };

    use super::*;
    use crate::{
        backup::{BackupId, BackupPartKind, SealedPart, SealedPersonalKey, test_data::*},
        keys::EncryptedArea,
    };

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

    /// An app that knows nothing of private parts reads up to format 1.
    #[test]
    fn only_a_file_with_a_private_part_is_new() {
        let mut backup = backup(3);
        let mut without = BackupCodec::encode(&backup).unwrap();
        assert_eq!(without[MARK.len()], 1);
        backup.private = Some(backup.family.clone());
        let mut with = BackupCodec::encode(&backup).unwrap();
        assert_eq!(with[MARK.len()], 2);
        assert_eq!(BackupCodec::decode(&with), Ok(backup));
        // The number always tells what is in the file.
        without[MARK.len()] = 2;
        with[MARK.len()] = 1;
        for bytes in [without, with] {
            let read = BackupCodec::decode(&bytes);
            assert_eq!(read, Err(BackupFileProblem::Damaged));
        }
    }

    #[test]
    fn the_layout_of_a_private_part_never_changes() {
        let sheet = LogSheet {
            sheet_id: SheetId::from_bytes([3; 16]),
            salt: [4; 32],
            proof_public_key: [5; 32],
            sealing_public_key: [6; 32],
        };
        let area_id = AreaId::from_bytes([7; 16]);
        let private = PrivateBackup {
            backup_id: BackupId([1; 16]),
            member_id: MemberId::from_bytes([2; 16]),
            personal_key: SealedPersonalKey {
                sheet,
                wrapped_key: WrappedKey {
                    area_id,
                    version: 1,
                    ephemeral_public: [8; 32],
                    nonce: [9; 24],
                    ciphertext: vec![10; 48],
                },
            },
            area: EncryptedArea {
                format: 1,
                area_id,
                key_version: 1,
                nonce: [11; 24],
                ciphertext: vec![12; 2],
            },
        };
        let mut expected = Vec::new();
        for (byte, count) in [
            (1, 16),
            (2, 16),
            (3, 16),
            (4, 32),
            (5, 32),
            (6, 32),
            (7, 16),
            (1, 1),
            (8, 32),
            (9, 24),
            (48, 1),
            (10, 48),
            (1, 1),
            (7, 16),
            (1, 1),
            (11, 24),
            (2, 1),
            (12, 2),
        ] {
            expected.extend(vec![byte; count]);
        }
        assert_eq!(BackupCodec::encode_private(&private), expected);
        assert_eq!(BackupCodec::decode_private(&expected), Some(private));
        assert_eq!(BackupCodec::decode_private(&expected[1..]), None);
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
        let bytes = to_bytes(&larger, [MARK, &[1]].concat());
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
