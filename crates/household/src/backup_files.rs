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
        provider: &dyn BackupFolderProvider,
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
        provider.write_file(folder, &file_name, bytes)?;
        let checked = provider.check_file(folder, &file_name, bytes);
        checked.inspect_err(|_| {
            // Otherwise every further attempt would leave another one behind.
            let _ = provider.delete_file(folder, &file_name);
        })?;
        let mut written_files = settings.written_files.clone();
        written_files.push(WrittenFile {
            digest: Sha256::digest(bytes).into(),
            sheet_id,
        });
        let prefix = BackupFileNameCodec::encode_prefix(label);
        let files = provider.list_files(folder, &prefix, &written_files);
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
            match provider.delete_file(folder, &file.file_name) {
                Ok(()) => written_files.retain(|written| Some(*written) != file.written),
                Err(problem) => tracing::warn!("could not delete an old backup: {problem:?}"),
            }
        }
        Ok(written_files)
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use mentalibra_store::{
        backup_settings_store::BackupSettingsStore, household_file_provider::HouseholdFileProvider,
        keystore_provider::test_data::memory_keystore,
    };
    use tempfile::tempdir;

    use super::*;
    use crate::{
        backup_folder_provider::{DiskFolderProvider, test_data::backup_folder},
        clock_provider::ClockProvider,
    };

    /// Loses the end of whatever it stores.
    #[derive(Debug)]
    struct BadDisk;

    impl BackupFolderProvider for BadDisk {
        fn list_names(&self, folder: &BackupFolder) -> Result<Vec<String>, BackupProblem> {
            DiskFolderProvider.list_names(folder)
        }

        fn open_file(
            &self,
            folder: &BackupFolder,
            file_name: &str,
        ) -> Result<Box<dyn Read>, BackupProblem> {
            DiskFolderProvider.open_file(folder, file_name)
        }

        fn write_file(
            &self,
            folder: &BackupFolder,
            file_name: &str,
            bytes: &[u8],
        ) -> Result<(), BackupProblem> {
            DiskFolderProvider.write_file(folder, file_name, &bytes[1..])
        }

        fn delete_file(&self, folder: &BackupFolder, file_name: &str) -> Result<(), BackupProblem> {
            DiskFolderProvider.delete_file(folder, file_name)
        }
    }

    #[test]
    fn a_copy_that_cannot_be_read_back_does_not_stay() {
        let place = tempdir().unwrap();
        let folder = backup_folder(place.path());
        let files = HouseholdFileProvider::new(place.path());
        let settings = BackupSettingsStore::new(files, memory_keystore()).load_settings();
        let save = |provider: &dyn BackupFolderProvider| {
            BackupFiles::save(
                provider,
                &folder,
                &settings,
                SheetId::from_bytes([1; 16]),
                &[],
                b"backup",
                &ClockProvider::read_local_time(),
            )
        };
        assert_eq!(save(&BadDisk), Err(BackupProblem::Damaged));
        assert_eq!(DiskFolderProvider.list_names(&folder), Ok(Vec::new()));
        assert_eq!(save(&DiskFolderProvider).unwrap().len(), 1);
        assert_eq!(DiskFolderProvider.list_names(&folder).unwrap().len(), 1);
    }
}
