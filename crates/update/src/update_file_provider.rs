//! Keeps the record and the downloaded package on this device.

use std::{
    fs::{self, File, TryLockError},
    io,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use crate::{
    package_digest::PackageDigest,
    release::{DownloadedPackage, Platform},
    update::{USUAL_PREFERENCES, UpdateRecord},
};

const RECORD: &str = "record.json";
const RECORD_LOCK: &str = "record.lock";
const BUSY: &str = "busy.lock";

/// Nothing here is encrypted. It has to be readable before a household opens,
/// and says nothing about one.
#[derive(Debug)]
pub struct UpdateFileProvider {
    folder: PathBuf,
    /// Held from reading a record to replacing it.
    changing: Mutex<()>,
}

impl UpdateFileProvider {
    pub fn new(folder: &Path) -> Self {
        Self {
            folder: folder.to_owned(),
            changing: Mutex::default(),
        }
    }

    /// Also the place for whatever else only updates need.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// A missing or broken record counts as a fresh start.
    pub fn read_record(&self) -> UpdateRecord {
        fs::read(self.folder.join(RECORD))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or(UpdateRecord {
                preferences: USUAL_PREFERENCES,
                last_check_at: None,
                last_success_at: None,
                newest: None,
                signed: None,
                is_ready: false,
                announced_version: None,
                attempted_version: None,
                is_unattended: false,
                is_installing: false,
                problem: None,
            })
    }

    /// Nobody else changes the record in between, no other running app either.
    pub fn change_record(&self, change: impl FnOnce(&mut UpdateRecord)) -> io::Result<()> {
        let _changing = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        let file = self.open_lock(RECORD_LOCK)?;
        let answer = file.lock().map_err(TryLockError::Error);
        let _device = Self::keep_if_locked(file, answer)?;
        let mut record = self.read_record();
        change(&mut record);
        let part = self.folder.join(format!("{RECORD}.part"));
        fs::write(&part, serde_json::to_vec(&record)?)?;
        fs::rename(part, self.folder.join(RECORD))
    }

    /// Keeps every other running app away from the package until the guard is
    /// gone. `None` if one of them is at work.
    pub fn try_lock(&self) -> io::Result<Option<File>> {
        let file = self.open_lock(BUSY)?;
        let answer = file.try_lock();
        Self::keep_if_locked(file, answer)
    }

    fn open_lock(&self, name: &str) -> io::Result<File> {
        fs::create_dir_all(&self.folder)?;
        File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.folder.join(name))
    }

    fn keep_if_locked(file: File, answer: Result<(), TryLockError>) -> io::Result<Option<File>> {
        match answer {
            Ok(()) => Ok(Some(file)),
            Err(TryLockError::WouldBlock) => Ok(None),
            // Android cannot do this, but never runs an app twice either.
            Err(TryLockError::Error(error)) if error.kind() == io::ErrorKind::Unsupported => {
                Ok(Some(file))
            }
            Err(TryLockError::Error(error)) => Err(error),
        }
    }

    /// Where a package waits until it was checked. It is never installed from
    /// there.
    pub fn download_path(&self) -> PathBuf {
        self.folder.join("update.part")
    }

    /// Call only after the package was checked.
    pub fn keep_download(&self, platform: Platform) -> io::Result<()> {
        fs::rename(self.download_path(), self.package_path(platform))
    }

    /// The name is ours. Nothing from outside decides where a file goes.
    pub fn package_path(&self, platform: Platform) -> PathBuf {
        self.folder.join(match platform {
            Platform::Android => "update.apk",
            Platform::Windows => "update.exe",
        })
    }

    /// Reads all of it again, so it tells what is there now.
    pub fn read_package(&self, platform: Platform) -> io::Result<DownloadedPackage> {
        let path = self.package_path(platform);
        let mut digest = PackageDigest::default();
        io::copy(&mut File::open(&path)?, &mut digest)?;
        Ok(digest.describe(path))
    }

    /// Also what is left of a download that was cut off.
    pub fn delete_package(&self, platform: Platform) {
        let _ = fs::remove_file(self.download_path());
        let _ = fs::remove_file(self.package_path(platform));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_data::{NEW, fresh_record, package_bytes, release};

    fn files() -> (tempfile::TempDir, UpdateFileProvider) {
        let folder = tempfile::tempdir().unwrap();
        let files = UpdateFileProvider::new(&folder.path().join("updates"));
        (folder, files)
    }

    #[test]
    fn starts_fresh_without_a_record_or_with_a_broken_one() {
        let (folder, files) = files();
        assert_eq!(files.read_record(), fresh_record());
        fs::create_dir(folder.path().join("updates")).unwrap();
        fs::write(folder.path().join("updates/record.json"), "{").unwrap();
        assert_eq!(files.read_record(), fresh_record());
    }

    #[test]
    fn keeps_what_was_changed() {
        let (folder, files) = files();
        files
            .change_record(|record| record.preferences.is_automatic = false)
            .unwrap();
        files
            .change_record(|record| record.newest = Some(release(NEW)))
            .unwrap();
        let record = UpdateFileProvider::new(&folder.path().join("updates")).read_record();
        assert!(!record.preferences.is_automatic);
        assert_eq!(record.newest, Some(release(NEW)));
    }

    #[test]
    fn tells_if_a_record_cannot_be_kept() {
        let (folder, files) = files();
        fs::write(folder.path().join("updates"), "in the way").unwrap();
        assert!(files.change_record(|_| ()).is_err());
    }

    #[test]
    fn describes_the_package_as_it_is() {
        let (folder, files) = files();
        assert!(files.read_package(Platform::Android).is_err());
        fs::create_dir(folder.path().join("updates")).unwrap();
        for (platform, name) in [
            (Platform::Android, "update.apk"),
            (Platform::Windows, "update.exe"),
        ] {
            let path = folder.path().join("updates").join(name);
            assert_eq!(files.package_path(platform), path);
            fs::write(&path, package_bytes(NEW)).unwrap();
            let package = &release(NEW).packages[0];
            assert_eq!(
                files.read_package(platform).unwrap(),
                DownloadedPackage {
                    path: path.clone(),
                    size: package.size,
                    sha256: package.sha256.clone(),
                }
            );
            files.delete_package(platform);
            assert!(!path.exists());
            files.delete_package(platform);
        }
    }

    #[test]
    fn only_one_app_works_on_the_package() {
        let (folder, files) = files();
        let other = UpdateFileProvider::new(&folder.path().join("updates"));
        let busy = files.try_lock().unwrap();
        assert!(busy.is_some());
        assert!(other.try_lock().unwrap().is_none());
        drop(busy);
        assert!(other.try_lock().unwrap().is_some());
    }

    #[test]
    fn tells_if_it_cannot_lock() {
        let (folder, files) = files();
        fs::write(folder.path().join("updates"), "in the way").unwrap();
        assert!(files.try_lock().is_err());
    }

    #[test]
    fn keeps_a_download_under_the_name_of_its_platform() {
        let (folder, files) = files();
        fs::create_dir(folder.path().join("updates")).unwrap();
        fs::write(files.download_path(), "package").unwrap();
        assert!(!files.package_path(Platform::Windows).exists());
        files.keep_download(Platform::Windows).unwrap();
        assert!(files.package_path(Platform::Windows).exists());
        assert!(!files.download_path().exists());
        assert!(files.keep_download(Platform::Windows).is_err());
    }

    #[test]
    fn cleans_up_a_download_that_was_cut_off() {
        let (folder, files) = files();
        fs::create_dir(folder.path().join("updates")).unwrap();
        let part = folder.path().join("updates/update.part");
        fs::write(&part, "half").unwrap();
        files.delete_package(Platform::Android);
        assert!(!part.exists());
    }

    /// Two windows on a computer are two processes with the same files.
    #[test]
    fn waits_until_another_window_has_changed_the_record() {
        let (_folder, files) = files();
        let other_window = files.open_lock(RECORD_LOCK).unwrap();
        other_window.lock().unwrap();
        std::thread::scope(|scope| {
            let change = scope.spawn(|| files.change_record(|record| record.is_ready = true));
            std::thread::sleep(std::time::Duration::from_millis(100));
            assert!(!files.read_record().is_ready);
            other_window.unlock().unwrap();
            change.join().unwrap().unwrap();
        });
        assert!(files.read_record().is_ready);
    }

    #[test]
    fn needs_a_lock_only_where_the_system_has_one() {
        let answer = |kind: io::ErrorKind| {
            let file = tempfile::tempfile().unwrap();
            UpdateFileProvider::keep_if_locked(file, Err(TryLockError::Error(kind.into())))
        };
        assert!(answer(io::ErrorKind::Unsupported).unwrap().is_some());
        assert!(answer(io::ErrorKind::PermissionDenied).is_err());
    }
}
