//! What pages and the background can do about updates.

use std::{
    fs::File,
    sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError},
};

use mentalibra_core::household::Timestamp;
use mentalibra_household::{
    clock_provider::ClockProvider, notification_provider::NotificationProvider,
};

use crate::{
    app_build_provider::AppBuildProvider,
    app_updates::AppUpdates,
    connection_provider::ConnectionProvider,
    installer_provider::InstallerProvider,
    release::{AppBuild, Release},
    update::{
        FinishOutcome, InstallOutcome, InstallWay, LookOutcome, UpdateNews, UpdatePreferences,
        UpdateProblem, UpdateProgress, UpdateStatus,
    },
    update_notice_factory::UpdateNoticeFactory,
    update_rules::UpdateRules,
};

/// There must be only one per process: it makes sure that no two steps run at
/// the same time.
#[derive(Debug)]
pub struct UpdateInteractors {
    pub updates: AppUpdates,
    pub build: Arc<dyn AppBuildProvider>,
    pub connection: Arc<dyn ConnectionProvider>,
    pub installer: Arc<dyn InstallerProvider>,
    pub notifications: Arc<dyn NotificationProvider>,
    /// Held while something is checked, downloaded or installed.
    pub busy: Mutex<()>,
}

/// As long as it exists, no other step runs in any window of the app.
#[derive(Debug)]
struct Busy<'a> {
    _process: MutexGuard<'a, ()>,
    _device: File,
}

impl UpdateInteractors {
    /// Does not wait for anything.
    pub fn show_update_status(&self) -> UpdateStatus {
        let record = self.updates.files.read_record();
        UpdateRules::find_status(
            &self.build.read_build(),
            &record,
            ClockProvider::read_clock(),
        )
    }

    /// Whether it was kept.
    pub fn save_update_preferences(&self, preferences: UpdatePreferences) -> bool {
        self.updates
            .files
            .change_record(|record| record.preferences = preferences)
            .is_ok()
    }

    /// Looks right now, no matter when it did last. Reports every problem.
    pub fn check_for_updates(&self) -> UpdateStatus {
        let build = self.build.read_build();
        if build.channel.is_none() {
            return self.show_update_status();
        }
        let checked = {
            let busy = self.wait_until_free();
            busy.and_then(|_busy| self.updates.check(&build, ClockProvider::read_clock()))
        };
        let status = self.show_update_status();
        match checked {
            Ok(()) => status,
            Err(problem) => UpdateStatus {
                progress: UpdateProgress::Failed(problem),
                ..status
            },
        }
    }

    /// Somebody asked for it, so it may use any network and the system may
    /// ask.
    pub fn install_update(&self) -> InstallOutcome {
        let build = self.build.read_build();
        let busy = self.wait_until_free();
        match busy.and_then(|busy| self.prepare(&build).map(|()| busy)) {
            Ok(_busy) => self.updates.install(&build, &*self.installer, true),
            Err(problem) => InstallOutcome::Failed(problem),
        }
    }

    /// Looks and downloads in the background, if it is time.
    pub fn look_for_update(&self) -> LookOutcome {
        self.look_at(ClockProvider::read_clock())
    }

    /// Tells once about an update that the next start will install.
    pub fn announce_update(&self) -> FinishOutcome {
        let Some(_busy) = self.try_to_start() else {
            return FinishOutcome::Nothing;
        };
        let record = self.updates.files.read_record();
        match UpdateRules::find_unannounced(&self.build.read_build(), &record) {
            Some(release) => self.announce(release, UpdateNews::ReadyForNextStart),
            None => FinishOutcome::Nothing,
        }
    }

    /// Installs what is ready, or tells about it. To be called while nobody
    /// uses the app.
    pub fn finish_update(&self) -> FinishOutcome {
        let Some(_busy) = self.try_to_start() else {
            return FinishOutcome::Nothing;
        };
        let build = self.build.read_build();
        self.announce_installed(&build);
        self.updates.note_failed_installation(&build);
        self.updates.clean_up(&build);
        let record = self.updates.files.read_record();
        match UpdateRules::choose_way(&build, &record, self.installer.read_access()) {
            InstallWay::Install(release) => {
                match self.updates.install(&build, &*self.installer, false) {
                    InstallOutcome::Installing => FinishOutcome::Installing,
                    InstallOutcome::Asking => FinishOutcome::Asked,
                    InstallOutcome::NotAllowed | InstallOutcome::NeedsAnswer => {
                        self.announce(&release, UpdateNews::Waiting)
                    }
                    InstallOutcome::OpenTwice => FinishOutcome::Nothing,
                    InstallOutcome::Failed(problem) => FinishOutcome::Failed(problem),
                }
            }
            InstallWay::Ask(release) => self.announce(&release, UpdateNews::Waiting),
            InstallWay::Nothing => FinishOutcome::Nothing,
        }
    }

    /// Only a notification that was seen counts.
    fn announce(&self, release: &Release, news: UpdateNews) -> FinishOutcome {
        if !self.show(news) {
            return FinishOutcome::Nothing;
        }
        let version = release.version.clone();
        let _ = self
            .updates
            .files
            .change_record(|record| record.announced_version = Some(version));
        FinishOutcome::Asked
    }

    /// Tells once that this version came while nobody looked.
    fn announce_installed(&self, build: &AppBuild) {
        let files = &self.updates.files;
        if !UpdateRules::is_news(build, &files.read_record()) {
            return;
        }
        let noted = files.change_record(|record| record.is_unattended = false);
        // Better never than every hour.
        if noted.is_ok() {
            self.show(UpdateNews::Installed);
        }
    }

    fn show(&self, news: UpdateNews) -> bool {
        let language = self.notifications.read_language();
        let notice = UpdateNoticeFactory::create(news, &language);
        self.notifications.show(&notice)
    }

    /// Downloads whatever is missing.
    fn prepare(&self, build: &AppBuild) -> Result<(), UpdateProblem> {
        let record = self.updates.files.read_record();
        if record.is_ready && UpdateRules::find_release(build, &record).is_some() {
            return Ok(());
        }
        // A nightly is replaced every day, so what was found may be gone.
        self.updates.check(build, ClockProvider::read_clock())?;
        self.updates.download(build)
    }

    /// Waits for this window only. Another one is rarely at work, and then it
    /// is better to say so than to wait.
    fn wait_until_free(&self) -> Result<Busy<'_>, UpdateProblem> {
        let process = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
        self.lock_device(process).ok_or(UpdateProblem::NotReachable)
    }

    fn try_to_start(&self) -> Option<Busy<'_>> {
        let process = match self.busy.try_lock() {
            Ok(guard) => guard,
            Err(TryLockError::Poisoned(crashed)) => crashed.into_inner(),
            Err(TryLockError::WouldBlock) => return None,
        };
        self.lock_device(process)
    }

    fn lock_device<'a>(&self, process: MutexGuard<'a, ()>) -> Option<Busy<'a>> {
        let device = self.updates.files.try_lock().ok()??;
        Some(Busy {
            _process: process,
            _device: device,
        })
    }

    fn look_at(&self, now: Timestamp) -> LookOutcome {
        let Some(_busy) = self.try_to_start() else {
            return LookOutcome::Nothing;
        };
        let build = self.build.read_build();
        let connection = self.connection.read_connection();
        let files = &self.updates.files;
        if UpdateRules::is_due(&build, &files.read_record(), connection, now) {
            let looked = self.updates.check(&build, now).and_then(|()| {
                let record = files.read_record();
                let is_wanted = UpdateRules::find_release(&build, &record).is_some()
                    && UpdateRules::may_download(&record, connection);
                if is_wanted {
                    self.updates.download(&build)
                } else {
                    Ok(())
                }
            });
            if let Err(problem) = looked {
                return LookOutcome::Failed(problem);
            }
        }
        let record = files.read_record();
        if record.is_ready && UpdateRules::find_release(&build, &record).is_some() {
            LookOutcome::Ready
        } else {
            LookOutcome::Nothing
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        release::Platform,
        release_provider::ReleaseProvider,
        release_verifier::ReleaseVerifier,
        test_data::{
            DAY, HOUR, NEW, NEWER, RUNNING, TestBuild, TestDevice, TestServer, TestSigner, at,
            package_bytes, release, running_build,
        },
        update::{Connection, InstallAccess, UpdateRecord},
        update_file_provider::UpdateFileProvider,
    };

    struct Fixture {
        server: TestServer,
        signer: TestSigner,
        device: Arc<TestDevice>,
        interactors: UpdateInteractors,
        _folder: tempfile::TempDir,
    }

    impl Fixture {
        fn new() -> Self {
            Self::running(running_build())
        }

        fn running(build: AppBuild) -> Self {
            let server = TestServer::start();
            let signer = TestSigner::new(1);
            let folder = tempfile::tempdir().unwrap();
            let device = Arc::new(TestDevice::default());
            let interactors = UpdateInteractors {
                updates: AppUpdates {
                    releases: ReleaseProvider::new(&server.address),
                    verifier: ReleaseVerifier::new(&signer.public_key()),
                    files: UpdateFileProvider::new(folder.path()),
                },
                build: Arc::new(TestBuild(build)),
                connection: device.clone(),
                installer: device.clone(),
                notifications: device.clone(),
                busy: Mutex::default(),
            };
            Self {
                server,
                signer,
                device,
                interactors,
                _folder: folder,
            }
        }

        fn publish(&self, version: &str) -> Release {
            let release = release(version);
            self.server.publish(&self.signer, &release);
            release
        }

        fn record(&self) -> UpdateRecord {
            self.interactors.updates.files.read_record()
        }

        fn progress(&self) -> UpdateProgress {
            self.interactors.show_update_status().progress
        }

        /// The lines of all notifications.
        fn shown(&self) -> Vec<String> {
            let shown = self.device.shown.lock().unwrap();
            shown.iter().map(|notice| notice.lines.concat()).collect()
        }

        fn run_version(&mut self, version: &str) {
            self.interactors.build = Arc::new(TestBuild(AppBuild {
                version: version.into(),
                ..running_build()
            }));
        }

        fn installed(&self) -> Vec<(Vec<u8>, bool)> {
            let installed = self.device.installed.lock().unwrap();
            installed
                .iter()
                .map(|(_, bytes, may_ask)| (bytes.clone(), *may_ask))
                .collect()
        }
    }

    #[test]
    fn looks_and_downloads_in_one_go() {
        let fixture = Fixture::new();
        fixture.publish(NEW);
        assert_eq!(fixture.progress(), UpdateProgress::UpToDate);
        assert_eq!(fixture.interactors.look_for_update(), LookOutcome::Ready);
        assert_eq!(fixture.progress(), UpdateProgress::Ready(NEW.into()));
        let requests = fixture.server.requests().len();
        // Not due again, but still ready.
        assert_eq!(fixture.interactors.look_for_update(), LookOutcome::Ready);
        assert_eq!(fixture.server.requests().len(), requests);
    }

    #[test]
    fn waits_for_a_free_network_to_download() {
        let fixture = Fixture::new();
        fixture.publish(NEW);
        *fixture.device.connection.lock().unwrap() = Connection::Metered;
        let start = at(100 * DAY);
        assert_eq!(fixture.interactors.look_at(start), LookOutcome::Nothing);
        assert_eq!(fixture.progress(), UpdateProgress::Available(NEW.into()));
        *fixture.device.connection.lock().unwrap() = Connection::Unmetered;
        // By then the nightly is another one.
        fixture.publish(NEWER);
        assert_eq!(
            fixture.interactors.look_at(at(100 * DAY + HOUR)),
            LookOutcome::Ready
        );
        assert_eq!(fixture.record().newest, Some(release(NEWER)));
    }

    #[test]
    fn looks_for_nothing_new_or_nothing_at_all() {
        let fixture = Fixture::new();
        fixture.publish(RUNNING);
        assert_eq!(fixture.interactors.look_for_update(), LookOutcome::Nothing);
        let preferences = UpdatePreferences {
            is_automatic: false,
        };
        assert!(fixture.interactors.save_update_preferences(preferences));
        let requests = fixture.server.requests().len();
        let later = at(i64::MAX);
        assert_eq!(fixture.interactors.look_at(later), LookOutcome::Nothing);
        assert_eq!(fixture.server.requests().len(), requests);
        let status = fixture.interactors.show_update_status();
        assert_eq!(status.preferences, preferences);
    }

    #[test]
    fn reports_why_it_found_nothing() {
        let fixture = Fixture::new();
        assert_eq!(
            fixture.interactors.look_for_update(),
            LookOutcome::Failed(UpdateProblem::NotReachable)
        );
        let fixture = Fixture::new();
        fixture.publish(NEW);
        let package = "/download/nightly/app.apk";
        fixture.server.put(package, "something else");
        assert_eq!(
            fixture.interactors.look_for_update(),
            LookOutcome::Failed(UpdateProblem::NotGenuine)
        );
    }

    #[test]
    fn never_does_two_things_at_once() {
        let fixture = Fixture::new();
        fixture.publish(NEW);
        fixture.interactors.look_for_update();
        let _busy = fixture.interactors.busy.lock().unwrap();
        let far_away = at(i64::MAX);
        assert_eq!(fixture.interactors.look_at(far_away), LookOutcome::Nothing);
        assert_eq!(fixture.interactors.finish_update(), FinishOutcome::Nothing);
        assert_eq!(fixture.installed(), []);
        // This only reads.
        assert_eq!(fixture.progress(), UpdateProgress::Ready(NEW.into()));
    }

    /// Two windows on a computer are two processes with the same files.
    #[test]
    fn leaves_the_package_alone_while_another_window_works_on_it() {
        let fixture = Fixture::new();
        fixture.publish(NEW);
        fixture.interactors.look_for_update();
        let files = &fixture.interactors.updates.files;
        let other_window = files.try_lock().unwrap().unwrap();
        let requests = fixture.server.requests().len();
        assert_eq!(
            fixture.interactors.look_at(at(i64::MAX)),
            LookOutcome::Nothing
        );
        assert_eq!(fixture.interactors.finish_update(), FinishOutcome::Nothing);
        let failed = UpdateProblem::NotReachable;
        assert_eq!(
            fixture.interactors.install_update(),
            InstallOutcome::Failed(failed)
        );
        assert_eq!(
            fixture.interactors.check_for_updates().progress,
            UpdateProgress::Failed(failed)
        );
        assert_eq!(fixture.installed(), []);
        assert_eq!(fixture.server.requests().len(), requests);
        drop(other_window);
        assert_eq!(
            fixture.interactors.finish_update(),
            FinishOutcome::Installing
        );
    }

    #[test]
    fn says_so_if_an_installer_has_changed_nothing() {
        let fixture = Fixture::new();
        fixture.publish(NEW);
        fixture.interactors.look_for_update();
        fixture.interactors.finish_update();
        // Still the old app, but a while later.
        assert_eq!(fixture.interactors.finish_update(), FinishOutcome::Asked);
        assert_eq!(
            fixture.progress(),
            UpdateProgress::Failed(UpdateProblem::NotInstalled)
        );
        assert_eq!(fixture.installed().len(), 1);
    }

    #[test]
    fn announces_what_the_next_start_installs() {
        let fixture = Fixture::new();
        fixture.publish(NEW);
        assert_eq!(
            fixture.interactors.announce_update(),
            FinishOutcome::Nothing
        );
        fixture.interactors.look_for_update();
        assert_eq!(fixture.interactors.announce_update(), FinishOutcome::Asked);
        assert_eq!(
            fixture.interactors.announce_update(),
            FinishOutcome::Nothing
        );
        assert_eq!(
            fixture.shown(),
            ["Sie wird beim nächsten Start der App installiert."]
        );
        // The announcement does not keep the next start from installing it.
        assert_eq!(
            fixture.interactors.finish_update(),
            FinishOutcome::Installing
        );
    }

    #[test]
    fn tells_once_that_it_was_updated_while_nobody_looked() {
        let mut fixture = Fixture::new();
        fixture.publish(NEW);
        fixture.interactors.look_for_update();
        fixture.interactors.finish_update();
        assert!(fixture.shown().is_empty());
        fixture.run_version(NEW);
        // This comes first in the background and forgets the release.
        fixture.interactors.look_at(at(i64::MAX));
        fixture.interactors.finish_update();
        fixture.interactors.finish_update();
        assert_eq!(fixture.shown(), ["Die neue Version ist einsatzbereit."]);
    }

    #[test]
    fn says_nothing_to_whoever_has_installed_it() {
        let mut fixture = Fixture::new();
        fixture.publish(NEW);
        fixture.interactors.look_for_update();
        fixture.interactors.install_update();
        fixture.run_version(NEW);
        fixture.interactors.finish_update();
        assert!(fixture.shown().is_empty());
    }

    /// Whoever says no has not run into a problem.
    #[test]
    fn leaves_an_open_question_alone() {
        let fixture = Fixture::new();
        fixture.publish(NEW);
        *fixture.device.access.lock().unwrap() = InstallAccess::WithQuestion;
        *fixture.device.outcome.lock().unwrap() = InstallOutcome::Asking;
        assert_eq!(fixture.interactors.install_update(), InstallOutcome::Asking);
        fixture.interactors.finish_update();
        assert_eq!(fixture.progress(), UpdateProgress::Ready(NEW.into()));
    }

    #[test]
    fn waits_for_the_next_start_if_the_app_is_open_twice() {
        let fixture = Fixture::new();
        fixture.publish(NEW);
        fixture.interactors.look_for_update();
        *fixture.device.outcome.lock().unwrap() = InstallOutcome::OpenTwice;
        assert_eq!(fixture.interactors.finish_update(), FinishOutcome::Nothing);
        assert!(fixture.device.shown.lock().unwrap().is_empty());
        *fixture.device.outcome.lock().unwrap() = InstallOutcome::Installing;
        assert_eq!(
            fixture.interactors.finish_update(),
            FinishOutcome::Installing
        );
    }

    #[test]
    fn goes_on_after_something_has_crashed() {
        let fixture = Fixture::new();
        fixture.publish(NEW);
        std::thread::scope(|scope| {
            let crashed = scope.spawn(|| {
                let _busy = fixture.interactors.busy.lock().unwrap();
                panic!("on purpose");
            });
            assert!(crashed.join().is_err());
        });
        assert_eq!(fixture.interactors.look_for_update(), LookOutcome::Ready);
        assert_eq!(
            fixture.interactors.install_update(),
            InstallOutcome::Installing
        );
    }

    #[test]
    fn checks_whenever_somebody_asks() {
        let fixture = Fixture::new();
        fixture.publish(RUNNING);
        fixture.interactors.look_for_update();
        fixture.publish(NEW);
        let status = fixture.interactors.check_for_updates();
        assert_eq!(status.progress, UpdateProgress::Available(NEW.into()));
        fixture.server.clear();
        let status = fixture.interactors.check_for_updates();
        assert_eq!(
            status.progress,
            UpdateProgress::Failed(UpdateProblem::NotReachable)
        );
        // Later it does not matter any more.
        assert_eq!(fixture.progress(), UpdateProgress::Available(NEW.into()));
    }

    #[test]
    fn an_app_that_somebody_built_never_asks_the_server() {
        let fixture = Fixture::running(AppBuild {
            channel: None,
            ..running_build()
        });
        fixture.publish(NEW);
        let status = fixture.interactors.check_for_updates();
        assert_eq!(status.progress, UpdateProgress::NotSupported);
        assert_eq!(
            fixture.interactors.install_update(),
            InstallOutcome::Failed(UpdateProblem::NothingFound)
        );
        assert_eq!(fixture.interactors.look_for_update(), LookOutcome::Nothing);
        assert_eq!(fixture.server.requests(), Vec::<String>::new());
    }

    #[test]
    fn installs_what_is_ready_when_somebody_asks() {
        let fixture = Fixture::new();
        fixture.publish(NEW);
        fixture.interactors.look_for_update();
        let requests = fixture.server.requests().len();
        assert_eq!(
            fixture.interactors.install_update(),
            InstallOutcome::Installing
        );
        assert_eq!(fixture.installed(), [(package_bytes(NEW), true)]);
        assert_eq!(fixture.server.requests().len(), requests);
    }

    #[test]
    fn fetches_what_is_missing_when_somebody_asks() {
        let fixture = Fixture::new();
        *fixture.device.connection.lock().unwrap() = Connection::Metered;
        fixture.publish(NEW);
        fixture.interactors.look_for_update();
        fixture.publish(NEWER);
        assert_eq!(
            fixture.interactors.install_update(),
            InstallOutcome::Installing
        );
        assert_eq!(fixture.installed(), [(package_bytes(NEWER), true)]);
    }

    #[test]
    fn tells_why_it_cannot_install() {
        let fixture = Fixture::new();
        let failed = |problem| InstallOutcome::Failed(problem);
        assert_eq!(
            fixture.interactors.install_update(),
            failed(UpdateProblem::NotReachable)
        );
        fixture.publish(RUNNING);
        assert_eq!(
            fixture.interactors.install_update(),
            failed(UpdateProblem::NothingFound)
        );
        fixture.publish(NEW);
        fixture.server.put("/download/nightly/app.apk", "x");
        assert_eq!(
            fixture.interactors.install_update(),
            failed(UpdateProblem::NotGenuine)
        );
        assert_eq!(fixture.installed(), []);
    }

    #[test]
    fn finishes_silently() {
        let fixture = Fixture::new();
        assert_eq!(fixture.interactors.finish_update(), FinishOutcome::Nothing);
        fixture.publish(NEW);
        fixture.interactors.look_for_update();
        assert_eq!(
            fixture.interactors.finish_update(),
            FinishOutcome::Installing
        );
        assert_eq!(fixture.installed(), [(package_bytes(NEW), false)]);
        assert!(fixture.device.shown.lock().unwrap().is_empty());
    }

    #[test]
    fn tells_about_a_version_once() {
        let fixture = Fixture::new();
        *fixture.device.access.lock().unwrap() = InstallAccess::WithQuestion;
        fixture.publish(NEW);
        fixture.interactors.look_for_update();
        // Somebody has switched off the notifications.
        *fixture.device.may_show.lock().unwrap() = false;
        assert_eq!(fixture.interactors.finish_update(), FinishOutcome::Nothing);
        *fixture.device.may_show.lock().unwrap() = true;
        assert_eq!(fixture.interactors.finish_update(), FinishOutcome::Asked);
        assert_eq!(fixture.interactors.finish_update(), FinishOutcome::Nothing);
        let shown = fixture.device.shown.lock().unwrap();
        assert_eq!(shown.len(), 2);
        assert_eq!(
            shown[1],
            UpdateNoticeFactory::create(UpdateNews::Waiting, "de")
        );
        assert_eq!(fixture.installed(), []);
    }

    #[test]
    fn tells_about_it_if_the_system_wants_to_ask_after_all() {
        for outcome in [InstallOutcome::NeedsAnswer, InstallOutcome::NotAllowed] {
            let fixture = Fixture::new();
            *fixture.device.outcome.lock().unwrap() = outcome;
            fixture.publish(NEW);
            fixture.interactors.look_for_update();
            assert_eq!(fixture.interactors.finish_update(), FinishOutcome::Asked);
        }
    }

    /// Otherwise a broken installer would run again at every start.
    #[test]
    fn does_not_repeat_an_attempt_by_itself() {
        let fixture = Fixture::new();
        fixture.publish(NEW);
        fixture.interactors.look_for_update();
        let failed = InstallOutcome::Failed(UpdateProblem::NotInstalled);
        *fixture.device.outcome.lock().unwrap() = failed;
        assert_eq!(
            fixture.interactors.finish_update(),
            FinishOutcome::Failed(UpdateProblem::NotInstalled)
        );
        assert_eq!(fixture.interactors.finish_update(), FinishOutcome::Asked);
        assert_eq!(fixture.interactors.finish_update(), FinishOutcome::Nothing);
        assert_eq!(fixture.installed().len(), 1);
    }

    #[test]
    fn cleans_up_once_the_update_is_running() {
        let mut fixture = Fixture::new();
        fixture.publish(NEW);
        fixture.interactors.look_for_update();
        fixture.interactors.finish_update();
        fixture.interactors.build = Arc::new(TestBuild(AppBuild {
            version: NEW.into(),
            ..running_build()
        }));
        assert_eq!(fixture.interactors.finish_update(), FinishOutcome::Nothing);
        let record = fixture.record();
        assert_eq!(record.newest, None);
        assert_eq!(record.signed, None);
        assert!(!record.is_ready);
        assert_eq!(record.attempted_version, None);
        assert_eq!(record.announced_version, None);
        let path = |platform| fixture.interactors.updates.files.package_path(platform);
        assert!(!path(Platform::Android).exists());
    }
}
