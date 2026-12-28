//! Which app this is, and how the system it runs on installs another one.

use std::{
    path::Path,
    sync::{Arc, Mutex, OnceLock},
};

use mentalibra_update::{
    app_build_provider::AppBuildProvider,
    app_updates::AppUpdates,
    release::{AppBuild, Platform, ReleaseChannel},
    release_provider::ReleaseProvider,
    release_verifier::ReleaseVerifier,
    update_file_provider::UpdateFileProvider,
    update_interactors::UpdateInteractors,
};
use tauri::{AppHandle, Manager};

#[cfg(target_os = "android")]
use android::AndroidUpdates as UpdateSystem;
#[cfg(not(target_os = "android"))]
use desktop::DesktopUpdates as UpdateSystem;
#[cfg(desktop)]
pub use desktop::look_in_background;
#[cfg(windows)]
pub use desktop::windows::finish_at_start;

use crate::reminder_system::ReminderSystem;

/// Where the project publishes.
const RELEASES: &str = "https://github.com/mentalibra/mentalibra/releases";

/// The public key of the project. The release pipeline sets it, and nobody
/// else can sign an update for this app.
const PUBLIC_KEY: Option<&str> = option_env!("MENTALIBRA_UPDATE_KEY");

static UPDATES: OnceLock<UpdateInteractors> = OnceLock::new();

/// What the release pipeline has built into this app.
#[derive(Debug)]
pub struct BuiltApp;

impl AppBuildProvider for BuiltApp {
    fn read_build(&self) -> AppBuild {
        AppBuild {
            version: option_env!("MENTALIBRA_VERSION")
                .unwrap_or(env!("CARGO_PKG_VERSION"))
                .into(),
            channel: choose_channel(option_env!("MENTALIBRA_CHANNEL"), PUBLIC_KEY),
            platform: match cfg!(target_os = "android") {
                true => Platform::Android,
                false => Platform::Windows,
            },
        }
    }
}

/// Without a key no update could be checked.
fn choose_channel(name: Option<&str>, public_key: Option<&str>) -> Option<ReleaseChannel> {
    public_key.filter(|key| !key.is_empty())?;
    match name? {
        "nightly" => Some(ReleaseChannel::Nightly),
        "stable" => Some(ReleaseChannel::Stable),
        _ => None,
    }
}

/// The updates of this process, kept next to the household.
pub fn shared_updates(app: &AppHandle) -> &'static UpdateInteractors {
    UPDATES.get_or_init(|| {
        let folder = app
            .path()
            .app_local_data_dir()
            .expect("the system names a folder for app data");
        create_updates(&folder)
    })
}

/// The same for whoever knows the folder without Tauri.
#[cfg(any(windows, target_os = "android"))]
pub fn updates_in(data_folder: &Path) -> &'static UpdateInteractors {
    UPDATES.get_or_init(|| create_updates(data_folder))
}

fn create_updates(data_folder: &Path) -> UpdateInteractors {
    let system = Arc::new(UpdateSystem);
    UpdateInteractors {
        updates: AppUpdates {
            releases: ReleaseProvider::new(RELEASES),
            verifier: ReleaseVerifier::new(PUBLIC_KEY.unwrap_or_default()),
            files: UpdateFileProvider::new(&data_folder.join("updates")),
        },
        build: Arc::new(BuiltApp),
        connection: system.clone(),
        installer: system,
        notifications: Arc::new(ReminderSystem::default()),
        busy: Mutex::default(),
    }
}

/// See `Updates.kt`.
#[cfg(target_os = "android")]
pub mod android {
    use std::path::Path;

    use jni::{
        JNIEnv,
        errors::Result,
        objects::{JObject, JValue},
    };
    use mentalibra_update::{
        connection_provider::ConnectionProvider,
        installer_provider::InstallerProvider,
        update::{Connection, InstallAccess, InstallOutcome, UpdateProblem},
    };

    use crate::android_bridge::AndroidBridge;

    static BRIDGE: AndroidBridge = AndroidBridge::new();

    /// Without this, nothing is downloaded or installed. `updates` is the
    /// Kotlin object.
    pub fn install_context(
        env: &JNIEnv<'_>,
        updates: &JObject<'_>,
        context: &JObject<'_>,
    ) -> Result<()> {
        BRIDGE.connect(env, updates, context)
    }

    #[derive(Debug)]
    pub struct AndroidUpdates;

    impl ConnectionProvider for AndroidUpdates {
        /// The numbers are the ones in `Updates.kt`.
        fn read_connection(&self) -> Connection {
            match read_number("readConnection") {
                Some(0) => Connection::Unmetered,
                Some(1) => Connection::Metered,
                _ => Connection::Offline,
            }
        }
    }

    impl InstallerProvider for AndroidUpdates {
        fn read_access(&self) -> InstallAccess {
            match read_number("readAccess") {
                Some(0) => InstallAccess::Silent,
                Some(1) => InstallAccess::WithQuestion,
                _ => InstallAccess::NotAllowed,
            }
        }

        fn install(&self, package: &Path, may_ask: bool) -> InstallOutcome {
            let outcome = BRIDGE.call(|env, class, context| {
                let package = env.new_string(package.to_string_lossy())?;
                env.call_static_method(
                    class,
                    "install",
                    "(Landroid/content/Context;Ljava/lang/String;Z)I",
                    &[
                        JValue::Object(context),
                        JValue::Object(&package),
                        JValue::from(may_ask),
                    ],
                )?
                .i()
            });
            match outcome {
                Some(0) => InstallOutcome::Installing,
                Some(1) => InstallOutcome::NotAllowed,
                Some(2) => InstallOutcome::NeedsAnswer,
                Some(4) => InstallOutcome::Asking,
                _ => InstallOutcome::Failed(UpdateProblem::NotInstalled),
            }
        }
    }

    fn read_number(method: &str) -> Option<i32> {
        BRIDGE.call(|env, class, context| {
            let context = JValue::Object(context);
            env.call_static_method(class, method, "(Landroid/content/Context;)I", &[context])?
                .i()
        })
    }
}

/// Runs the installer of the new version. Only Windows has one.
#[cfg(not(target_os = "android"))]
mod desktop {
    use std::{path::Path, thread, time::Duration};

    use mentalibra_update::{
        connection_provider::ConnectionProvider,
        installer_provider::InstallerProvider,
        update::{Connection, InstallAccess, InstallOutcome, LookOutcome},
    };
    use tauri::AppHandle;

    use crate::sync::announce_update;

    const PAUSE: Duration = Duration::from_secs(60 * 60);

    /// The first page comes first.
    const FIRST_PAUSE: Duration = Duration::from_secs(30);

    #[derive(Debug)]
    pub struct DesktopUpdates;

    impl ConnectionProvider for DesktopUpdates {
        /// A computer that is offline finds out when it tries.
        fn read_connection(&self) -> Connection {
            Connection::Unmetered
        }
    }

    impl InstallerProvider for DesktopUpdates {
        fn read_access(&self) -> InstallAccess {
            InstallAccess::Silent
        }

        #[cfg(windows)]
        fn install(&self, package: &Path, _may_ask: bool) -> InstallOutcome {
            windows::run_installer(package)
        }

        #[cfg(not(windows))]
        fn install(&self, _package: &Path, _may_ask: bool) -> InstallOutcome {
            use mentalibra_update::update::UpdateProblem;

            InstallOutcome::Failed(UpdateProblem::NotInstalled)
        }
    }

    /// Looks for updates as long as the app runs. What is ready waits for the
    /// next start, or for whoever wants it now.
    pub fn look_in_background(app: &AppHandle) {
        let app = app.clone();
        let started = thread::Builder::new()
            .name("updates".into())
            .spawn(move || {
                thread::sleep(FIRST_PAUSE);
                loop {
                    let updates = super::shared_updates(&app);
                    if updates.look_for_update() == LookOutcome::Ready {
                        announce_update();
                        updates.announce_update();
                    }
                    thread::sleep(PAUSE);
                }
            });
        if let Err(error) = started {
            eprintln!("no updates in the background: {error}");
        }
    }

    #[cfg(windows)]
    pub mod windows {
        use std::{
            env,
            fs::{self, File, TryLockError},
            io,
            os::windows::fs::OpenOptionsExt,
            path::{Path, PathBuf},
            process::{self, Command, Stdio},
            sync::OnceLock,
        };

        use mentalibra_update::{
            update::{InstallOutcome, UpdateProblem},
            update_interactors::UpdateInteractors,
            update_rules::UpdateRules,
        };

        use crate::{
            sync::app_identifier,
            tray::{HIDDEN, is_hidden_start},
            update_system::{UPDATES, updates_in},
        };

        /// Every open app shares this lock, and whoever installs has it alone.
        /// Windows lets go of it when the app ends, no matter how.
        static RUNNING: OnceLock<File> = OnceLock::new();

        /// The installer keeps this file open as long as it runs, and nobody
        /// else can open it then.
        const INSTALLING: &str = "installing.lock";

        /// What Windows says then.
        const IN_USE: i32 = 32;

        /// Installs an update that is ready, unless Mentalibra is open twice:
        /// the installer would end the other one in the middle of its work.
        /// Ends this app while it is being replaced. The installer starts the
        /// new one.
        pub fn finish_at_start() {
            let Some(folder) = data_folder() else {
                return;
            };
            // An app without a lock is better than one that never opens. It
            // installs nothing then.
            let Ok(file) = open_lock(&folder) else {
                return;
            };
            let running = RUNNING.get_or_init(|| file);
            let updates = updates_in(&folder);
            if running.try_lock().is_ok() {
                end_if_replaced(updates);
                updates.finish_update();
                let _ = running.unlock();
            }
            // Another app has just begun to install.
            if let Err(TryLockError::WouldBlock) = running.try_lock_shared() {
                process::exit(0);
            }
            // It may have come this far between the two locks.
            end_if_replaced(updates);
        }

        /// Call it with the lock: nobody starts an installer meanwhile.
        fn end_if_replaced(updates: &UpdateInteractors) {
            let build = updates.build.read_build();
            let files = &updates.updates.files;
            // The installer opens the new app before it ends itself.
            let is_old = UpdateRules::find_release(&build, &files.read_record()).is_some();
            let opened = File::open(files.folder().join(INSTALLING));
            let is_installing = opened.is_err_and(|error| error.raw_os_error() == Some(IN_USE));
            if is_old && is_installing {
                process::exit(0);
            }
        }

        /// The same folder that Tauri names once it has started.
        fn data_folder() -> Option<PathBuf> {
            let folder = PathBuf::from(env::var_os("LOCALAPPDATA")?);
            folder.is_absolute().then(|| folder.join(app_identifier()))
        }

        fn open_lock(folder: &Path) -> io::Result<File> {
            let folder = folder.join("updates");
            fs::create_dir_all(&folder)?;
            File::options()
                .create(true)
                .truncate(false)
                .write(true)
                .open(folder.join("running.lock"))
        }

        /// The installer replaces files that this app keeps open, so the app
        /// ends. The installer starts the new one afterwards.
        pub fn run_installer(package: &Path) -> InstallOutcome {
            if !is_alone() {
                return InstallOutcome::OpenTwice;
            }
            match start_installer(package) {
                Ok(()) => process::exit(0),
                Err(error) => {
                    eprintln!("the installer does not start: {error}");
                    share_again();
                    InstallOutcome::Failed(UpdateProblem::NotInstalled)
                }
            }
        }

        /// Hands the file over as the input of the installer, which reads
        /// nothing. So Windows closes it when the installer ends, no matter
        /// how, and no start of the app falls into a gap.
        fn start_installer(package: &Path) -> io::Result<()> {
            let installing = File::options()
                .create(true)
                .truncate(false)
                .write(true)
                .share_mode(0)
                .open(package.with_file_name(INSTALLING))?;
            // Shows its progress and asks nothing, updates, starts the app.
            let mut installer = Command::new(package);
            installer.args(["/P", "/UPDATE", "/R"]);
            // Nobody asked for a window, so the new app opens none either.
            if is_hidden_start() {
                installer.args(["/ARGS", HIDDEN]);
            }
            installer.stdin(Stdio::from(installing)).spawn()?;
            Ok(())
        }

        /// If so, no other app opens a household until this one ends. Without
        /// a lock nobody knows.
        fn is_alone() -> bool {
            let Some(running) = RUNNING.get() else {
                return false;
            };
            let _ = running.unlock();
            let is_alone = running.try_lock().is_ok();
            if !is_alone {
                share_again();
            }
            is_alone
        }

        /// Waits: another app may have begun to install in between. Then it is
        /// gone soon, and this one has to go as well.
        fn share_again() {
            let Some(running) = RUNNING.get() else {
                return;
            };
            let _ = running.unlock();
            if let Err(error) = running.lock_shared() {
                eprintln!("this app does not count as open any more: {error}");
            }
            if let Some(updates) = UPDATES.get() {
                end_if_replaced(updates);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_release_pipeline_builds_apps_that_update() {
        let key = Some("key");
        assert_eq!(
            choose_channel(Some("nightly"), key),
            Some(ReleaseChannel::Nightly)
        );
        assert_eq!(
            choose_channel(Some("stable"), key),
            Some(ReleaseChannel::Stable)
        );
        assert_eq!(choose_channel(None, key), None);
        assert_eq!(choose_channel(Some(""), key), None);
        assert_eq!(choose_channel(Some("nightly"), None), None);
        assert_eq!(choose_channel(Some("nightly"), Some("")), None);
    }

    #[test]
    fn this_app_knows_its_version() {
        let version = BuiltApp.read_build().version;
        assert!(version.starts_with(env!("CARGO_PKG_VERSION")), "{version}");
    }
}
