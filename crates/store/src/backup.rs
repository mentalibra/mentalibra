//! Data types of a backup file: plain data without behaviour.

use std::fmt;

use mentalibra_core::{
    device_log::{DeviceAccess, LogSheet, Signature},
    household::{AreaDocument, AreaId, DeviceId, MemberId, SheetId, Timestamp, WrappedKey},
};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::{
    aead::NONCE_LENGTH,
    keys::{DeviceSecrets, EncryptedArea, Secret},
};

/// Tells one backup from every other one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupId(pub [u8; 16]);

/// What a part of a backup holds. It is bound to the part, so that none can be
/// passed off as the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackupPartKind {
    /// Opens with the recovery sheet of the household.
    Family,
    /// For the sheet of a single person.
    Private,
}

/// Encrypts one part of one backup.
#[derive(Debug, Clone)]
pub struct BackupKey(pub Secret);

/// A backup key that opens only with the code of a sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WrappedBackupKey {
    pub ephemeral_public: [u8; 32],
    pub nonce: [u8; NONCE_LENGTH],
    pub ciphertext: Vec<u8>,
}

/// What is readable in a part without the sheet. It says nothing about the
/// household, and any change to it is noticed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartHeader {
    pub kind: BackupPartKind,
    pub sheet_id: SheetId,
    pub salt: [u8; 32],
    pub wrapped_key: WrappedBackupKey,
}

/// An encrypted part. The public key of the sheet is missing on purpose:
/// whoever sees only the file cannot make another one for the same sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealedPart {
    pub header: PartHeader,
    pub nonce: [u8; NONCE_LENGTH],
    pub ciphertext: Vec<u8>,
}

/// The content of a backup file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealedBackup {
    pub family: SealedPart,
    /// For the sheet of the person whose device made the backup.
    pub private: Option<SealedPart>,
}

/// The readable family part. Never written to a disk like this.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct FamilyBackup {
    #[zeroize(skip)]
    pub backup_id: BackupId,
    #[zeroize(skip)]
    pub saved_at: Timestamp,
    /// The device that made it.
    #[zeroize(skip)]
    pub device_id: DeviceId,
    /// Whose device that is.
    #[zeroize(skip)]
    pub member_id: MemberId,
    #[zeroize(skip)]
    pub area_id: AreaId,
    /// The family area, see `AreaCodec`.
    pub content: Vec<u8>,
    /// The whole device log and the answers about disputed removals, see
    /// `DeviceLogCodec`. They prove that the device belonged to the household.
    pub device_log: Vec<u8>,
    pub decisions: Vec<u8>,
    /// Proves with the code of the sheet that the log is that of the household.
    pub household_seal: [u8; 32],
}

impl fmt::Debug for FamilyBackup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("FamilyBackup(hidden)")
    }
}

/// The key of a private area, for whoever holds the personal sheet. A device
/// keeps it, so that it can back up the area while that is locked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealedPersonalKey {
    pub sheet: LogSheet,
    pub wrapped_key: WrappedKey,
}

/// The private part. The area in it is still encrypted, as it lies on the disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivateBackup {
    /// The same as in the family part of the same file.
    pub backup_id: BackupId,
    /// Whose private area it is.
    pub member_id: MemberId,
    pub personal_key: SealedPersonalKey,
    pub area: EncryptedArea,
}

/// Everything that goes into a backup, together with who signs it.
#[derive(Debug, Clone)]
pub struct BackupContent {
    pub sheet: LogSheet,
    pub family: FamilyBackup,
    /// Only with a personal sheet.
    pub private: Option<PrivateBackup>,
    pub device_secrets: DeviceSecrets,
}

/// A part exactly as it was signed.
#[derive(Clone, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct SignedPart {
    pub bytes: Vec<u8>,
    #[zeroize(skip)]
    pub signature: Signature,
}

impl fmt::Debug for SignedPart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SignedPart(hidden)")
    }
}

/// The device that made a backup, as the device log had it then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupAuthor {
    pub device: DeviceAccess,
    /// Devices of the household had removed each other, and this one belongs
    /// to it only by an answer that it brought itself.
    pub is_disputed: bool,
}

/// A family part that passed every check.
#[derive(Debug, Clone)]
pub struct OpenedFamily {
    pub backup_id: BackupId,
    pub saved_at: Timestamp,
    pub saved_by: BackupAuthor,
    pub document: AreaDocument,
}

/// A private part that passed every check.
#[derive(Debug, Clone)]
pub struct OpenedPrivate {
    pub member_id: MemberId,
    pub document: AreaDocument,
}

/// Why a file is no usable backup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum BackupFileProblem {
    /// Another kind of file.
    NoBackup,
    /// A newer app wrote it.
    NewerFormat,
    Damaged,
}

/// Why a part does not open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenProblem {
    /// The code is from another sheet.
    OtherSheet,
    /// Altered, or not from a device of the household.
    Damaged,
}

/// Why no backup was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackupProblem {
    /// No recovery sheet could open it.
    NoSheet,
    FolderGone,
    NoSpace,
    NotWritable,
    TooLarge,
    /// What was read back is not what was written.
    Damaged,
    /// The app itself would refuse it later.
    WouldNotOpen,
}

/// Where this device puts its backups.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupFolder {
    /// A path, or the address that Android gives a folder.
    pub location: String,
    pub display_name: String,
}

/// The last backup of this device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupRecord {
    pub saved_at: Timestamp,
    /// See `AreaFingerprint`. Of both parts.
    pub fingerprint: [u8; 32],
    pub sheet_id: SheetId,
}

/// Why the last attempt failed, if nothing was saved since.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupFailure {
    pub problem: BackupProblem,
    pub failed_at: Timestamp,
    /// The sheet that counted then. A new one is worth a try at once.
    pub sheet_id: Option<SheetId>,
}

/// A sheet for which this device made backups before it was replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormerSheet {
    pub sheet_id: SheetId,
    /// When this device made the first backup for the next sheet.
    pub replaced_at: Timestamp,
}

/// A backup file this device wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WrittenFile {
    /// Of the whole content: only a file with the same is undamaged.
    pub digest: [u8; 32],
    pub sheet_id: SheetId,
}

/// What this device remembers of its backups. Never synced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupSettings {
    /// Tells the files of this device from those of others.
    pub label: String,
    pub folder: Option<BackupFolder>,
    pub last_backup: Option<BackupRecord>,
    pub last_failure: Option<BackupFailure>,
    pub former_sheets: Vec<FormerSheet>,
    /// As far as this device did not delete them again.
    pub written_files: Vec<WrittenFile>,
    /// When "Today" was last told not to remind of a missing backup.
    pub notice_dismissed_at: Option<Timestamp>,
    /// Without it the private area is not backed up.
    pub personal_key: Option<SealedPersonalKey>,
    /// Which personal sheet opens the last backup, if it has a private part.
    pub last_personal_sheet: Option<SheetId>,
    /// Digest of the last file with a private part. Later ones may have none.
    pub last_private_file: Option<[u8; 32]>,
}

#[cfg(test)]
pub(crate) mod test_data {
    use super::*;

    pub fn header(kind: BackupPartKind) -> PartHeader {
        PartHeader {
            kind,
            sheet_id: SheetId::from_bytes([1; 16]),
            salt: [2; 32],
            wrapped_key: WrappedBackupKey {
                ephemeral_public: [3; 32],
                nonce: [4; NONCE_LENGTH],
                ciphertext: vec![5; 48],
            },
        }
    }

    pub fn family() -> FamilyBackup {
        FamilyBackup {
            backup_id: BackupId([1; 16]),
            saved_at: Timestamp { unix_millis: 5 },
            device_id: DeviceId::from_bytes([2; 16]),
            member_id: MemberId::from_bytes([3; 16]),
            area_id: AreaId::from_bytes([4; 16]),
            content: vec![5, 6],
            device_log: vec![7],
            decisions: vec![8],
            household_seal: [9; 32],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_hides_the_content() {
        let signed = SignedPart {
            bytes: vec![1],
            signature: [2; 64],
        };
        assert_eq!(format!("{signed:?}"), "SignedPart(hidden)");
        let family = format!("{:?}", test_data::family());
        assert_eq!(family, "FamilyBackup(hidden)");
    }
}
