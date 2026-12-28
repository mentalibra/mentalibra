//! The folder of the backups, as the system this app runs on offers it.

use std::path::Path;

use mentalibra_household::backup_folder_provider::{BackupFolderProvider, FolderPicker};
use mentalibra_store::backup::BackupFolder;

/// So far only Windows and Android have a dialog here.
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

    #[cfg(target_os = "android")]
    fn pick_folder(&self) -> Option<BackupFolder> {
        android::pick_folder()
    }

    #[cfg(not(any(windows, target_os = "android")))]
    fn pick_folder(&self) -> Option<BackupFolder> {
        None
    }
}

/// Reads and writes the files in that folder. `household_folder` is where the
/// app keeps the household.
#[cfg(not(target_os = "android"))]
pub const fn folder_provider(_household_folder: &Path) -> impl BackupFolderProvider + 'static {
    mentalibra_household::backup_folder_provider::DiskFolderProvider
}

/// The same for Android, where no such folder has a path.
#[cfg(target_os = "android")]
pub fn folder_provider(household_folder: &Path) -> impl BackupFolderProvider + 'static {
    android::DocumentFolderProvider::new(household_folder)
}

/// See `Backups.kt`.
#[cfg(target_os = "android")]
pub mod android {
    use std::{fs, io::Read, path::Path};

    use jni::{
        JNIEnv,
        errors::Result as JniResult,
        objects::{JObject, JObjectArray, JString, JValue},
    };
    use mentalibra_household::backup_folder_provider::{BackupFolderProvider, DiskFolderProvider};
    use mentalibra_store::{
        backup::{BackupFolder, BackupProblem},
        backup_codec::MAX_FILE_BYTES,
    };

    use crate::android_bridge::AndroidBridge;

    static BRIDGE: AndroidBridge = AndroidBridge::new();

    /// One byte more, so that a longer file is still noticed.
    const LONGEST_COPY: i64 = MAX_FILE_BYTES as i64 + 1;

    /// Without this, there are no backups. `backups` is the Kotlin object.
    pub fn install_context(
        env: &JNIEnv<'_>,
        backups: &JObject<'_>,
        context: &JObject<'_>,
    ) -> JniResult<()> {
        BRIDGE.connect(env, backups, context)
    }

    pub fn pick_folder() -> Option<BackupFolder> {
        let answer = BRIDGE.call(|env, class, context| {
            let answer = env.call_static_method(
                class,
                "pickFolder",
                "(Landroid/content/Context;)[Ljava/lang/String;",
                &[JValue::Object(context)],
            )?;
            read_texts(env, answer.l()?)
        })??;
        let [location, display_name] = <[String; 2]>::try_from(answer).ok()?;
        Some(BackupFolder {
            location,
            display_name,
        })
    }

    /// Any app may offer the folder, so its files have no path. They come and
    /// go as copies in the cache, encrypted as they are.
    #[derive(Debug)]
    pub struct DocumentFolderProvider {
        cache: BackupFolder,
    }

    impl DocumentFolderProvider {
        pub fn new(household_folder: &Path) -> Self {
            let cache = household_folder.with_file_name("cache").join("backups");
            Self {
                cache: BackupFolder {
                    location: cache.to_string_lossy().into_owned(),
                    display_name: String::new(),
                },
            }
        }

        /// Where the copy lies. None is left from before.
        fn prepare_copy(&self, file_name: &str) -> Result<String, BackupProblem> {
            fs::create_dir_all(&self.cache.location).map_err(|_| BackupProblem::NoSpace)?;
            self.remove_copy(file_name);
            let path = Path::new(&self.cache.location).join(file_name);
            Ok(path.to_string_lossy().into_owned())
        }

        fn remove_copy(&self, file_name: &str) {
            // Most of the time there is none.
            let _ = DiskFolderProvider.delete_file(&self.cache, file_name);
        }
    }

    impl BackupFolderProvider for DocumentFolderProvider {
        fn list_names(&self, folder: &BackupFolder) -> Result<Vec<String>, BackupProblem> {
            let names = BRIDGE.call(|env, class, context| {
                let folder = env.new_string(&folder.location)?;
                let names = env.call_static_method(
                    class,
                    "listNames",
                    "(Landroid/content/Context;Ljava/lang/String;)[Ljava/lang/String;",
                    &[JValue::Object(context), JValue::Object(&folder)],
                )?;
                read_texts(env, names.l()?)
            });
            names.flatten().ok_or(BackupProblem::FolderGone)
        }

        fn open_file(
            &self,
            folder: &BackupFolder,
            file_name: &str,
        ) -> Result<Box<dyn Read>, BackupProblem> {
            let path = self.prepare_copy(file_name)?;
            let copied = to_result(BRIDGE.call(|env, class, context| {
                let folder = env.new_string(&folder.location)?;
                let name = env.new_string(file_name)?;
                let path = env.new_string(&path)?;
                env.call_static_method(
                    class,
                    "readFile",
                    "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;J)I",
                    &[
                        JValue::Object(context),
                        JValue::Object(&folder),
                        JValue::Object(&name),
                        JValue::Object(&path),
                        JValue::from(LONGEST_COPY),
                    ],
                )?
                .i()
            }));
            let opened = copied.and_then(|()| DiskFolderProvider.open_file(&self.cache, file_name));
            // Whoever has opened it still reads it to its end.
            self.remove_copy(file_name);
            opened
        }

        /// Not every app can rename a file, so it has its name from the start.
        /// If the phone goes out meanwhile, half a file stays. It never counts.
        fn write_file(
            &self,
            folder: &BackupFolder,
            file_name: &str,
            bytes: &[u8],
        ) -> Result<(), BackupProblem> {
            let path = self.prepare_copy(file_name)?;
            let written = DiskFolderProvider
                .write_file(&self.cache, file_name, bytes)
                .and_then(|()| {
                    to_result(BRIDGE.call(|env, class, context| {
                        let folder = env.new_string(&folder.location)?;
                        let name = env.new_string(file_name)?;
                        let path = env.new_string(&path)?;
                        env.call_static_method(
                            class,
                            "writeFile",
                            "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I",
                            &[
                                JValue::Object(context),
                                JValue::Object(&folder),
                                JValue::Object(&name),
                                JValue::Object(&path),
                            ],
                        )?
                        .i()
                    }))
                });
            self.remove_copy(file_name);
            written
        }

        fn delete_file(&self, folder: &BackupFolder, file_name: &str) -> Result<(), BackupProblem> {
            to_result(BRIDGE.call(|env, class, context| {
                let folder = env.new_string(&folder.location)?;
                let name = env.new_string(file_name)?;
                env.call_static_method(
                    class,
                    "deleteFile",
                    "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)I",
                    &[
                        JValue::Object(context),
                        JValue::Object(&folder),
                        JValue::Object(&name),
                    ],
                )?
                .i()
            }))
        }
    }

    /// The numbers are the ones in `Backups.kt`.
    const fn to_result(outcome: Option<i32>) -> Result<(), BackupProblem> {
        match outcome {
            Some(0) => Ok(()),
            Some(1) => Err(BackupProblem::FolderGone),
            Some(2) => Err(BackupProblem::NoSpace),
            _ => Err(BackupProblem::NotWritable),
        }
    }

    fn read_texts(env: &mut JNIEnv<'_>, texts: JObject<'_>) -> JniResult<Option<Vec<String>>> {
        if texts.is_null() {
            return Ok(None);
        }
        let texts = JObjectArray::from(texts);
        let mut read = Vec::new();
        for index in 0..env.get_array_length(&texts)? {
            let text = env.get_object_array_element(&texts, index)?;
            let text = env.auto_local(JString::from(text));
            read.push(String::from(env.get_string(&text)?));
        }
        Ok(Some(read))
    }
}
