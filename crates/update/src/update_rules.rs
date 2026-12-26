//! Decides when to look for updates and what to do with them.

use mentalibra_core::household::Timestamp;
use semver::Version;

use crate::{
    release::{AppBuild, Platform, Release, ReleaseAge, ReleasePackage},
    update::{
        Connection, InstallAccess, InstallWay, UpdateProblem, UpdateProgress, UpdateRecord,
        UpdateStatus,
    },
};

const HOUR_MILLIS: i64 = 60 * 60 * 1000;
const DAY_MILLIS: i64 = 24 * HOUR_MILLIS;

/// How long a device may be offline before the pages mention it.
const PATIENCE_MILLIS: i64 = 7 * DAY_MILLIS;

/// The package goes over a mobile network only if somebody asks for it, and
/// no release of ours comes near this.
const LARGEST_PACKAGE: u64 = 1024 * 1024 * 1024;

#[derive(Debug)]
pub struct UpdateRules;

impl UpdateRules {
    /// Whether to look for a release now.
    pub fn is_due(
        build: &AppBuild,
        record: &UpdateRecord,
        connection: Connection,
        now: Timestamp,
    ) -> bool {
        if build.channel.is_none()
            || !record.preferences.is_automatic
            || connection == Connection::Offline
        {
            return false;
        }
        let Some(last_check_at) = record.last_check_at else {
            return true;
        };
        let elapsed = now.unix_millis - last_check_at.unix_millis;
        // The clock was set back. Waiting until it catches up could take years.
        if elapsed < 0 {
            return true;
        }
        // A nightly is gone for a moment while the next one takes its place.
        let is_waiting = record.problem == Some(UpdateProblem::NotReachable)
            || Self::find_release(build, record).is_some()
                && Self::may_download(record, connection);
        elapsed >= if is_waiting { HOUR_MILLIS } else { DAY_MILLIS }
    }

    /// `known` is what was found before.
    pub fn find_age(build: &AppBuild, known: Option<&Release>, offered: &Release) -> ReleaseAge {
        let (Ok(running), Ok(version)) = (
            Version::parse(&build.version),
            Version::parse(&offered.version),
        ) else {
            return ReleaseAge::Outdated;
        };
        let highest = known
            .and_then(|known| Version::parse(&known.version).ok())
            .map_or_else(|| running.clone(), |known| known.max(running.clone()));
        let is_for_us = build.channel == Some(offered.channel)
            && Self::find_package(offered, build.platform).is_some();
        if !is_for_us || version < highest {
            ReleaseAge::Outdated
        } else if version == running {
            ReleaseAge::Running
        } else {
            ReleaseAge::Newer
        }
    }

    /// The release that was found, unless it is running by now.
    pub fn find_release<'a>(build: &AppBuild, record: &'a UpdateRecord) -> Option<&'a Release> {
        let newest = record.newest.as_ref()?;
        (Self::find_age(build, None, newest) == ReleaseAge::Newer).then_some(newest)
    }

    /// The package for this device, if its name is harmless.
    pub fn find_package(release: &Release, platform: Platform) -> Option<&ReleasePackage> {
        let mut packages = release.packages.iter();
        packages
            .find(|package| package.platform == platform)
            .filter(|package| is_plain(&package.file_name) && package.size <= LARGEST_PACKAGE)
    }

    /// Whether the package may be downloaded without being asked for.
    pub fn may_download(record: &UpdateRecord, connection: Connection) -> bool {
        !record.is_ready && connection == Connection::Unmetered
    }

    pub fn choose_way(
        build: &AppBuild,
        record: &UpdateRecord,
        access: InstallAccess,
    ) -> InstallWay {
        let Some(release) = Self::find_release(build, record) else {
            return InstallWay::Nothing;
        };
        if !record.is_ready || !record.preferences.is_automatic {
            return InstallWay::Nothing;
        }
        let is_named_in = |version: &Option<String>| version.as_ref() == Some(&release.version);
        if access == InstallAccess::Silent && !is_named_in(&record.attempted_version) {
            InstallWay::Install(release.clone())
        } else if is_named_in(&record.announced_version) {
            InstallWay::Nothing
        } else {
            InstallWay::Ask(release.clone())
        }
    }

    /// A release that waits for the next start and was not mentioned yet.
    pub fn find_unannounced<'a>(build: &AppBuild, record: &'a UpdateRecord) -> Option<&'a Release> {
        Self::find_release(build, record).filter(|release| {
            record.is_ready
                && record.preferences.is_automatic
                && record.announced_version.as_ref() != Some(&release.version)
        })
    }

    /// Whether this version was installed while nobody could see it. On
    /// Windows somebody has just opened the app and sees the installer.
    pub fn is_news(build: &AppBuild, record: &UpdateRecord) -> bool {
        build.platform == Platform::Android
            && record.is_unattended
            && record.attempted_version.as_ref() == Some(&build.version)
    }

    pub fn find_status(build: &AppBuild, record: &UpdateRecord, now: Timestamp) -> UpdateStatus {
        UpdateStatus {
            running_version: build.version.clone(),
            preferences: record.preferences,
            progress: find_progress(build, record, now),
            last_success_at: record.last_success_at,
        }
    }
}

/// Letters, digits and little else, so that it stays one name everywhere.
fn is_plain(file_name: &str) -> bool {
    file_name.starts_with(|first: char| first.is_ascii_alphanumeric())
        && file_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

fn find_progress(build: &AppBuild, record: &UpdateRecord, now: Timestamp) -> UpdateProgress {
    if build.channel.is_none() {
        return UpdateProgress::NotSupported;
    }
    let release = UpdateRules::find_release(build, record);
    let is_offline_for_long = record
        .last_success_at
        .is_none_or(|success| now.unix_millis - success.unix_millis >= PATIENCE_MILLIS);
    match (record.problem, release) {
        (Some(problem @ UpdateProblem::NotGenuine), _)
        | (Some(problem @ UpdateProblem::NotInstalled), Some(_)) => UpdateProgress::Failed(problem),
        (_, Some(release)) if record.is_ready => UpdateProgress::Ready(release.version.clone()),
        (_, Some(release)) => UpdateProgress::Available(release.version.clone()),
        (Some(problem @ UpdateProblem::NotReachable), None) if is_offline_for_long => {
            UpdateProgress::Failed(problem)
        }
        (_, None) => UpdateProgress::UpToDate,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        release::ReleaseChannel,
        test_data::{
            DAY, HOUR, NEW, NEWER, OLD, RUNNING, at, fresh_record, release, running_build,
        },
        update::UpdatePreferences,
    };

    const NOW: Timestamp = Timestamp {
        unix_millis: 100 * DAY,
    };

    fn is_due(record: &UpdateRecord, connection: Connection) -> bool {
        UpdateRules::is_due(&running_build(), record, connection, NOW)
    }

    fn checked(millis_ago: i64) -> UpdateRecord {
        UpdateRecord {
            last_check_at: Some(at(NOW.unix_millis - millis_ago)),
            ..fresh_record()
        }
    }

    fn found(version: &str) -> UpdateRecord {
        UpdateRecord {
            newest: Some(release(version)),
            ..fresh_record()
        }
    }

    fn ready(version: &str) -> UpdateRecord {
        UpdateRecord {
            is_ready: true,
            ..found(version)
        }
    }

    #[test]
    fn looks_once_a_day() {
        for connection in [Connection::Metered, Connection::Unmetered] {
            assert!(is_due(&fresh_record(), connection));
            assert!(is_due(&checked(DAY), connection));
            assert!(!is_due(&checked(DAY - 1), connection));
            assert!(!is_due(&checked(0), connection));
        }
    }

    #[test]
    fn looks_again_after_the_clock_was_set_back() {
        assert!(is_due(&checked(-1), Connection::Metered));
    }

    #[test]
    fn does_not_look_offline() {
        assert!(!is_due(&fresh_record(), Connection::Offline));
    }

    #[test]
    fn does_not_look_if_switched_off() {
        let record = UpdateRecord {
            preferences: UpdatePreferences {
                is_automatic: false,
            },
            ..fresh_record()
        };
        assert!(!is_due(&record, Connection::Unmetered));
    }

    #[test]
    fn an_app_that_somebody_built_does_not_look() {
        let build = AppBuild {
            channel: None,
            ..running_build()
        };
        let connection = Connection::Unmetered;
        assert!(!UpdateRules::is_due(
            &build,
            &fresh_record(),
            connection,
            NOW
        ));
    }

    #[test]
    fn catches_up_on_a_download_after_an_hour() {
        let waiting = |millis_ago, is_ready| UpdateRecord {
            newest: Some(release(NEW)),
            is_ready,
            ..checked(millis_ago)
        };
        assert!(is_due(&waiting(HOUR, false), Connection::Unmetered));
        assert!(!is_due(&waiting(HOUR - 1, false), Connection::Unmetered));
        assert!(!is_due(&waiting(HOUR, false), Connection::Metered));
        assert!(!is_due(&waiting(HOUR, true), Connection::Unmetered));
        assert!(!is_due(&checked(HOUR), Connection::Unmetered));
    }

    #[test]
    fn mentions_a_ready_release_once() {
        let find = |record: &UpdateRecord| {
            UpdateRules::find_unannounced(&running_build(), record).cloned()
        };
        assert_eq!(find(&ready(NEW)), Some(release(NEW)));
        assert_eq!(find(&found(NEW)), None);
        assert_eq!(find(&ready(RUNNING)), None);
        let mut record = ready(NEW);
        record.announced_version = Some(OLD.into());
        assert_eq!(find(&record), Some(release(NEW)));
        record.announced_version = Some(NEW.into());
        assert_eq!(find(&record), None);
        let mut record = ready(NEW);
        record.preferences.is_automatic = false;
        assert_eq!(find(&record), None);
    }

    #[test]
    fn mentions_what_was_installed_while_nobody_looked() {
        let record = |version: &str, is_unattended| UpdateRecord {
            attempted_version: Some(version.into()),
            is_unattended,
            ..fresh_record()
        };
        let on = |platform| AppBuild {
            platform,
            ..running_build()
        };
        let android = on(Platform::Android);
        assert!(UpdateRules::is_news(&android, &record(RUNNING, true)));
        assert!(!UpdateRules::is_news(&android, &record(RUNNING, false)));
        assert!(!UpdateRules::is_news(&android, &record(NEW, true)));
        let windows = on(Platform::Windows);
        assert!(!UpdateRules::is_news(&windows, &record(RUNNING, true)));
    }

    fn age(offered: &Release) -> ReleaseAge {
        UpdateRules::find_age(&running_build(), None, offered)
    }

    #[test]
    fn tries_again_soon_if_nobody_answered() {
        let failed = |problem, millis_ago| UpdateRecord {
            problem: Some(problem),
            ..checked(millis_ago)
        };
        let connection = Connection::Metered;
        let not_reachable = UpdateProblem::NotReachable;
        assert!(is_due(&failed(not_reachable, HOUR), connection));
        assert!(!is_due(&failed(not_reachable, HOUR - 1), connection));
        let not_genuine = UpdateProblem::NotGenuine;
        assert!(!is_due(&failed(not_genuine, HOUR), connection));
    }

    #[test]
    fn only_a_higher_version_is_newer() {
        for (version, expected) in [
            (NEW, ReleaseAge::Newer),
            ("0.2.0-nightly.20261226.42", ReleaseAge::Newer),
            // Numbers, not text.
            ("0.1.0-nightly.20261226.100", ReleaseAge::Newer),
            (RUNNING, ReleaseAge::Running),
            (OLD, ReleaseAge::Outdated),
            ("0.0.9", ReleaseAge::Outdated),
            ("newest", ReleaseAge::Outdated),
        ] {
            assert_eq!(age(&release(version)), expected, "{version}");
        }
    }

    #[test]
    fn nothing_is_newer_than_an_unknown_version() {
        let build = AppBuild {
            version: "mine".into(),
            ..running_build()
        };
        assert_eq!(
            UpdateRules::find_age(&build, None, &release(NEW)),
            ReleaseAge::Outdated
        );
    }

    #[test]
    fn stays_with_its_channel() {
        let offered = Release {
            channel: ReleaseChannel::Stable,
            ..release(NEW)
        };
        assert_eq!(age(&offered), ReleaseAge::Outdated);
        let build = AppBuild {
            channel: None,
            ..running_build()
        };
        assert_eq!(
            UpdateRules::find_age(&build, None, &release(NEW)),
            ReleaseAge::Outdated
        );
    }

    /// Somebody plays back what was once genuine.
    #[test]
    fn never_goes_back_behind_what_was_found() {
        for (known, offered, expected) in [
            (NEWER, NEW, ReleaseAge::Outdated),
            (NEWER, RUNNING, ReleaseAge::Outdated),
            (NEW, NEWER, ReleaseAge::Newer),
            (NEW, NEW, ReleaseAge::Newer),
            (RUNNING, RUNNING, ReleaseAge::Running),
            (OLD, RUNNING, ReleaseAge::Running),
            ("broken", NEW, ReleaseAge::Newer),
        ] {
            assert_eq!(
                UpdateRules::find_age(&running_build(), Some(&release(known)), &release(offered)),
                expected,
                "{known} {offered}"
            );
        }
    }

    #[test]
    fn a_release_without_a_package_for_this_device_is_none() {
        let mut offered = release(NEW);
        offered
            .packages
            .retain(|package| package.platform == Platform::Windows);
        assert_eq!(age(&offered), ReleaseAge::Outdated);
    }

    #[test]
    fn finds_the_package_of_the_platform() {
        let release = release(NEW);
        let name = |platform| {
            UpdateRules::find_package(&release, platform).map(|package| &*package.file_name)
        };
        assert_eq!(name(Platform::Android), Some("app.apk"));
        assert_eq!(name(Platform::Windows), Some("app.exe"));
    }

    #[test]
    fn refuses_names_that_lead_somewhere_else() {
        for name in [
            "",
            ".apk",
            "..",
            "../app.apk",
            "a/b.apk",
            "a\\b.apk",
            "C:app.apk",
            "ä.apk",
            "a b.apk",
        ] {
            let mut release = release(NEW);
            release.packages[1].file_name = name.into();
            assert_eq!(UpdateRules::find_package(&release, Platform::Android), None);
        }
        let mut release = release(NEW);
        release.packages[1].file_name = "Mentalibra_0.2.0-a_x64.apk".into();
        assert!(UpdateRules::find_package(&release, Platform::Android).is_some());
    }

    #[test]
    fn refuses_packages_beyond_any_measure() {
        let has_package = |size| {
            let mut release = release(NEW);
            release.packages[1].size = size;
            UpdateRules::find_package(&release, Platform::Android).is_some()
        };
        assert!(has_package(1024 * 1024 * 1024));
        assert!(!has_package(1024 * 1024 * 1024 + 1));
    }

    #[test]
    fn a_release_that_is_running_is_none_any_more() {
        let find = |record: &UpdateRecord| {
            UpdateRules::find_release(&running_build(), record).map(|found| found.version.clone())
        };
        assert_eq!(find(&found(NEW)), Some(NEW.into()));
        assert_eq!(find(&found(RUNNING)), None);
        assert_eq!(find(&found(OLD)), None);
        assert_eq!(find(&fresh_record()), None);
    }

    #[test]
    fn downloads_by_itself_only_where_it_costs_nothing() {
        let record = found(NEW);
        assert!(UpdateRules::may_download(&record, Connection::Unmetered));
        assert!(!UpdateRules::may_download(&record, Connection::Metered));
        assert!(!UpdateRules::may_download(&record, Connection::Offline));
        assert!(!UpdateRules::may_download(
            &ready(NEW),
            Connection::Unmetered
        ));
    }

    fn way(record: &UpdateRecord, access: InstallAccess) -> InstallWay {
        UpdateRules::choose_way(&running_build(), record, access)
    }

    #[test]
    fn installs_silently_or_asks() {
        let record = ready(NEW);
        assert_eq!(
            way(&record, InstallAccess::Silent),
            InstallWay::Install(release(NEW))
        );
        for access in [InstallAccess::WithQuestion, InstallAccess::NotAllowed] {
            assert_eq!(way(&record, access), InstallWay::Ask(release(NEW)));
        }
    }

    #[test]
    fn asks_after_an_attempt_that_changed_nothing() {
        let attempted = |version: &str| UpdateRecord {
            attempted_version: Some(version.into()),
            ..ready(NEW)
        };
        assert_eq!(
            way(&attempted(NEW), InstallAccess::Silent),
            InstallWay::Ask(release(NEW))
        );
        assert_eq!(
            way(&attempted(OLD), InstallAccess::Silent),
            InstallWay::Install(release(NEW))
        );
    }

    #[test]
    fn asks_once_per_version() {
        let announced = |version: &str| UpdateRecord {
            announced_version: Some(version.into()),
            ..ready(NEW)
        };
        let access = InstallAccess::WithQuestion;
        assert_eq!(way(&announced(NEW), access), InstallWay::Nothing);
        assert_eq!(way(&announced(OLD), access), InstallWay::Ask(release(NEW)));
        // Whoever allows it later still gets it.
        assert_eq!(
            way(&announced(NEW), InstallAccess::Silent),
            InstallWay::Install(release(NEW))
        );
    }

    #[test]
    fn leaves_alone_what_is_not_ready_or_not_wanted() {
        let access = InstallAccess::Silent;
        assert_eq!(way(&found(NEW), access), InstallWay::Nothing);
        assert_eq!(way(&ready(RUNNING), access), InstallWay::Nothing);
        assert_eq!(way(&fresh_record(), access), InstallWay::Nothing);
        let switched_off = UpdateRecord {
            preferences: UpdatePreferences {
                is_automatic: false,
            },
            ..ready(NEW)
        };
        assert_eq!(way(&switched_off, access), InstallWay::Nothing);
    }

    fn progress(record: &UpdateRecord) -> UpdateProgress {
        UpdateRules::find_status(&running_build(), record, NOW).progress
    }

    #[test]
    fn shows_how_far_an_update_is() {
        assert_eq!(progress(&fresh_record()), UpdateProgress::UpToDate);
        assert_eq!(progress(&ready(RUNNING)), UpdateProgress::UpToDate);
        assert_eq!(progress(&found(NEW)), UpdateProgress::Available(NEW.into()));
        assert_eq!(progress(&ready(NEW)), UpdateProgress::Ready(NEW.into()));
    }

    #[test]
    fn shows_problems_that_matter() {
        let with = |problem, record| UpdateRecord {
            problem: Some(problem),
            ..record
        };
        for problem in [UpdateProblem::NotGenuine, UpdateProblem::NotInstalled] {
            assert_eq!(
                progress(&with(problem, ready(NEW))),
                UpdateProgress::Failed(problem)
            );
        }
        assert_eq!(
            progress(&with(UpdateProblem::NotGenuine, fresh_record())),
            UpdateProgress::Failed(UpdateProblem::NotGenuine)
        );
        // It is running, no matter what went wrong on the way.
        assert_eq!(
            progress(&with(UpdateProblem::NotInstalled, ready(RUNNING))),
            UpdateProgress::UpToDate
        );
    }

    #[test]
    fn mentions_a_missing_network_only_after_a_week() {
        let offline = |success_millis_ago: i64, record| UpdateRecord {
            problem: Some(UpdateProblem::NotReachable),
            last_success_at: Some(at(NOW.unix_millis - success_millis_ago)),
            ..record
        };
        let failed = UpdateProgress::Failed(UpdateProblem::NotReachable);
        assert_eq!(progress(&offline(7 * DAY, fresh_record())), failed);
        assert_eq!(
            progress(&offline(7 * DAY - 1, fresh_record())),
            UpdateProgress::UpToDate
        );
        assert_eq!(
            progress(&offline(8 * DAY, ready(NEW))),
            UpdateProgress::Ready(NEW.into())
        );
        let never = UpdateRecord {
            problem: Some(UpdateProblem::NotReachable),
            ..fresh_record()
        };
        assert_eq!(progress(&never), failed);
    }

    #[test]
    fn the_status_names_what_is_running() {
        let record = UpdateRecord {
            last_success_at: Some(at(5)),
            ..fresh_record()
        };
        let status = UpdateRules::find_status(&running_build(), &record, NOW);
        assert_eq!(status.running_version, RUNNING);
        assert_eq!(status.preferences, record.preferences);
        assert_eq!(status.last_success_at, Some(at(5)));
        let build = AppBuild {
            channel: None,
            ..running_build()
        };
        let status = UpdateRules::find_status(&build, &ready(NEW), NOW);
        assert_eq!(status.progress, UpdateProgress::NotSupported);
    }
}
