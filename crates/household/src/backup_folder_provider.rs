//! The folder the backups go to.

use std::{
    fmt,
    fs::{self, File},
    io::{self, ErrorKind, Read, Write},
    path::{Path, PathBuf},
};

use mentalibra_store::{
    backup::{BackupFolder, BackupProblem},
    backup_codec::{BackupCodec, START_BYTES},
};

use crate::backup_rules::BackupFileInfo;

/// Ends the name of a file that is still being written. Programs that sync a
/// folder leave such files alone.
pub const UNFINISHED: &str = ".part";

/// Lets the person choose a folder with the dialog of the system.
pub trait FolderPicker: fmt::Debug + Send + Sync {
    /// `None` if they changed their mind.
    fn pick_folder(&self) -> Option<BackupFolder>;
}

/// Reads and writes the files in that folder.
#[derive(Debug)]
pub struct BackupFolderProvider;

impl BackupFolderProvider {
    /// Writes a new file. It gets its name once all of it lies safely on the
    /// disk, so that nobody ever sees half of it.
    pub fn write_file(
        folder: &BackupFolder,
        file_name: &str,
        bytes: &[u8],
    ) -> Result<(), BackupProblem> {
        let path = find_path(folder, file_name)?;
        if path.exists() {
            return Err(BackupProblem::NotWritable);
        }
        let unfinished = path.with_added_extension(&UNFINISHED[1..]);
        let written = write_and_rename(&unfinished, &path, bytes);
        if written.is_err() {
            // Half a file would only take up space, which may be what is missing.
            drop(fs::remove_file(&unfinished));
        }
        written.map_err(|error| to_problem(&error))
    }

    pub fn read_file(folder: &BackupFolder, file_name: &str) -> Result<Vec<u8>, BackupProblem> {
        fs::read(find_path(folder, file_name)?).map_err(|error| to_problem(&error))
    }

    /// The files whose name begins like this.
    pub fn list_files(
        folder: &BackupFolder,
        prefix: &str,
    ) -> Result<Vec<BackupFileInfo>, BackupProblem> {
        let entries = fs::read_dir(&folder.location).map_err(|error| to_problem(&error))?;
        let names = entries.filter_map(|entry| entry.ok()?.file_name().into_string().ok());
        Ok(names
            .filter(|name| name.starts_with(prefix))
            .map(|file_name| BackupFileInfo {
                sheet_id: read_start(&Path::new(&folder.location).join(&file_name))
                    .ok()
                    .and_then(|start| BackupCodec::decode_sheet_id(&start)),
                file_name,
            })
            .collect())
    }

    pub fn delete_file(folder: &BackupFolder, file_name: &str) -> Result<(), BackupProblem> {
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

fn write_and_rename(unfinished: &Path, path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(unfinished)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(unfinished, path)
}

fn read_start(path: &Path) -> io::Result<Vec<u8>> {
    let mut start = Vec::with_capacity(START_BYTES);
    File::open(path)?
        .take(START_BYTES as u64)
        .read_to_end(&mut start)?;
    Ok(start)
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
    use tempfile::tempdir;

    use super::{test_data::backup_folder, *};

    #[test]
    fn a_file_is_complete_or_not_there() {
        let place = tempdir().unwrap();
        let folder = backup_folder(place.path());
        BackupFolderProvider::write_file(&folder, "a", b"one").unwrap();
        let read = BackupFolderProvider::read_file(&folder, "a");
        assert_eq!(read, Ok(b"one".to_vec()));
        let again = BackupFolderProvider::write_file(&folder, "a", b"two");
        assert_eq!(again, Err(BackupProblem::NotWritable), "never replaced");
        let read = BackupFolderProvider::read_file(&folder, "a");
        assert_eq!(read, Ok(b"one".to_vec()));

        // Something else is in the way of the unfinished file.
        fs::create_dir(place.path().join("b.part")).unwrap();
        let written = BackupFolderProvider::write_file(&folder, "b", b"one");
        assert_eq!(written, Err(BackupProblem::NotWritable));
        assert!(!place.path().join("b").exists());

        BackupFolderProvider::delete_file(&folder, "a").unwrap();
        let names = BackupFolderProvider::list_files(&folder, "a");
        assert_eq!(names, Ok(Vec::new()));
    }

    #[test]
    fn a_missing_folder_is_not_created() {
        let place = tempdir().unwrap();
        let folder = backup_folder(&place.path().join("usb"));
        let gone = BackupProblem::FolderGone;
        let written = BackupFolderProvider::write_file(&folder, "a", b"one");
        assert_eq!(written, Err(gone));
        assert_eq!(BackupFolderProvider::read_file(&folder, "a"), Err(gone));
        assert_eq!(BackupFolderProvider::list_files(&folder, "a"), Err(gone));
        assert_eq!(BackupFolderProvider::delete_file(&folder, "a"), Err(gone));
        assert!(!place.path().join("usb").exists());
    }

    #[test]
    fn only_files_with_the_prefix_are_listed() {
        let place = tempdir().unwrap();
        let folder = backup_folder(place.path());
        for name in ["own-1", "other-1", "own-2.part"] {
            fs::write(place.path().join(name), b"no backup").unwrap();
        }
        let mut files = BackupFolderProvider::list_files(&folder, "own-").unwrap();
        files.sort_by(|a, b| a.file_name.cmp(&b.file_name));
        let names: Vec<_> = files.iter().map(|file| file.file_name.as_str()).collect();
        assert_eq!(names, ["own-1", "own-2.part"]);
        assert!(files.iter().all(|file| file.sheet_id.is_none()));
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
