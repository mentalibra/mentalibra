//! The dialog of the system for choosing a folder.

use mentalibra_household::backup_folder_provider::FolderPicker;
use mentalibra_store::backup::BackupFolder;

/// So far only Windows has one here.
#[derive(Debug)]
pub struct SystemFolderDialog;

impl FolderPicker for SystemFolderDialog {
    #[cfg(windows)]
    fn pick_folder(&self) -> Option<BackupFolder> {
        let mut dialog = rfd::FileDialog::new();
        if let Some(window) = crate::sync::find_window() {
            dialog = dialog.set_parent(&window);
        }
        let folder = dialog.pick_folder()?;
        let display_name = match folder.file_name() {
            Some(name) => name.to_string_lossy().into_owned(),
            // A whole drive, for example a USB stick.
            None => folder.to_string_lossy().into_owned(),
        };
        Some(BackupFolder {
            location: folder.into_os_string().into_string().ok()?,
            display_name,
        })
    }

    #[cfg(not(windows))]
    fn pick_folder(&self) -> Option<BackupFolder> {
        None
    }
}
