//! The folder the backups go to.

use std::{
    fmt,
    fs::{self, File},
    io::{self, ErrorKind, Read, Write},
    path::{Path, PathBuf},
};

use mentalibra_store::{
    backup::{BackupFolder, BackupProblem, WrittenFile},
    backup_codec::MAX_FILE_BYTES,
    secret_provider::SecretProvider,
};
use sha2::{Digest, Sha256};

use crate::{backup_file_name_codec::BackupFileNameCodec, backup_rules::BackupFileInfo};

const BLOCK_BYTES: usize = 65_536;

/// Lets the person choose a folder with the dialog of the system.
pub trait FolderPicker: fmt::Debug + Send + Sync {
    /// `None` if they changed their mind.
    fn pick_folder(&self) -> Option<BackupFolder>;
}

/// Reads and writes the files in that folder.
pub trait BackupFolderProvider: fmt::Debug + Send + Sync {
    /// The names of all files in it.
    fn list_names(&self, folder: &BackupFolder) -> Result<Vec<String>, BackupProblem>;

    fn open_file(
        &self,
        folder: &BackupFolder,
        file_name: &str,
    ) -> Result<Box<dyn Read>, BackupProblem>;

    /// Writes a new file, never to one that is there already.
    fn write_file(
        &self,
        folder: &BackupFolder,
        file_name: &str,
        bytes: &[u8],
    ) -> Result<(), BackupProblem>;

    fn delete_file(&self, folder: &BackupFolder, file_name: &str) -> Result<(), BackupProblem>;

    /// Whether the file holds exactly `bytes`. Reads no more than that, even
    /// if somebody else changes the file meanwhile.
    fn check_file(
        &self,
        folder: &BackupFolder,
        file_name: &str,
        bytes: &[u8],
    ) -> Result<(), BackupProblem> {
        let mut file = self.open_file(folder, file_name)?;
        let is_same = has_content(&mut file, bytes).map_err(|error| to_problem(&error))?;
        is_same.then_some(()).ok_or(BackupProblem::Damaged)
    }

    /// The files whose name begins like this. `written_files` tells which of
    /// them are as this device wrote them.
    fn list_files(
        &self,
        folder: &BackupFolder,
        prefix: &str,
        written_files: &[WrittenFile],
    ) -> Result<Vec<BackupFileInfo>, BackupProblem> {
        let find_written = |file_name: &str| {
            let file = self.open_file(folder, file_name).ok()?;
            let digest = calculate_digest(file).ok()??;
            let mut written = written_files.iter();
            written.find(|file| file.digest == digest).copied()
        };
        let names = self.list_names(folder)?.into_iter();
        Ok(names
            .filter(|name| name.starts_with(prefix))
            .map(|file_name| BackupFileInfo {
                written: find_written(&file_name),
                file_name,
            })
            .collect())
    }
}

/// A folder of the file system.
#[derive(Debug)]
pub struct DiskFolderProvider;

impl BackupFolderProvider for DiskFolderProvider {
    fn list_names(&self, folder: &BackupFolder) -> Result<Vec<String>, BackupProblem> {
        let entries = fs::read_dir(&folder.location).map_err(|error| to_problem(&error))?;
        let names = entries.filter_map(|entry| entry.ok()?.file_name().into_string().ok());
        Ok(names.collect())
    }

    fn open_file(
        &self,
        folder: &BackupFolder,
        file_name: &str,
    ) -> Result<Box<dyn Read>, BackupProblem> {
        let file = File::open(find_path(folder, file_name)?).map_err(|error| to_problem(&error))?;
        Ok(Box::new(file))
    }

    /// The file gets its name once all of it lies safely on the disk, so that
    /// nobody ever sees half of it.
    fn write_file(
        &self,
        folder: &BackupFolder,
        file_name: &str,
        bytes: &[u8],
    ) -> Result<(), BackupProblem> {
        let path = find_path(folder, file_name)?;
        let attempt = SecretProvider::draw_backup_label();
        let unfinished = BackupFileNameCodec::encode_unfinished(file_name, &attempt);
        let unfinished = find_path(folder, &unfinished)?;
        write_new(&unfinished, bytes).map_err(|error| to_problem(&error))?;
        // A link gives the file its name in one step, but never that of
        // another one. Not every disk knows links.
        let published = fs::hard_link(&unfinished, &path).or_else(|_| write_new(&path, bytes));
        drop(fs::remove_file(&unfinished));
        // Makes the new name last on Linux. Where that is impossible, it is no
        // reason to do without the backup.
        #[cfg(unix)]
        drop(File::open(&folder.location).and_then(|folder| folder.sync_all()));
        published.map_err(|error| to_problem(&error))
    }

    fn delete_file(&self, folder: &BackupFolder, file_name: &str) -> Result<(), BackupProblem> {
        fs::remove_file(find_path(folder, file_name)?).map_err(|error| to_problem(&error))
    }
}

/// The folder itself is never created: if it is gone, the disk is probably
/// not connected.
fn find_path(folder: &BackupFolder, file_name: &str) -> Result<PathBuf, BackupProblem> {
    let folder = Path::new(&folder.location);
    if folder.is_dir() {
        Ok(folder.join(file_name))
    } else {
        Err(BackupProblem::FolderGone)
    }
}

/// Never writes to a file that is there already.
fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create_new(path)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    written.inspect_err(|_| {
        // Half a file would only take up space, which may be what is missing.
        drop(fs::remove_file(path));
    })
}

fn has_content(file: &mut impl Read, mut expected: &[u8]) -> io::Result<bool> {
    let mut block = vec![0; BLOCK_BYTES];
    loop {
        let length = file.read(&mut block)?;
        if length == 0 {
            return Ok(expected.is_empty());
        }
        let Some(rest) = expected.strip_prefix(&block[..length]) else {
            return Ok(false);
        };
        expected = rest;
    }
}

/// `None` for a file longer than any backup. Reads no more than one byte past
/// the largest one.
fn calculate_digest(file: impl Read) -> io::Result<Option<[u8; 32]>> {
    let mut file = file.take(MAX_FILE_BYTES as u64 + 1);
    let mut block = vec![0; BLOCK_BYTES];
    let mut digest = Sha256::new();
    loop {
        let length = file.read(&mut block)?;
        if length == 0 {
            let is_too_long = file.limit() == 0;
            return Ok((!is_too_long).then(|| digest.finalize().into()));
        }
        digest.update(&block[..length]);
    }
}

fn to_problem(error: &io::Error) -> BackupProblem {
    match error.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory => BackupProblem::FolderGone,
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded | ErrorKind::FileTooLarge => {
            BackupProblem::NoSpace
        }
        _ => BackupProblem::NotWritable,
    }
}

#[cfg(test)]
pub(crate) mod test_data {
    use super::*;

    pub fn backup_folder(path: &Path) -> BackupFolder {
        BackupFolder {
            location: path.to_str().unwrap().into(),
            display_name: "Backups".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::household::SheetId;
    use tempfile::tempdir;

    use super::{test_data::backup_folder, *};

    #[test]
    fn a_file_is_complete_or_not_there() {
        let place = tempdir().unwrap();
        let folder = backup_folder(place.path());
        DiskFolderProvider.write_file(&folder, "a", b"one").unwrap();
        let again = DiskFolderProvider.write_file(&folder, "a", b"two");
        assert_eq!(again, Err(BackupProblem::NotWritable), "never replaced");
        assert_eq!(fs::read(place.path().join("a")).unwrap(), b"one");
        let names = DiskFolderProvider.list_files(&folder, "", &[]).unwrap();
        assert_eq!(names.len(), 1, "nothing unfinished is left");

        DiskFolderProvider.delete_file(&folder, "a").unwrap();
        let names = DiskFolderProvider.list_files(&folder, "a", &[]);
        assert_eq!(names, Ok(Vec::new()));
    }

    #[test]
    fn a_missing_folder_is_not_created() {
        let place = tempdir().unwrap();
        let folder = backup_folder(&place.path().join("usb"));
        let gone = BackupProblem::FolderGone;
        let written = DiskFolderProvider.write_file(&folder, "a", b"one");
        assert_eq!(written, Err(gone));
        let checked = DiskFolderProvider.check_file(&folder, "a", b"one");
        assert_eq!(checked, Err(gone));
        assert_eq!(DiskFolderProvider.list_files(&folder, "a", &[]), Err(gone));
        assert_eq!(DiskFolderProvider.delete_file(&folder, "a"), Err(gone));
        assert!(!place.path().join("usb").exists());
    }

    /// As on a disk that knows no links.
    #[test]
    fn a_file_that_is_there_is_not_written_over() {
        let place = tempdir().unwrap();
        let path = place.path().join("a");
        write_new(&path, b"one").unwrap();
        let again = write_new(&path, b"two");
        assert_eq!(again.unwrap_err().kind(), ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&path).unwrap(), b"one");
    }

    #[test]
    fn a_file_counts_only_as_it_was_written() {
        let place = tempdir().unwrap();
        let folder = backup_folder(place.path());
        let bytes = vec![7; BLOCK_BYTES + 5];
        let written = WrittenFile {
            digest: Sha256::digest(&bytes).into(),
            sheet_id: SheetId::from_bytes([1; 16]),
        };
        let mut altered = bytes.clone();
        altered[BLOCK_BYTES + 1] = 8;
        for (content, expected) in [(&bytes, Some(written)), (&altered, None)] {
            fs::write(place.path().join("a"), content).unwrap();
            let files = DiskFolderProvider
                .list_files(&folder, "", &[written])
                .unwrap();
            assert_eq!(files[0].written, expected);
        }
    }

    #[test]
    fn every_difference_to_what_was_written_is_noticed() {
        let place = tempdir().unwrap();
        let folder = backup_folder(place.path());
        let bytes = vec![7; 2 * BLOCK_BYTES + 5];
        let mut altered = bytes.clone();
        altered[BLOCK_BYTES + 1] = 8;
        let damaged = Err(BackupProblem::Damaged);
        for (content, expected) in [
            (bytes.clone(), Ok(())),
            (altered, damaged),
            (vec![7; bytes.len() - 1], damaged),
            (vec![7; bytes.len() + 1], damaged),
            (Vec::new(), damaged),
        ] {
            fs::write(place.path().join("a"), &content).unwrap();
            let checked = DiskFolderProvider.check_file(&folder, "a", &bytes);
            assert_eq!(checked, expected, "{}", content.len());
        }
    }

    /// Somebody swaps the file for one without an end.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_file_without_an_end_is_not_read_to_the_end() {
        let place = tempdir().unwrap();
        std::os::unix::fs::symlink("/dev/zero", place.path().join("a")).unwrap();
        let folder = backup_folder(place.path());
        let checked = DiskFolderProvider.check_file(&folder, "a", &[0; 100_000]);
        assert_eq!(checked, Err(BackupProblem::Damaged));
    }

    /// The end of the largest backup is not the end of this file.
    #[test]
    fn a_file_longer_than_any_backup_is_not_one_of_this_device() {
        let place = tempdir().unwrap();
        let folder = backup_folder(place.path());
        let file = File::create(place.path().join("a")).unwrap();
        let written = WrittenFile {
            digest: Sha256::digest(vec![0; MAX_FILE_BYTES]).into(),
            sheet_id: SheetId::from_bytes([1; 16]),
        };
        for (length, expected) in [(MAX_FILE_BYTES, Some(written)), (MAX_FILE_BYTES + 1, None)] {
            file.set_len(length as u64).unwrap();
            let files = DiskFolderProvider
                .list_files(&folder, "a", &[written])
                .unwrap();
            assert_eq!(files[0].written, expected, "{length}");
        }
    }

    /// `/dev/full` answers like a full disk.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_full_disk_is_recognised() {
        let mut full = File::options().write(true).open("/dev/full").unwrap();
        let error = full.write_all(b"one").unwrap_err();
        assert_eq!(to_problem(&error), BackupProblem::NoSpace);
    }

    #[test]
    fn only_files_with_the_prefix_are_listed() {
        let place = tempdir().unwrap();
        let folder = backup_folder(place.path());
        for name in ["own-1", "other-1", "own-2.part"] {
            fs::write(place.path().join(name), b"no backup").unwrap();
        }
        let mut files = DiskFolderProvider.list_files(&folder, "own-", &[]).unwrap();
        files.sort_by(|a, b| a.file_name.cmp(&b.file_name));
        let names: Vec<_> = files.iter().map(|file| file.file_name.as_str()).collect();
        assert_eq!(names, ["own-1", "own-2.part"]);
        assert!(files.iter().all(|file| file.written.is_none()));
    }

    #[test]
    fn a_full_disk_is_told_from_a_locked_one() {
        for (kind, problem) in [
            (ErrorKind::StorageFull, BackupProblem::NoSpace),
            (ErrorKind::QuotaExceeded, BackupProblem::NoSpace),
            (ErrorKind::PermissionDenied, BackupProblem::NotWritable),
            (ErrorKind::NotFound, BackupProblem::FolderGone),
        ] {
            assert_eq!(to_problem(&io::Error::from(kind)), problem);
        }
    }
}
