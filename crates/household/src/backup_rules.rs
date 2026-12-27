//! Decides when to back up, and which backups are kept.

use std::collections::BTreeSet;

use jiff::{
    ToSpan,
    civil::{Date, DateTime},
};
use mentalibra_core::{
    backup_status_entries::BackupStatusEntry,
    device_log::{HouseholdAccess, LogSheet},
    household::{AreaDocument, DeviceId, SheetId, Timestamp},
    household_document_mapper::HouseholdDocumentMapper,
    local_time::LocalTime,
    time_zone_conversion::TimeZoneConversion,
};
use mentalibra_store::backup::{BackupProblem, BackupSettings};

use crate::{
    backup_folder_provider::UNFINISHED, dialog::BackupStatus, household_devices::HouseholdDevices,
};

const HOUR: i64 = 60 * 60 * 1000;
const DAY: i64 = 24 * HOUR;

/// Not a whole day, so that the time of the backup does not move on daily.
const PAUSE_AFTER_BACKUP: i64 = 20 * HOUR;
/// Even without any change, so that everybody knows it still works.
const LONGEST_PAUSE: i64 = 7 * DAY;
const PAUSE_AFTER_FAILURE: i64 = HOUR;

/// Without a backup for this long, "Today" says so.
const OVERDUE_AFTER: i64 = 14 * DAY;
const PAUSE_AFTER_NOTICE: i64 = 7 * DAY;

const KEPT_ALWAYS: usize = 3;
const KEPT_DAYS: usize = 7;
const KEPT_MONTHS: usize = 3;
/// How long the last backup for an earlier sheet stays.
const KEPT_AFTER_NEW_SHEET: i32 = 30;

const EXTENSION: &str = ".mentalibra";
const TIME_FORMAT: &str = "%Y-%m-%d-%H%M%S";

/// Why a backup is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupTrigger {
    /// Somebody asked for it.
    Requested,
    /// It may be time for one.
    Scheduled,
}

/// A file of this device in the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupFileInfo {
    pub file_name: String,
    /// `None` if the file cannot be read right now.
    pub sheet_id: Option<SheetId>,
}

/// Decides about backups.
#[derive(Debug)]
pub struct BackupRules;

impl BackupRules {
    /// Whether to make a backup now with this content.
    pub fn is_due(
        settings: &BackupSettings,
        fingerprint: &[u8; 32],
        sheet_id: SheetId,
        trigger: BackupTrigger,
        now: Timestamp,
    ) -> bool {
        if trigger == BackupTrigger::Requested {
            return true;
        }
        let failed_at = settings.last_failure.map(|failure| failure.failed_at);
        if failed_at.is_some_and(|failed_at| is_within(failed_at, PAUSE_AFTER_FAILURE, now)) {
            return false;
        }
        settings.last_backup.as_ref().is_none_or(|last| {
            let pause = if last.fingerprint == *fingerprint {
                LONGEST_PAUSE
            } else {
                PAUSE_AFTER_BACKUP
            };
            last.sheet_id != sheet_id || !is_within(last.saved_at, pause, now)
        })
    }

    /// The valid sheet with its seal. Without the seal nobody could tell a
    /// real backup from an invented one.
    pub fn find_usable_sheet(
        access: &HouseholdAccess,
        family: &AreaDocument,
    ) -> Option<(LogSheet, [u8; 32])> {
        let sheet = access.valid_sheet?.sheet;
        let seal = HouseholdDocumentMapper::read_sheet_seal(family, sheet.sheet_id)?;
        Some((sheet, seal))
    }

    /// The beginning of the names of all files of this device. It says nothing
    /// about the household.
    pub fn create_prefix(label: &str) -> String {
        format!("Mentalibra-{label}-")
    }

    pub fn create_file_name(label: &str, local_time: &LocalTime) -> String {
        let saved_at = find_date_time(local_time).strftime(TIME_FORMAT);
        format!("{}{saved_at}{EXTENSION}", Self::create_prefix(label))
    }

    /// Which files of this device to delete, now that a new one was written.
    ///
    /// The last three always stay. Beyond them there is one for each of the
    /// last seven days and the last three months with a backup. For an earlier
    /// sheet only the last file stays, and only for a while: whoever has that
    /// sheet can open it.
    pub fn find_outdated_files(
        files: Vec<BackupFileInfo>,
        label: &str,
        sheet_id: SheetId,
        local_time: &LocalTime,
    ) -> Vec<String> {
        let now = find_date_time(local_time);
        let (unfinished, files): (Vec<_>, Vec<_>) = files
            .into_iter()
            .partition(|file| file.file_name.ends_with(UNFINISHED));
        let mut dated: Vec<_> = files
            .into_iter()
            .filter_map(|file| Some((read_time(&file.file_name, label)?, file)))
            .collect();
        // Newest first. What claims to be from the future was written while
        // the clock was wrong. It must not push out the others.
        dated.sort_by_key(|(saved_at, _)| std::cmp::Reverse((*saved_at <= now, *saved_at)));

        let is_former =
            |file: &BackupFileInfo| file.sheet_id.is_some_and(|former| former != sheet_id);
        let mut former_count = 0;
        let (mut days, mut months) = (BTreeSet::new(), BTreeSet::new());
        let mut outdated = Vec::new();
        for (position, (saved_at, file)) in dated.into_iter().enumerate() {
            let date = saved_at.date();
            let is_kept = if is_former(&file) {
                former_count += 1;
                former_count == 1 && is_recent(date, now.date())
            } else {
                let is_new_day = days.insert(date) && days.len() <= KEPT_DAYS;
                let is_new_month =
                    months.insert(date.first_of_month()) && months.len() <= KEPT_MONTHS;
                is_new_day || is_new_month
            };
            if position >= KEPT_ALWAYS && !is_kept {
                outdated.push(file.file_name);
            }
        }
        outdated.extend(unfinished.into_iter().map(|file| file.file_name));
        outdated
    }

    /// What the pages show. `entries` are what all devices told.
    pub fn find_status(
        settings: &BackupSettings,
        access: &HouseholdAccess,
        own_id: DeviceId,
        has_usable_sheet: bool,
        entries: &[BackupStatusEntry],
        local_time: &LocalTime,
    ) -> BackupStatus {
        let now = local_time.now;
        let last_saved_at = settings.last_backup.as_ref().map(|last| last.saved_at);
        // The day after tomorrow only exists for a clock that was wrong.
        let latest = local_time.today.saturating_add(1.day());
        let household_saved_on = entries
            .iter()
            .filter(|entry| entry.device_id != own_id && entry.saved_on <= latest)
            .map(|entry| entry.saved_on)
            .max();
        let joined_at = HouseholdDevices::find_active(access, own_id).map(|device| device.added_at);
        let is_known =
            |at: Option<Timestamp>| at.is_some_and(|at| is_within(at, OVERDUE_AFTER, now));
        let days = OVERDUE_AFTER / DAY;
        let is_known_elsewhere = household_saved_on
            .is_some_and(|day| day > local_time.today.saturating_sub(days.days()));
        // Whoever only just joined is not told off for a missing backup.
        let is_overdue = !is_known(last_saved_at) && !is_known(joined_at) && !is_known_elsewhere;
        let is_dismissed = settings
            .notice_dismissed_at
            .is_some_and(|at| is_within(at, PAUSE_AFTER_NOTICE, now));
        BackupStatus {
            folder_name: settings
                .folder
                .as_ref()
                .map(|folder| folder.display_name.clone()),
            last_saved_at,
            has_usable_sheet,
            household_saved_on,
            is_notice_due: is_overdue && !is_dismissed,
            problem: settings.last_failure.map(|failure| failure.problem),
        }
    }

    /// Whether what was read back is what was written.
    pub fn check_copy(written: &[u8], read: &[u8]) -> Result<(), BackupProblem> {
        if written == read {
            Ok(())
        } else {
            Err(BackupProblem::Damaged)
        }
    }
}

/// Whether `at` is less than `length` ago. A time in the future is not: the
/// clock was wrong then, and nobody should wait for it.
fn is_within(at: Timestamp, length: i64, now: Timestamp) -> bool {
    (0..length).contains(&now.unix_millis.saturating_sub(at.unix_millis))
}

fn is_recent(date: Date, today: Date) -> bool {
    date > today.saturating_sub(KEPT_AFTER_NEW_SHEET.days())
}

fn find_date_time(local_time: &LocalTime) -> DateTime {
    TimeZoneConversion::to_datetime(local_time.now, &local_time.time_zone)
        .unwrap_or_else(|_| local_time.today.to_datetime(jiff::civil::Time::MIN))
}

fn read_time(file_name: &str, label: &str) -> Option<DateTime> {
    let saved_at = file_name
        .strip_prefix(&BackupRules::create_prefix(label))?
        .strip_suffix(EXTENSION)?;
    DateTime::strptime(TIME_FORMAT, saved_at).ok()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use mentalibra_store::backup::{BackupFailure, BackupFolder, BackupRecord};

    use super::*;
    use crate::{
        session::Session,
        setup_interactors::test_data::{PIN, TestDevice, draft, valid_sheet},
    };

    const LABEL: &str = "0a1b2c3d";

    fn at(millis: i64) -> Timestamp {
        Timestamp {
            unix_millis: millis,
        }
    }

    fn sheet_id(number: u8) -> SheetId {
        SheetId::from_bytes([number; 16])
    }

    fn settings() -> BackupSettings {
        BackupSettings {
            label: LABEL.into(),
            folder: Some(BackupFolder {
                location: "D:\\Backups".into(),
                display_name: "Backups".into(),
            }),
            last_backup: None,
            last_failure: None,
            notice_dismissed_at: None,
        }
    }

    fn after_backup(saved_at: i64) -> BackupSettings {
        BackupSettings {
            last_backup: Some(BackupRecord {
                saved_at: at(saved_at),
                fingerprint: [1; 32],
                sheet_id: sheet_id(1),
            }),
            ..settings()
        }
    }

    fn is_due(settings: &BackupSettings, content: u8, sheet: u8, now: i64) -> bool {
        let trigger = BackupTrigger::Scheduled;
        BackupRules::is_due(settings, &[content; 32], sheet_id(sheet), trigger, at(now))
    }

    #[test]
    fn a_change_is_backed_up_daily_and_no_change_weekly() {
        assert!(is_due(&settings(), 1, 1, 0), "the first one");
        let settings = after_backup(DAY);
        for (content, hours, expected) in [
            (2, 0, false),
            (2, 19, false),
            (2, 20, true),
            (1, 20, false),
            (1, 7 * 24 - 1, false),
            (1, 7 * 24, true),
            // The clock was set back.
            (2, -1, true),
        ] {
            let is_due = is_due(&settings, content, 1, DAY + hours * HOUR);
            assert_eq!(is_due, expected, "{content} after {hours}");
        }
        assert!(is_due(&settings, 1, 2, DAY), "a new sheet");
        let trigger = BackupTrigger::Requested;
        let now = at(DAY);
        assert!(BackupRules::is_due(
            &settings,
            &[1; 32],
            sheet_id(1),
            trigger,
            now
        ));
    }

    #[test]
    fn a_failure_is_not_repeated_at_once() {
        let mut settings = settings();
        settings.last_failure = Some(BackupFailure {
            problem: BackupProblem::NoSpace,
            failed_at: at(DAY),
        });
        assert!(!is_due(&settings, 1, 1, DAY + HOUR - 1));
        assert!(is_due(&settings, 1, 1, DAY + HOUR));
        assert!(is_due(&settings, 1, 1, DAY - 1), "the clock was set back");
    }

    /// Noon in Berlin.
    fn noon(day: Date) -> LocalTime {
        let time_zone = "Europe/Berlin";
        let now = day.at(12, 0, 0, 0).in_tz(time_zone).unwrap().timestamp();
        LocalTime {
            now: at(now.as_millisecond()),
            today: day,
            time_zone: time_zone.into(),
        }
    }

    fn file(day: Date, sheet: u8) -> BackupFileInfo {
        BackupFileInfo {
            file_name: BackupRules::create_file_name(LABEL, &noon(day)),
            sheet_id: Some(sheet_id(sheet)),
        }
    }

    /// Days of the files that stay, newest first.
    fn kept(files: &[BackupFileInfo], today: Date) -> Vec<String> {
        let outdated =
            BackupRules::find_outdated_files(files.to_vec(), LABEL, sheet_id(1), &noon(today));
        let is_kept = |file: &&BackupFileInfo| !outdated.contains(&file.file_name);
        let mut kept: Vec<_> = files
            .iter()
            .filter(is_kept)
            .map(|file| file.file_name[20..30].to_owned())
            .collect();
        kept.sort();
        kept.reverse();
        kept
    }

    fn daily(first: Date, count: i32) -> Vec<BackupFileInfo> {
        (0..count)
            .map(|day| file(first.saturating_add(day.days()), 1))
            .collect()
    }

    #[test]
    fn a_file_name_says_nothing_about_the_household() {
        let name = BackupRules::create_file_name(LABEL, &noon(date(2027, 1, 5)));
        assert_eq!(name, "Mentalibra-0a1b2c3d-2027-01-05-120000.mentalibra");
    }

    #[test]
    fn seven_days_and_three_months_stay() {
        let files = daily(date(2026, 9, 1), 127);
        let expected = [
            "2027-01-05",
            "2027-01-04",
            "2027-01-03",
            "2027-01-02",
            "2027-01-01",
            "2026-12-31",
            "2026-12-30",
            "2026-11-30",
        ];
        assert_eq!(kept(&files, date(2027, 1, 5)), expected);
    }

    #[test]
    fn the_last_three_files_always_stay() {
        let day = date(2027, 1, 5);
        let names: Vec<_> = (0..5)
            .map(|second| {
                let mut local_time = noon(day);
                local_time.now.unix_millis -= second * 1000;
                BackupFileInfo {
                    file_name: BackupRules::create_file_name(LABEL, &local_time),
                    sheet_id: Some(sheet_id(1)),
                }
            })
            .collect();
        let outdated =
            BackupRules::find_outdated_files(names.clone(), LABEL, sheet_id(1), &noon(day));
        assert_eq!(
            outdated,
            [names[3].file_name.clone(), names[4].file_name.clone()]
        );
        let old = daily(date(2020, 1, 1), 3);
        assert_eq!(kept(&old, day).len(), 3);
    }

    #[test]
    fn files_from_the_future_do_not_push_out_the_others() {
        let mut files = daily(date(2030, 1, 1), 10);
        let new = daily(date(2027, 1, 3), 3);
        files.extend(new);
        let kept = kept(&files, date(2027, 1, 5));
        assert_eq!(
            kept[kept.len() - 3..],
            ["2027-01-05", "2027-01-04", "2027-01-03"]
        );
    }

    #[test]
    fn for_a_former_sheet_only_the_last_file_stays_for_a_while() {
        let mut files: Vec<_> = (1..=10).map(|day| file(date(2027, 1, day), 2)).collect();
        files.extend(daily(date(2027, 1, 11), 3));
        let expected = ["2027-01-13", "2027-01-12", "2027-01-11", "2027-01-10"];
        assert_eq!(kept(&files, date(2027, 1, 13)), expected);
        assert_eq!(kept(&files, date(2027, 2, 8)), expected);
        assert_eq!(kept(&files, date(2027, 2, 9)), expected[..3]);
        // Until then the last three stay, whatever their sheet.
        assert_eq!(kept(&files[..11], date(2027, 1, 11)).len(), 3);
    }

    #[test]
    fn only_files_of_this_device_are_deleted() {
        let mut files = daily(date(2020, 1, 1), 9);
        files.truncate(6);
        let unfinished = format!("{}.part", files[0].file_name);
        let others = [
            unfinished.as_str(),
            "Mentalibra-0a1b2c3d-holiday.mentalibra",
            "Mentalibra-ffffffff-2019-01-01-120000.mentalibra",
            "Mentalibra-0a1b2c3d-2019-01-01-120000.txt",
        ];
        files.extend(others.map(|file_name| BackupFileInfo {
            file_name: file_name.into(),
            sheet_id: None,
        }));
        let today = noon(date(2027, 1, 5));
        let outdated = BackupRules::find_outdated_files(files, LABEL, sheet_id(1), &today);
        assert_eq!(outdated, [unfinished], "a week with backups stays");
    }

    fn access() -> (HouseholdAccess, DeviceId) {
        let session = Session::default();
        TestDevice::new()
            .launch_app(&session)
            .create_household(&draft(), PIN)
            .unwrap();
        let mut access = session.read_known_devices().access;
        access.devices[0].added_at = at(0);
        (access, session.read_locked_keyring().device_id)
    }

    fn status(settings: &BackupSettings, saved_on: Option<Date>, today: Date) -> BackupStatus {
        let (access, own_id) = access();
        let other = DeviceId::from_bytes([7; 16]);
        let own = BackupStatusEntry {
            device_id: own_id,
            saved_on: today,
        };
        let entries: Vec<_> = saved_on
            .map(|saved_on| BackupStatusEntry {
                device_id: other,
                saved_on,
            })
            .into_iter()
            .chain([own])
            .collect();
        BackupRules::find_status(settings, &access, own_id, true, &entries, &noon(today))
    }

    #[test]
    fn a_backup_is_missed_after_two_weeks() {
        let today = date(2027, 1, 20);
        let now = noon(today).now.unix_millis;
        assert!(status(&settings(), None, today).is_notice_due);
        for (age, is_due) in [(0, false), (14 * DAY - 1, false), (14 * DAY, true)] {
            let status = status(&after_backup(now - age), None, today);
            assert_eq!(status.is_notice_due, is_due, "{age}");
            assert_eq!(status.last_saved_at, Some(at(now - age)));
        }
        for (saved_on, is_due) in [
            (date(2027, 1, 7), false),
            (date(2027, 1, 6), true),
            (date(2027, 1, 21), false),
            (date(2027, 1, 22), true),
        ] {
            let status = status(&settings(), Some(saved_on), today);
            assert_eq!(status.is_notice_due, is_due, "{saved_on}");
        }
    }

    #[test]
    fn whoever_only_just_joined_is_not_reminded() {
        let (access, own_id) = access();
        for (day, is_due) in [(date(1970, 1, 14), false), (date(1970, 1, 15), true)] {
            let status =
                BackupRules::find_status(&settings(), &access, own_id, true, &[], &noon(day));
            assert_eq!(status.is_notice_due, is_due, "{day}");
        }
    }

    #[test]
    fn a_dismissed_notice_comes_back_after_a_week() {
        let today = date(2027, 1, 20);
        let now = noon(today).now.unix_millis;
        for (age, is_due) in [(7 * DAY - 1, false), (7 * DAY, true)] {
            let settings = BackupSettings {
                notice_dismissed_at: Some(at(now - age)),
                ..settings()
            };
            assert_eq!(status(&settings, None, today).is_notice_due, is_due);
        }
    }

    #[test]
    fn the_status_names_folder_and_problem() {
        let mut settings = settings();
        settings.last_failure = Some(BackupFailure {
            problem: BackupProblem::FolderGone,
            failed_at: at(0),
        });
        let status = status(&settings, Some(date(2027, 1, 7)), date(2027, 1, 20));
        assert_eq!(
            status,
            BackupStatus {
                folder_name: Some("Backups".into()),
                last_saved_at: None,
                has_usable_sheet: true,
                household_saved_on: Some(date(2027, 1, 7)),
                is_notice_due: false,
                problem: Some(BackupProblem::FolderGone),
            }
        );
    }

    #[test]
    fn a_sheet_needs_its_seal() {
        let session = Session::default();
        TestDevice::new()
            .launch_app(&session)
            .create_household(&draft(), PIN)
            .unwrap();
        let family = session.read_open_household().into_family_area().document;
        let mut access = session.read_known_devices().access;
        assert_eq!(BackupRules::find_usable_sheet(&access, &family), None);
        access.valid_sheet = Some(valid_sheet(1, DeviceId::from_bytes([1; 16])));
        assert_eq!(BackupRules::find_usable_sheet(&access, &family), None);
        let sheet = valid_sheet(1, DeviceId::from_bytes([1; 16])).sheet;
        let family = HouseholdDocumentMapper::write_sheet_seal(family, sheet.sheet_id, &[7; 32]);
        let found = BackupRules::find_usable_sheet(&access, &family);
        assert_eq!(found, Some((sheet, [7; 32])));
    }

    #[test]
    fn a_copy_must_be_the_same() {
        assert_eq!(BackupRules::check_copy(b"a", b"a"), Ok(()));
        let differs = BackupRules::check_copy(b"a", b"b");
        assert_eq!(differs, Err(BackupProblem::Damaged));
    }
}
