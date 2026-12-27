//! The backups of this device in the chosen folder.

use mentalibra_core::{
    household::SheetId, local_time::LocalTime, time_zone_conversion::TimeZoneConversion,
};
use mentalibra_store::backup::{BackupFolder, BackupProblem, FormerSheet};

use crate::{
    backup_file_name_codec::BackupFileNameCodec, backup_folder_provider::BackupFolderProvider,
    backup_rules::BackupRules,
};

/// Saves backups and deletes old ones.
#[derive(Debug)]
pub struct BackupFiles;

impl BackupFiles {
    /// Old files go only once the new one was read back. If they cannot be
    /// deleted, the backup counts all the same.
    pub fn save(
        folder: &BackupFolder,
        label: &str,
        sheet_id: SheetId,
        former_sheets: &[FormerSheet],
        bytes: &[u8],
        local_time: &LocalTime,
    ) -> Result<(), BackupProblem> {
        let saved_at = TimeZoneConversion::read_clock_face(local_time);
        let file_name = BackupFileNameCodec::encode(label, saved_at);
        BackupFolderProvider::write_file(folder, &file_name, bytes)?;
        BackupFolderProvider::check_file(folder, &file_name, bytes)?;
        let prefix = BackupFileNameCodec::encode_prefix(label);
        let files = BackupFolderProvider::list_files(folder, &prefix).unwrap_or_default();
        let outdated =
            BackupRules::find_outdated_files(files, label, sheet_id, former_sheets, local_time);
        for outdated in outdated {
            if let Err(problem) = BackupFolderProvider::delete_file(folder, &outdated) {
                tracing::warn!("could not delete an old backup: {problem:?}");
            }
        }
        Ok(())
    }
}
