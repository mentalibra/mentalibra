//! The encrypted files of the household on this device.
//!
//! ```text
//! <folder>/keyring               format (1) nonce (24) ciphertext
//! <folder>/notices               format (1) nonce (24) ciphertext
//! <folder>/devices               format (1) nonce (24) ciphertext
//! <folder>/decisions             format (1) nonce (24) ciphertext
//! <folder>/reminders             format (1) nonce (24) ciphertext
//! <folder>/wake                  format (1) nonce (24) ciphertext
//! <folder>/backups               format (1) nonce (24) ciphertext
//! <folder>/areas/<area id>.area  format (1) area id (16) key version (4)
//!                                nonce (24) ciphertext
//! <folder>/areas/<area id>.area.damaged, .damaged2, ...
//!                                what could not be opened
//! ```

use std::{
    fs::{self, File},
    io::{self, ErrorKind, Read, Write},
    path::{Path, PathBuf},
};

use mentalibra_core::household::{AreaId, StoreProblem};

use crate::keys::{EncryptedArea, ProtectedBlob};

/// What was found in place of the keyring file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyringFile {
    Found(ProtectedBlob),
    /// No household was founded or joined on this device yet.
    Missing,
    /// There is a file, so this must never be taken for a fresh start.
    Unreadable(StoreProblem),
}

/// Reads and writes encrypted files. Never sees anything readable.
#[derive(Debug, Clone)]
pub struct HouseholdFileProvider {
    folder: PathBuf,
}

impl HouseholdFileProvider {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
        }
    }

    /// Replaces the file of the area.
    pub fn write_area_file(&self, area: &EncryptedArea) -> io::Result<()> {
        let content = [
            &[area.format][..],
            &area.area_id.to_bytes(),
            &area.key_version.to_be_bytes(),
            &area.nonce,
            &area.ciphertext,
        ];
        replace_file(&self.area_path(area.area_id), &content.concat())
    }

    /// The file of the area.
    pub fn read_area_file(&self, area_id: AreaId) -> Result<EncryptedArea, StoreProblem> {
        match fs::read(self.area_path(area_id)) {
            Ok(bytes) => parse_area(&bytes).ok_or(StoreProblem::AreaDamaged(area_id)),
            Err(error) if error.kind() == ErrorKind::NotFound => {
                Err(StoreProblem::AreaMissing(area_id))
            }
            Err(_) => Err(StoreProblem::AreaUnreadable(area_id)),
        }
    }

    /// Gives a damaged file of an area another name, so that a new one can
    /// take its place. A file that cannot even be read stays: that may pass.
    /// So does every file that was set aside before.
    pub fn set_area_file_aside(&self, area_id: AreaId) -> io::Result<()> {
        let path = self.area_path(area_id);
        File::open(&path)?.read_to_end(&mut Vec::new())?;
        let names = std::iter::once("damaged".to_owned())
            .chain((2..=99).map(|number| format!("damaged{number}")));
        let mut free = names
            .map(|name| path.with_added_extension(name))
            .filter(|aside| !aside.exists());
        let aside = free.next().ok_or(ErrorKind::AlreadyExists)?;
        fs::rename(&path, aside)
    }

    /// Replaces the keyring file.
    pub fn write_keyring_file(&self, blob: &ProtectedBlob) -> io::Result<()> {
        let content = [&[blob.format][..], &blob.nonce, &blob.ciphertext];
        replace_file(&self.keyring_path(), &content.concat())
    }

    /// The keyring file, if there is one.
    pub fn read_keyring_file(&self) -> KeyringFile {
        match fs::read(self.keyring_path()) {
            Ok(bytes) => parse_blob(&bytes).map_or(
                KeyringFile::Unreadable(StoreProblem::KeyringDamaged),
                KeyringFile::Found,
            ),
            Err(error) if error.kind() == ErrorKind::NotFound => KeyringFile::Missing,
            Err(_) => KeyringFile::Unreadable(StoreProblem::KeyringDamaged),
        }
    }

    /// Replaces the file of what "Today" has shown on this device.
    pub fn write_notices_file(&self, blob: &ProtectedBlob) -> io::Result<()> {
        let content = [&[blob.format][..], &blob.nonce, &blob.ciphertext];
        replace_file(&self.notices_path(), &content.concat())
    }

    /// That file, if there is one and it can be parsed.
    pub fn read_notices_file(&self) -> Option<ProtectedBlob> {
        parse_blob(&fs::read(self.notices_path()).ok()?)
    }

    /// Replaces the file of the device log.
    pub fn write_device_log_file(&self, blob: &ProtectedBlob) -> io::Result<()> {
        self.write_blob("devices", blob)
    }

    /// The file of the device log.
    pub fn read_device_log_file(&self) -> Result<ProtectedBlob, StoreProblem> {
        self.read_blob("devices")?
            .ok_or(StoreProblem::DeviceLogMissing)
    }

    /// Replaces the file of the answers about disputed removals.
    pub fn write_decisions_file(&self, blob: &ProtectedBlob) -> io::Result<()> {
        self.write_blob("decisions", blob)
    }

    /// That file, or `None` if nothing was answered on this device yet.
    pub fn read_decisions_file(&self) -> Result<Option<ProtectedBlob>, StoreProblem> {
        self.read_blob("decisions")
    }

    /// Replaces the file of what this device remembers of its backups.
    pub fn write_backups_file(&self, blob: &ProtectedBlob) -> io::Result<()> {
        self.write_blob("backups", blob)
    }

    /// That file, if there is one and it can be parsed.
    pub fn read_backups_file(&self) -> Option<ProtectedBlob> {
        parse_blob(&fs::read(self.folder.join("backups")).ok()?)
    }

    /// Replaces the file of what this device knows about reminders.
    pub fn write_reminders_file(&self, blob: &ProtectedBlob) -> io::Result<()> {
        self.write_blob("reminders", blob)
    }

    /// That file, or `None` if there is none or it is damaged. An error may
    /// pass.
    pub fn read_reminders_file(&self) -> io::Result<Option<ProtectedBlob>> {
        match fs::read(self.folder.join("reminders")) {
            Ok(bytes) => Ok(parse_blob(&bytes)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Removes that file, and what a crash while writing has left. Both may
    /// be gone already.
    pub fn remove_reminders_file(&self) -> io::Result<()> {
        let path = self.folder.join("reminders");
        // Tries both before it tells of the first error.
        let removed = [path.clone(), find_new_path(&path)].map(fs::remove_file);
        let is_real = |error: &io::Error| error.kind() != ErrorKind::NotFound;
        let error = removed.into_iter().filter_map(Result::err).find(is_real);
        error.map_or(Ok(()), Err)
    }

    /// Replaces the file of the numbers that wake endpoints had.
    pub fn write_wake_numbers_file(&self, blob: &ProtectedBlob) -> io::Result<()> {
        self.write_blob("wake", blob)
    }

    /// That file, if there is one and it can be parsed.
    pub fn read_wake_numbers_file(&self) -> Option<ProtectedBlob> {
        parse_blob(&fs::read(self.folder.join("wake")).ok()?)
    }

    fn write_blob(&self, name: &str, blob: &ProtectedBlob) -> io::Result<()> {
        let content = [&[blob.format][..], &blob.nonce, &blob.ciphertext];
        replace_file(&self.folder.join(name), &content.concat())
    }

    fn read_blob(&self, name: &str) -> Result<Option<ProtectedBlob>, StoreProblem> {
        match fs::read(self.folder.join(name)) {
            Ok(bytes) => parse_blob(&bytes)
                .map(Some)
                .ok_or(StoreProblem::DeviceLogDamaged),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(_) => Err(StoreProblem::DeviceLogDamaged),
        }
    }

    fn notices_path(&self) -> PathBuf {
        self.folder.join("notices")
    }

    fn keyring_path(&self) -> PathBuf {
        self.folder.join("keyring")
    }

    fn area_path(&self, area_id: AreaId) -> PathBuf {
        self.folder.join("areas").join(format!("{area_id}.area"))
    }
}

fn find_new_path(path: &Path) -> PathBuf {
    path.with_added_extension("new")
}

/// Writes a file next to `path` and renames it, so that a crash leaves either
/// the old or the new content, never half of it.
fn replace_file(path: &Path, content: &[u8]) -> io::Result<()> {
    let folder = path.parent().expect("every file here lies in a folder");
    fs::create_dir_all(folder)?;
    let new_path = find_new_path(path);
    let mut file = File::create(&new_path)?;
    file.write_all(content)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&new_path, path)?;
    // On Linux and Android, the new name is only safe once the folder is.
    #[cfg(unix)]
    File::open(folder)?.sync_all()?;
    Ok(())
}

fn parse_blob(bytes: &[u8]) -> Option<ProtectedBlob> {
    let (format, rest) = bytes.split_first()?;
    let (nonce, ciphertext) = rest.split_first_chunk()?;
    Some(ProtectedBlob {
        format: *format,
        nonce: *nonce,
        ciphertext: ciphertext.to_vec(),
    })
}

fn parse_area(bytes: &[u8]) -> Option<EncryptedArea> {
    let (format, rest) = bytes.split_first()?;
    let (area_id, rest) = rest.split_first_chunk()?;
    let (key_version, rest) = rest.split_first_chunk()?;
    let (nonce, ciphertext) = rest.split_first_chunk()?;
    Some(EncryptedArea {
        format: *format,
        area_id: AreaId::from_bytes(*area_id),
        key_version: u32::from_be_bytes(*key_version),
        nonce: *nonce,
        ciphertext: ciphertext.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use tempfile::{TempDir, tempdir};

    use super::*;

    fn files() -> (TempDir, HouseholdFileProvider) {
        let folder = tempdir().unwrap();
        // A folder that does not exist yet, as on the first start.
        let files = HouseholdFileProvider::new(folder.path().join("household"));
        (folder, files)
    }

    fn blob(content: u8) -> ProtectedBlob {
        ProtectedBlob {
            format: 1,
            nonce: [content; 24],
            ciphertext: vec![content; 40],
        }
    }

    fn area(number: u8) -> EncryptedArea {
        EncryptedArea {
            format: 1,
            area_id: AreaId::from_bytes([number; 16]),
            key_version: 0x0102_0304,
            nonce: [number + 1; 24],
            ciphertext: vec![number + 2; 40],
        }
    }

    #[test]
    fn empty_folder_holds_nothing() {
        let (_folder, files) = files();
        let id = area(1).area_id;
        assert_eq!(files.read_keyring_file(), KeyringFile::Missing);
        assert_eq!(files.read_area_file(id), Err(StoreProblem::AreaMissing(id)));
    }

    #[test]
    fn written_files_are_read_back_and_replaced() {
        let (_folder, files) = files();
        for content in [1, 2] {
            files.write_keyring_file(&blob(content)).unwrap();
            assert_eq!(files.read_keyring_file(), KeyringFile::Found(blob(content)));
        }
        let mut changed = area(1);
        for version in [1, 0x0102_0304] {
            changed.key_version = version;
            files.write_area_file(&changed).unwrap();
            files.write_area_file(&area(5)).unwrap();
            assert_eq!(files.read_area_file(changed.area_id), Ok(changed.clone()));
            assert_eq!(files.read_area_file(area(5).area_id), Ok(area(5)));
        }
    }

    #[test]
    fn a_damaged_file_is_kept_under_another_name() {
        let (_folder, files) = files();
        let id = area(1).area_id;
        assert!(files.set_area_file_aside(id).is_err(), "there is none");
        files.write_area_file(&area(1)).unwrap();
        let content = fs::read(files.area_path(id)).unwrap();
        files.set_area_file_aside(id).unwrap();
        assert_eq!(files.read_area_file(id), Err(StoreProblem::AreaMissing(id)));
        let aside = files.area_path(id).with_added_extension("damaged");
        assert_eq!(fs::read(aside).unwrap(), content);
    }

    #[test]
    fn what_cannot_be_read_stays_where_it_is() {
        let (_folder, files) = files();
        let id = area(1).area_id;
        // A folder in its place fails to be read, like a locked file.
        fs::create_dir_all(files.area_path(id)).unwrap();
        assert!(files.set_area_file_aside(id).is_err());
        assert!(files.area_path(id).exists());
    }

    #[test]
    fn no_temporary_file_is_left_behind() {
        let (_folder, files) = files();
        files.write_keyring_file(&blob(1)).unwrap();
        files.write_area_file(&area(1)).unwrap();
        let names = |folder: &Path| -> Vec<_> {
            fs::read_dir(folder)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect()
        };
        let mut top = names(&files.folder);
        top.sort();
        assert_eq!(top, ["areas", "keyring"]);
        assert_eq!(
            names(&files.folder.join("areas")),
            [format!("{}.area", area(1).area_id)]
        );
    }

    #[test]
    fn interrupted_write_keeps_the_old_file() {
        let (_folder, files) = files();
        files.write_keyring_file(&blob(1)).unwrap();
        // What a crash while writing leaves behind.
        fs::write(files.folder.join("keyring.new"), b"half").unwrap();
        assert_eq!(files.read_keyring_file(), KeyringFile::Found(blob(1)));
        files.write_keyring_file(&blob(2)).unwrap();
        assert_eq!(files.read_keyring_file(), KeyringFile::Found(blob(2)));
    }

    #[test]
    fn too_short_files_are_damaged() {
        let (_folder, files) = files();
        let id = area(1).area_id;
        files.write_keyring_file(&blob(1)).unwrap();
        files.write_area_file(&area(1)).unwrap();
        for length in [0, 1, 24] {
            fs::write(files.keyring_path(), vec![1; length]).unwrap();
            assert_eq!(
                files.read_keyring_file(),
                KeyringFile::Unreadable(StoreProblem::KeyringDamaged),
                "{length} bytes"
            );
        }
        for length in [0, 1, 17, 21, 44] {
            fs::write(files.area_path(id), vec![1; length]).unwrap();
            assert_eq!(
                files.read_area_file(id),
                Err(StoreProblem::AreaDamaged(id)),
                "{length} bytes"
            );
        }
    }

    #[test]
    fn what_was_set_aside_before_stays() {
        let (_folder, files) = files();
        let id = area(1).area_id;
        let names = ["damaged", "damaged2", "damaged3"];
        for name in names {
            files.write_area_file(&area(1)).unwrap();
            fs::write(files.area_path(id), name).unwrap();
            files.set_area_file_aside(id).unwrap();
        }
        for name in names {
            let aside = files.area_path(id).with_added_extension(name);
            assert_eq!(fs::read(aside).unwrap(), name.as_bytes());
        }
    }

    #[test]
    fn unreadable_is_not_missing() {
        let (_folder, files) = files();
        let id = area(1).area_id;
        // A folder in place of the file cannot be read as a file.
        fs::create_dir_all(files.keyring_path()).unwrap();
        fs::create_dir_all(files.area_path(id)).unwrap();
        assert_eq!(
            files.read_keyring_file(),
            KeyringFile::Unreadable(StoreProblem::KeyringDamaged)
        );
        let unreadable = Err(StoreProblem::AreaUnreadable(id));
        assert_eq!(files.read_area_file(id), unreadable);
    }
}
