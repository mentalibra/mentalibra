//! Checks for updates, downloads and installs them.

use mentalibra_core::household::Timestamp;

use crate::{
    installer_provider::InstallerProvider,
    release::{AppBuild, Release, ReleaseAge, SignedRelease},
    release_provider::ReleaseProvider,
    release_verifier::ReleaseVerifier,
    update::{InstallOutcome, UpdateProblem, UpdateRecord},
    update_file_provider::UpdateFileProvider,
    update_rules::UpdateRules,
};

/// Only one step may run at a time. Whoever calls it takes care of that.
#[derive(Debug)]
pub struct AppUpdates {
    pub releases: ReleaseProvider,
    pub verifier: ReleaseVerifier,
    pub files: UpdateFileProvider,
}

impl AppUpdates {
    /// Remembers the newest release, or what is in its way.
    pub fn check(&self, build: &AppBuild, now: Timestamp) -> Result<(), UpdateProblem> {
        let found = self.find_newer(build);
        let is_up_to_date = found == Ok(None);
        self.change_record(|record| {
            record.last_check_at = Some(now);
            record.problem = found.as_ref().err().copied();
            let Ok(found) = &found else { return };
            record.last_success_at = Some(now);
            let (newest, signed) = found.clone().unzip();
            record.is_ready &= record.newest == newest;
            record.newest = newest;
            record.signed = signed;
        })?;
        if is_up_to_date {
            self.files.delete_package(build.platform);
        }
        found.map(|_| ())
    }

    /// Fetches the package of the newest release unless it is there already.
    pub fn download(&self, build: &AppBuild) -> Result<(), UpdateProblem> {
        let record = self.files.read_record();
        let release =
            UpdateRules::find_release(build, &record).ok_or(UpdateProblem::NothingFound)?;
        if record.is_ready {
            return Ok(());
        }
        let downloaded = self.download_release(build, release);
        if downloaded.is_err() {
            self.files.delete_package(build.platform);
        }
        self.change_record(|record| {
            record.is_ready = downloaded.is_ok();
            record.problem = downloaded.err();
        })?;
        downloaded
    }

    /// Forgets about an update that is running by now.
    pub fn clean_up(&self, build: &AppBuild) {
        let record = self.files.read_record();
        if record.newest.is_none() || UpdateRules::find_release(build, &record).is_some() {
            return;
        }
        self.files.delete_package(build.platform);
        let _ = self.files.change_record(|record| {
            record.newest = None;
            record.signed = None;
            record.is_ready = false;
            record.announced_version = None;
            record.attempted_version = None;
            record.is_installing = false;
            record.problem = None;
        });
    }

    /// An installer that was started and has changed nothing has failed. It
    /// does not always say so.
    pub fn note_failed_installation(&self, build: &AppBuild) {
        let record = self.files.read_record();
        if record.is_installing && UpdateRules::find_release(build, &record).is_some() {
            let _ = self.files.change_record(|record| {
                record.is_installing = false;
                record.problem = Some(UpdateProblem::NotInstalled);
            });
        }
    }

    /// Checks everything again. Files may have changed since the download.
    pub fn install(
        &self,
        build: &AppBuild,
        installer: &dyn InstallerProvider,
        may_ask: bool,
    ) -> InstallOutcome {
        let release = match self.check_ready(build) {
            Ok(release) => release,
            Err(problem) => {
                self.files.delete_package(build.platform);
                let _ = self.files.change_record(|record| {
                    record.is_ready = false;
                    record.problem = Some(problem);
                });
                return InstallOutcome::Failed(problem);
            }
        };
        // The app may end before the installer returns, so this comes first.
        let attempt = self.files.change_record(|record| {
            record.attempted_version = Some(release.version);
            record.is_unattended = !may_ask;
            record.is_installing = true;
            record.problem = None;
        });
        if attempt.is_err() {
            return InstallOutcome::Failed(UpdateProblem::NotInstalled);
        }
        let package = self.files.package_path(build.platform);
        let outcome = installer.install(&package, may_ask);
        if outcome != InstallOutcome::Installing {
            let _ = self.files.change_record(|record| {
                record.is_installing = false;
                match outcome {
                    InstallOutcome::Failed(problem) => record.problem = Some(problem),
                    // Nothing was tried. It may go on by itself later.
                    InstallOutcome::NotAllowed | InstallOutcome::OpenTwice => {
                        record.attempted_version = None;
                    }
                    InstallOutcome::Installing
                    | InstallOutcome::Asking
                    | InstallOutcome::NeedsAnswer => {}
                }
            });
        }
        outcome
    }

    /// Nothing if the newest one is running.
    fn find_newer(
        &self,
        build: &AppBuild,
    ) -> Result<Option<(Release, SignedRelease)>, UpdateProblem> {
        let channel = build.channel.ok_or(UpdateProblem::NothingFound)?;
        let signed = self.releases.fetch_release(channel)?;
        let release = self.verifier.open_release(&signed)?;
        let known = self.files.read_record().newest;
        match UpdateRules::find_age(build, known.as_ref(), &release) {
            ReleaseAge::Newer => Ok(Some((release, signed))),
            ReleaseAge::Running => Ok(None),
            // The newest one could not be reached.
            ReleaseAge::Outdated => Err(UpdateProblem::NotReachable),
        }
    }

    fn download_release(&self, build: &AppBuild, release: &Release) -> Result<(), UpdateProblem> {
        let package = UpdateRules::find_package(release, build.platform)
            .ok_or(UpdateProblem::NothingFound)?;
        let target = self.files.download_path();
        let downloaded = self.releases.download_package(release, package, &target)?;
        ReleaseVerifier::check_package(package, &downloaded).map_err(|problem| {
            // A nightly keeps its address, so this may be the next one.
            match self.find_newer(build) {
                Ok(Some((newest, _))) if newest != *release => UpdateProblem::NotReachable,
                _ => problem,
            }
        })?;
        self.files
            .keep_download(build.platform)
            .map_err(|_| UpdateProblem::NotReachable)
    }

    /// The release that is ready, checked from the signature to the file.
    fn check_ready(&self, build: &AppBuild) -> Result<Release, UpdateProblem> {
        let record = self.files.read_record();
        let signed = record.signed.as_ref().filter(|_| record.is_ready);
        let release = self
            .verifier
            .open_release(signed.ok_or(UpdateProblem::NotInstalled)?)?;
        let is_same = record.newest.as_ref() == Some(&release);
        if !is_same || UpdateRules::find_age(build, None, &release) != ReleaseAge::Newer {
            return Err(UpdateProblem::NotGenuine);
        }
        let package = UpdateRules::find_package(&release, build.platform)
            .ok_or(UpdateProblem::NotInstalled)?;
        self.files
            .read_package(build.platform)
            .ok()
            .filter(|found| ReleaseVerifier::check_package(package, found).is_ok())
            .ok_or(UpdateProblem::NotInstalled)?;
        Ok(release)
    }

    fn change_record(&self, change: impl FnOnce(&mut UpdateRecord)) -> Result<(), UpdateProblem> {
        // A device without space cannot keep an update either.
        self.files
            .change_record(change)
            .map_err(|_| UpdateProblem::NotReachable)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::{
        release::{Platform, ReleaseChannel},
        test_data::{
            NEW, NEWER, OLD, RUNNING, TestDevice, TestServer, TestSigner, at, package_bytes,
            release, running_build,
        },
    };

    struct Fixture {
        server: TestServer,
        signer: TestSigner,
        device: TestDevice,
        updates: AppUpdates,
        _folder: tempfile::TempDir,
    }

    impl Fixture {
        fn new() -> Self {
            let server = TestServer::start();
            let signer = TestSigner::new(1);
            let folder = tempfile::tempdir().unwrap();
            let updates = AppUpdates {
                releases: ReleaseProvider::new(&server.address),
                verifier: ReleaseVerifier::new(&signer.public_key()),
                files: UpdateFileProvider::new(folder.path()),
            };
            Self {
                server,
                signer,
                device: TestDevice::default(),
                updates,
                _folder: folder,
            }
        }

        fn publish(&self, version: &str) {
            self.server.publish(&self.signer, &release(version));
        }

        fn check(&self) -> Result<(), UpdateProblem> {
            self.updates.check(&running_build(), at(7))
        }

        fn download(&self) -> Result<(), UpdateProblem> {
            self.updates.download(&running_build())
        }

        fn install(&self) -> InstallOutcome {
            self.updates.install(&running_build(), &self.device, false)
        }

        fn package_downloads(&self) -> usize {
            let requests = self.server.requests();
            requests
                .iter()
                .filter(|path| path.ends_with(".apk"))
                .count()
        }

        fn is_downloaded(&self) -> bool {
            self.updates.files.package_path(Platform::Android).exists()
        }
    }

    #[test]
    fn remembers_a_newer_release() {
        let fixture = Fixture::new();
        fixture.publish(NEW);
        assert_eq!(fixture.check(), Ok(()));
        let record = fixture.updates.files.read_record();
        assert_eq!(record.newest, Some(release(NEW)));
        assert_eq!(
            record.signed,
            Some(fixture.signer.sign_release(&release(NEW)))
        );
        assert_eq!(record.last_check_at, Some(at(7)));
        assert_eq!(record.last_success_at, Some(at(7)));
        assert_eq!(record.problem, None);
    }

    #[test]
    fn has_nothing_to_remember_if_it_is_up_to_date() {
        let fixture = Fixture::new();
        fixture.publish(RUNNING);
        let package = fixture.updates.files.package_path(Platform::Android);
        fs::write(package, "left from before").unwrap();
        assert_eq!(fixture.check(), Ok(()));
        assert!(!fixture.is_downloaded());
        let record = fixture.updates.files.read_record();
        assert_eq!(record.newest, None);
        assert_eq!(record.signed, None);
        assert_eq!(record.last_success_at, Some(at(7)));
    }

    #[test]
    fn a_failed_check_is_no_success() {
        let fixture = Fixture::new();
        assert_eq!(fixture.check(), Err(UpdateProblem::NotReachable));
        let record = fixture.updates.files.read_record();
        assert_eq!(record.last_check_at, Some(at(7)));
        assert_eq!(record.last_success_at, None);
        assert_eq!(record.problem, Some(UpdateProblem::NotReachable));
        fixture.publish(RUNNING);
        assert_eq!(fixture.check(), Ok(()));
        assert_eq!(fixture.updates.files.read_record().problem, None);
    }

    /// The attacker controls the server, but does not have the key.
    #[test]
    fn a_hostile_server_offers_its_own_version() {
        let fixture = Fixture::new();
        let attacker = TestSigner::new(66);
        fixture.server.publish(&attacker, &release(NEW));
        assert_eq!(fixture.check(), Err(UpdateProblem::NotGenuine));
        assert_eq!(fixture.updates.files.read_record().newest, None);
        assert_eq!(fixture.download(), Err(UpdateProblem::NothingFound));
        assert_eq!(fixture.package_downloads(), 0);
    }

    #[test]
    fn a_hostile_server_plays_back_an_old_release() {
        let fixture = Fixture::new();
        fixture.publish(NEWER);
        fixture.check().unwrap();
        for version in [OLD, RUNNING, NEW] {
            fixture.publish(version);
            let checked = fixture.updates.check(&running_build(), at(8));
            assert_eq!(checked, Err(UpdateProblem::NotReachable));
            let record = fixture.updates.files.read_record();
            assert_eq!(record.newest, Some(release(NEWER)));
            assert_eq!(record.last_success_at, Some(at(7)));
        }
    }

    #[test]
    fn a_hostile_server_sends_the_release_of_the_other_channel() {
        let fixture = Fixture::new();
        let stable = Release {
            channel: ReleaseChannel::Stable,
            ..release(NEW)
        };
        fixture.server.publish(&fixture.signer, &stable);
        assert_eq!(fixture.check(), Err(UpdateProblem::NotReachable));
        assert_eq!(fixture.updates.files.read_record().newest, None);
    }

    #[test]
    fn a_hostile_server_swaps_the_package() {
        let fixture = Fixture::new();
        fixture.publish(NEW);
        fixture.check().unwrap();
        let mut swapped = package_bytes(NEW);
        swapped[0] ^= 1;
        fixture.server.put("/download/nightly/app.apk", swapped);
        assert_eq!(fixture.download(), Err(UpdateProblem::NotGenuine));
        let record = fixture.updates.files.read_record();
        assert!(!record.is_ready);
        assert_eq!(record.problem, Some(UpdateProblem::NotGenuine));
        assert!(!fixture.is_downloaded());
        assert_eq!(
            fixture.install(),
            InstallOutcome::Failed(UpdateProblem::NotInstalled)
        );
        assert!(fixture.device.installed.lock().unwrap().is_empty());
    }

    /// The nightly was replaced between the check and the download.
    #[test]
    fn a_package_of_the_next_release_is_no_alarm() {
        let fixture = Fixture::new();
        fixture.publish(NEW);
        fixture.check().unwrap();
        fixture.publish(NEWER);
        assert_eq!(fixture.download(), Err(UpdateProblem::NotReachable));
        assert!(!fixture.is_downloaded());
        fixture.check().unwrap();
        assert_eq!(fixture.download(), Ok(()));
    }

    #[test]
    fn downloads_a_package_once() {
        let fixture = Fixture::new();
        fixture.publish(NEW);
        fixture.check().unwrap();
        assert_eq!(fixture.download(), Ok(()));
        assert!(fixture.updates.files.read_record().is_ready);
        fixture.check().unwrap();
        assert!(fixture.updates.files.read_record().is_ready);
        assert_eq!(fixture.download(), Ok(()));
        assert_eq!(fixture.package_downloads(), 1);
    }

    #[test]
    fn a_newer_release_replaces_a_package_that_is_ready() {
        let fixture = Fixture::new();
        fixture.publish(NEW);
        fixture.check().unwrap();
        fixture.download().unwrap();
        fixture.publish(NEWER);
        fixture.check().unwrap();
        assert!(!fixture.updates.files.read_record().is_ready);
        fixture.download().unwrap();
        assert_eq!(fixture.install(), InstallOutcome::Installing);
        let installed = fixture.device.installed.lock().unwrap();
        assert_eq!(installed[0].1, package_bytes(NEWER));
    }

    #[test]
    fn a_failed_download_is_remembered() {
        let fixture = Fixture::new();
        fixture.publish(NEW);
        fixture.check().unwrap();
        fixture.server.clear();
        assert_eq!(fixture.download(), Err(UpdateProblem::NotReachable));
        assert_eq!(
            fixture.updates.files.read_record().problem,
            Some(UpdateProblem::NotReachable)
        );
        fixture.publish(NEW);
        assert_eq!(fixture.download(), Ok(()));
        assert_eq!(fixture.updates.files.read_record().problem, None);
    }

    fn ready() -> Fixture {
        let fixture = Fixture::new();
        fixture.publish(NEW);
        fixture.check().unwrap();
        fixture.download().unwrap();
        fixture
    }

    #[test]
    fn installs_what_was_checked() {
        let fixture = ready();
        assert_eq!(fixture.install(), InstallOutcome::Installing);
        let path = fixture.updates.files.package_path(Platform::Android);
        assert_eq!(
            *fixture.device.installed.lock().unwrap(),
            [(path, package_bytes(NEW), false)]
        );
        let record = fixture.updates.files.read_record();
        assert_eq!(record.attempted_version, Some(NEW.into()));
        assert!(record.is_installing);
        let build = running_build();
        fixture.updates.install(&build, &fixture.device, true);
        assert!(fixture.device.installed.lock().unwrap()[1].2);
    }

    /// Something on the device has changed the file after the download.
    #[test]
    fn does_not_install_a_package_that_was_changed_on_the_disk() {
        let fixture = ready();
        let path = fixture.updates.files.package_path(Platform::Android);
        fs::write(&path, "something else").unwrap();
        assert_eq!(
            fixture.install(),
            InstallOutcome::Failed(UpdateProblem::NotInstalled)
        );
        assert!(fixture.device.installed.lock().unwrap().is_empty());
        assert!(!path.exists());
        assert!(!fixture.updates.files.read_record().is_ready);
        assert_eq!(fixture.download(), Ok(()));
        assert_eq!(fixture.install(), InstallOutcome::Installing);
    }

    /// Not only the package was changed, but also what the record says.
    #[test]
    fn does_not_trust_the_record() {
        let fixture = ready();
        let mut forged = release(NEWER);
        let path = fixture.updates.files.package_path(Platform::Android);
        fs::write(&path, package_bytes(NEWER)).unwrap();
        let files = &fixture.updates.files;
        let not_genuine = InstallOutcome::Failed(UpdateProblem::NotGenuine);
        files
            .change_record(|record| record.newest = Some(forged.clone()))
            .unwrap();
        assert_eq!(fixture.install(), not_genuine);
        files
            .change_record(|record| {
                record.is_ready = true;
                record.signed = Some(TestSigner::new(66).sign_release(&forged));
            })
            .unwrap();
        assert_eq!(fixture.install(), not_genuine);
        // Genuine, but it would lead back to an older version.
        forged = release(OLD);
        files
            .change_record(|record| {
                record.is_ready = true;
                record.signed = Some(fixture.signer.sign_release(&forged));
                record.newest = Some(forged);
            })
            .unwrap();
        assert_ne!(fixture.install(), InstallOutcome::Installing);
        assert!(fixture.device.installed.lock().unwrap().is_empty());
    }

    #[test]
    fn remembers_that_it_could_not_install() {
        let fixture = ready();
        let failed = InstallOutcome::Failed(UpdateProblem::NotInstalled);
        *fixture.device.outcome.lock().unwrap() = failed;
        assert_eq!(fixture.install(), failed);
        let record = fixture.updates.files.read_record();
        assert_eq!(record.problem, Some(UpdateProblem::NotInstalled));
        assert_eq!(record.attempted_version, Some(NEW.into()));
        assert!(record.is_ready);
        // The next attempt starts without the old problem.
        *fixture.device.outcome.lock().unwrap() = InstallOutcome::Installing;
        fixture.install();
        assert_eq!(fixture.updates.files.read_record().problem, None);
    }

    /// Once it is allowed, it may go on by itself.
    #[test]
    fn a_missing_permission_is_no_attempt() {
        for outcome in [InstallOutcome::NotAllowed, InstallOutcome::OpenTwice] {
            let fixture = ready();
            *fixture.device.outcome.lock().unwrap() = outcome;
            assert_eq!(fixture.install(), outcome);
            let record = fixture.updates.files.read_record();
            assert_eq!(record.attempted_version, None);
            assert_eq!(record.problem, None);
            assert!(!record.is_installing);
        }
    }

    #[test]
    fn a_question_that_nobody_answers_is_an_attempt() {
        let fixture = ready();
        *fixture.device.outcome.lock().unwrap() = InstallOutcome::NeedsAnswer;
        fixture.install();
        let record = fixture.updates.files.read_record();
        assert_eq!(record.attempted_version, Some(NEW.into()));
        assert_eq!(record.problem, None);
        assert!(!record.is_installing);
    }

    /// The installer has started, but this is still the old app.
    #[test]
    fn notices_an_installer_that_has_changed_nothing() {
        let fixture = ready();
        let problem = || fixture.updates.files.read_record().problem;
        fixture.updates.note_failed_installation(&running_build());
        assert_eq!(problem(), None);
        fixture.install();
        let updated = AppBuild {
            version: NEW.into(),
            ..running_build()
        };
        fixture.updates.note_failed_installation(&updated);
        assert_eq!(problem(), None);
        fixture.updates.note_failed_installation(&running_build());
        assert_eq!(problem(), Some(UpdateProblem::NotInstalled));
        assert!(!fixture.updates.files.read_record().is_installing);
    }

    /// Another running app must never find a package that nobody has checked.
    #[test]
    fn a_package_waits_elsewhere_until_it_was_checked() {
        let fixture = ready();
        fixture.publish(NEWER);
        fixture.check().unwrap();
        fixture.server.put("/download/nightly/app.apk", "hostile");
        // Whatever is there while the download runs is what was checked.
        let path = fixture.updates.files.package_path(Platform::Android);
        assert_ne!(path, fixture.updates.files.download_path());
        assert_eq!(fs::read(&path).unwrap(), package_bytes(NEW));
        assert_eq!(fixture.download(), Err(UpdateProblem::NotGenuine));
        assert!(!path.exists());
        assert!(!fixture.updates.files.download_path().exists());
    }
}
