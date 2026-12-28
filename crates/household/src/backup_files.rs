//! The backups of this device in the chosen folder.

use mentalibra_core::{
    household::SheetId, local_time::LocalTime, time_zone_conversion::TimeZoneConversion,
};
use mentalibra_store::backup::{
    BackupFolder, BackupProblem, BackupSettings, FormerSheet, WrittenFile,
};
use sha2::{Digest, Sha256};

use crate::{
    backup_file_name_codec::BackupFileNameCodec, backup_folder_provider::BackupFolderProvider,
    backup_rules::BackupRules,
};

/// Saves backups and deletes old ones.
#[derive(Debug)]
pub struct BackupFiles;

impl BackupFiles {
    /// Old files go only once the new one was read back. If they cannot be
    /// deleted, the backup counts all the same. Returns what `written_files`
    /// has to be from now on.
    pub fn save(
        folder: &BackupFolder,
        settings: &BackupSettings,
        sheet_id: SheetId,
        former_sheets: &[FormerSheet],
        bytes: &[u8],
        local_time: &LocalTime,
    ) -> Result<Vec<WrittenFile>, BackupProblem> {
        let label = &settings.label;
        let saved_at = TimeZoneConversion::read_clock_face(local_time);
        let file_name = BackupFileNameCodec::encode(label, saved_at);
        BackupFolderProvider::write_file(folder, &file_name, bytes)?;
        BackupFolderProvider::check_file(folder, &file_name, bytes)?;
        let mut written_files = settings.written_files.clone();
        written_files.push(WrittenFile {
            digest: Sha256::digest(bytes).into(),
            sheet_id,
        });
        let prefix = BackupFileNameCodec::encode_prefix(label);
        let files = BackupFolderProvider::list_files(folder, &prefix, &written_files);
        let files = files.unwrap_or_default();
        let outdated = BackupRules::find_outdated_files(
            files.clone(),
            label,
            sheet_id,
            former_sheets,
            settings.last_private_file,
            local_time,
        );
        for file in files {
            if !outdated.contains(&file.file_name) {
                continue;
            }
            match BackupFolderProvider::delete_file(folder, &file.file_name) {
                Ok(()) => written_files.retain(|written| Some(*written) != file.written),
                Err(problem) => tracing::warn!("could not delete an old backup: {problem:?}"),
            }
        }
        Ok(written_files)
    }
}
