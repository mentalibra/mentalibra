//! The backups of this device in the chosen folder.

use mentalibra_core::{household::SheetId, local_time::LocalTime};
use mentalibra_store::backup::{BackupFolder, BackupProblem};

use crate::{backup_folder_provider::BackupFolderProvider, backup_rules::BackupRules};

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
        bytes: &[u8],
        local_time: &LocalTime,
    ) -> Result<(), BackupProblem> {
        let file_name = BackupRules::create_file_name(label, local_time);
        BackupFolderProvider::write_file(folder, &file_name, bytes)?;
        let copy = BackupFolderProvider::read_file(folder, &file_name)?;
        BackupRules::check_copy(bytes, &copy)?;
        let prefix = BackupRules::create_prefix(label);
        let files = BackupFolderProvider::list_files(folder, &prefix).unwrap_or_default();
        for outdated in BackupRules::find_outdated_files(files, label, sheet_id, local_time) {
            if let Err(problem) = BackupFolderProvider::delete_file(folder, &outdated) {
                tracing::warn!("could not delete an old backup: {problem:?}");
            }
        }
        Ok(())
    }
}
