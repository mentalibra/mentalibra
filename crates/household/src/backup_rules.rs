//! Decides when to back up, and which backups are kept.

use std::collections::BTreeSet;

use jiff::ToSpan;
use mentalibra_core::{
    backup_status_entries::BackupStatusEntry,
    device_log::{EntryId, HouseholdAccess, LogSheet, ValidSheet},
    household::{AreaDocument, DeviceId, SheetId, Timestamp},
    household_document_mapper::HouseholdDocumentMapper,
    local_time::LocalTime,
    time_zone_conversion::TimeZoneConversion,
};
use mentalibra_store::{
    backup::{BackupSettings, FormerSheet, SealedPersonalKey, WrittenFile},
    backup_codec::MAX_FILE_BYTES,
    keys::{EncryptedArea, Keyring},
    message_signer::MessageSigner,
};

use crate::{
    backup_file_name_codec::{BackupFileName, BackupFileNameCodec},
    dialog::BackupStatus,
    household_devices::HouseholdDevices,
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

/// Half of what a file may hold is always there for the family area.
const MAX_PRIVATE_BYTES: usize = MAX_FILE_BYTES / 2;

const KEPT_ALWAYS: usize = 3;
const KEPT_DAYS: usize = 7;
const KEPT_MONTHS: usize = 3;
/// How long the last backup for an earlier sheet stays.
const KEPT_AFTER_NEW_SHEET: i64 = 30 * DAY;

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
    /// `None` if the file is not as this device wrote it, or cannot be read
    /// right now.
    pub written: Option<WrittenFile>,
}

/// Decides about backups.
#[derive(Debug)]
pub struct BackupRules;

impl BackupRules {
    /// Whether to make a backup now with this content. A new sheet of either
    /// kind is a reason, but not that the private area cannot be included right
    /// now: only opening it helps.
    pub fn is_due(
        settings: &BackupSettings,
        fingerprint: &[u8; 32],
        sheet_id: SheetId,
        personal_sheet: Option<SheetId>,
        trigger: BackupTrigger,
        now: Timestamp,
    ) -> bool {
        if trigger == BackupTrigger::Requested {
            return true;
        }
        let has_just_failed = settings.last_failure.is_some_and(|failure| {
            failure.sheet_id == Some(sheet_id)
                && is_within(failure.failed_at, PAUSE_AFTER_FAILURE, now)
        });
        if has_just_failed {
            return false;
        }
        let has_new_personal_sheet =
            personal_sheet.is_some() && personal_sheet != settings.last_personal_sheet;
        settings.last_backup.as_ref().is_none_or(|last| {
            let pause = if last.fingerprint == *fingerprint {
                LONGEST_PAUSE
            } else {
                PAUSE_AFTER_BACKUP
            };
            last.sheet_id != sheet_id
                || has_new_personal_sheet
                || !is_within(last.saved_at, pause, now)
        })
    }

    /// The valid sheet with its seal. Without the seal nobody could tell a
    /// real backup from an invented one. It counts only if the device that
    /// replaced the sheet signed it: a wrong one would be noticed no earlier
    /// than when somebody needs the backup.
    pub fn find_usable_sheet(
        access: &HouseholdAccess,
        household_anchor: EntryId,
        family: &AreaDocument,
    ) -> Option<(LogSheet, [u8; 32])> {
        let ValidSheet {
            sheet, created_by, ..
        } = access.valid_sheet?;
        let mut devices = access.devices.iter();
        let created_by = devices.find(|device| device.device_id == created_by)?;
        let endpoint = &created_by.public_keys.endpoint;
        HouseholdDocumentMapper::read_sheet_seals(family, sheet.sheet_id)
            .iter()
            .find(|seal| {
                MessageSigner::verify_seal(seal, household_anchor, sheet.sheet_id, endpoint)
            })
            .map(|signed| (sheet, signed.seal))
    }

    /// The file of the private area with the key for the personal sheet. `None`
    /// if the sheet would not open it: then the area has to be opened once, so
    /// that this device can wrap the key again. `None` too if it is so large that
    /// what the household shares might not fit any more.
    pub fn find_private_part(
        keyring: &Keyring,
        kept: Option<(SealedPersonalKey, EncryptedArea)>,
    ) -> Option<(SealedPersonalKey, EncryptedArea)> {
        let own = &keyring.personal_key_wrapped;
        let (personal_key, file) = kept.filter(|(_, file)| file.area_id == own.area_id)?;
        let key = &personal_key.wrapped_key;
        let is_fitting = key.area_id == file.area_id && key.version == file.key_version;
        let is_small = file.ciphertext.len() <= MAX_PRIVATE_BYTES;
        (is_fitting && is_small).then_some((personal_key, file))
    }

    /// The sheets this device made backups for earlier, once there is one for
    /// `sheet_id`.
    pub fn find_former_sheets(
        settings: &BackupSettings,
        sheet_id: SheetId,
        now: Timestamp,
    ) -> Vec<FormerSheet> {
        let last = settings.last_backup.as_ref().map(|last| FormerSheet {
            sheet_id: last.sheet_id,
            replaced_at: now,
        });
        let mut sheets = settings.former_sheets.clone();
        // A sheet never comes back, but it may be listed already.
        sheets.extend(last.filter(|last| !sheets.iter().any(|one| one.sheet_id == last.sheet_id)));
        sheets.retain(|sheet| sheet.sheet_id != sheet_id);
        sheets
    }

    /// Which files of this device to delete, now that a new one was written.
    ///
    /// The last three always stay. Beyond them there is one for each of the
    /// last seven days and the last three months with a backup. For every
    /// former sheet only the last file stays, and only for a while: whoever has
    /// that sheet can open it. The last file with a private part stays, too, as
    /// long as the recovery sheet for it counts. A file that is not whole takes the place of no
    /// other one. It is left alone, like everything whose sheet is unknown.
    pub fn find_outdated_files(
        files: Vec<BackupFileInfo>,
        label: &str,
        sheet_id: SheetId,
        former_sheets: &[FormerSheet],
        last_private_file: Option<[u8; 32]>,
        local_time: &LocalTime,
    ) -> Vec<String> {
        let now = TimeZoneConversion::read_clock_face(local_time);
        let (unfinished, files): (Vec<_>, Vec<_>) = files
            .into_iter()
            .filter_map(|file| Some((BackupFileNameCodec::decode(&file.file_name, label)?, file)))
            .partition(|(name, _)| name.is_unfinished);
        let find_former = |id| former_sheets.iter().find(|former| former.sheet_id == id);
        let mut dated: Vec<_> = files
            .into_iter()
            .filter_map(|(name, file)| {
                let written = file.written?;
                let former = find_former(written.sheet_id);
                let is_known = written.sheet_id == sheet_id || former.is_some();
                let is_last_private = last_private_file == Some(written.digest);
                is_known.then_some((name.saved_at, former, is_last_private, file.file_name))
            })
            .collect();
        // Newest first. What claims to be from the future was written while
        // the clock was wrong. It must not push out the others.
        dated.sort_by_key(|(saved_at, ..)| std::cmp::Reverse((*saved_at <= now, *saved_at)));

        let mut seen = BTreeSet::new();
        let (mut days, mut months) = (BTreeSet::new(), BTreeSet::new());
        let mut outdated = Vec::new();
        for (position, (saved_at, former, is_last_private, file_name)) in
            dated.into_iter().enumerate()
        {
            let date = saved_at.date();
            let is_kept = if let Some(former) = former {
                seen.insert(former.sheet_id) && is_recent(former, local_time.now)
            } else {
                let is_new_day = days.insert(date) && days.len() <= KEPT_DAYS;
                let is_new_month =
                    months.insert(date.first_of_month()) && months.len() <= KEPT_MONTHS;
                is_new_day || is_new_month || is_last_private
            };
            if position >= KEPT_ALWAYS && !is_kept {
                outdated.push(file_name);
            }
        }
        // A newer one may still be written by another window of the app.
        let yesterday = now.saturating_sub(1.day());
        let is_abandoned = |name: &BackupFileName| name.saved_at < yesterday;
        let abandoned = unfinished
            .into_iter()
            .filter(|(name, _)| is_abandoned(name));
        outdated.extend(abandoned.map(|(_, file)| file.file_name));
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
        let personal_key = settings.personal_key.as_ref();
        let personal_sheet = personal_key.map(|key| key.sheet.sheet_id);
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
            personal_sheet_id: personal_sheet.map(|sheet_id| sheet_id.to_string()),
            includes_private_area: settings.last_backup.is_some()
                && settings.last_personal_sheet.is_some()
                && settings.last_personal_sheet == personal_sheet,
        }
    }
}

/// Whether `at` is less than `length` ago. A time in the future is not: the
/// clock was wrong then, and nobody should wait for it.
fn is_within(at: Timestamp, length: i64, now: Timestamp) -> bool {
    (0..length).contains(&now.unix_millis.saturating_sub(at.unix_millis))
}

/// Also if the clock was wrong when the sheet was replaced: better one file too
/// many.
fn is_recent(former: &FormerSheet, now: Timestamp) -> bool {
    now.unix_millis
        .saturating_sub(former.replaced_at.unix_millis)
        < KEPT_AFTER_NEW_SHEET
}

#[cfg(test)]
mod tests {
    use jiff::civil::{Date, date};
    use mentalibra_core::{
        area_merge::AreaMerge,
        household::{AreaId, WrappedKey},
    };
    use mentalibra_store::{
        backup::{BackupFailure, BackupFolder, BackupProblem, BackupRecord},
        keys::DeviceSecrets,
        secret_provider::SecretProvider,
    };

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
            former_sheets: Vec::new(),
            written_files: Vec::new(),
            notice_dismissed_at: None,
            personal_key: None,
            last_personal_sheet: None,
            last_private_file: None,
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
        is_private_due(settings, (content, sheet, None), now)
    }

    /// The content, the recovery sheet and the personal sheet.
    fn is_private_due(
        settings: &BackupSettings,
        (content, sheet, personal): (u8, u8, Option<u8>),
        now: i64,
    ) -> bool {
        BackupRules::is_due(
            settings,
            &[content; 32],
            sheet_id(sheet),
            personal.map(sheet_id),
            BackupTrigger::Scheduled,
            at(now),
        )
    }

    #[test]
    fn a_new_personal_sheet_is_backed_up_at_once() {
        let mut settings = after_backup(DAY);
        let is_due = |settings: &_, personal| is_private_due(settings, (1, 1, personal), DAY);
        assert!(is_due(&settings, Some(5)), "the first one");
        settings.last_personal_sheet = Some(sheet_id(5));
        assert!(!is_due(&settings, Some(5)));
        assert!(is_due(&settings, Some(6)));
        assert!(!is_due(&settings, None), "it would not open the area");
    }

    fn personal_key(area: u8, version: u32) -> SealedPersonalKey {
        SealedPersonalKey {
            sheet: valid_sheet(5, DeviceId::from_bytes([1; 16])).sheet,
            wrapped_key: WrappedKey {
                area_id: AreaId::from_bytes([area; 16]),
                version,
                ephemeral_public: [1; 32],
                nonce: [2; 24],
                ciphertext: Vec::new(),
            },
        }
    }

    #[test]
    fn the_private_part_needs_a_key_that_fits() {
        let session = Session::default();
        TestDevice::new()
            .launch_app(&session)
            .create_household(&draft(), PIN)
            .unwrap();
        let mut keyring = session.read_locked_keyring();
        keyring.personal_key_wrapped.area_id = AreaId::from_bytes([7; 16]);
        let file = |area, key_version| EncryptedArea {
            format: 1,
            area_id: AreaId::from_bytes([area; 16]),
            key_version,
            nonce: [3; 24],
            ciphertext: Vec::new(),
        };
        let find = |key: Option<SealedPersonalKey>, file| {
            BackupRules::find_private_part(&keyring, key.zip(file))
        };
        let (key, own) = (personal_key(7, 2), file(7, 2));
        let found = find(Some(key.clone()), Some(own.clone()));
        assert_eq!(found, Some((key.clone(), own.clone())));
        let sized = |length| EncryptedArea {
            ciphertext: vec![0; length],
            ..own.clone()
        };
        assert_eq!(MAX_PRIVATE_BYTES, 32 * 1024 * 1024);
        assert!(find(Some(key.clone()), Some(sized(MAX_PRIVATE_BYTES))).is_some());
        for (name, key, file) in [
            (
                "too large",
                Some(key.clone()),
                Some(sized(MAX_PRIVATE_BYTES + 1)),
            ),
            ("no sheet", None, Some(own.clone())),
            ("no file", Some(key.clone()), None),
            ("older key", Some(personal_key(7, 1)), Some(own.clone())),
            ("other key", Some(personal_key(8, 2)), Some(own)),
            ("other file", Some(key.clone()), Some(file(8, 2))),
            ("other area", Some(personal_key(8, 2)), Some(file(8, 2))),
        ] {
            assert_eq!(find(key, file), None, "{name}");
        }
    }

    #[test]
    fn the_status_tells_whether_the_private_area_is_backed_up() {
        let show = |settings: &BackupSettings| {
            let status = status(settings, None, date(2027, 1, 20));
            (status.personal_sheet_id, status.includes_private_area)
        };
        assert_eq!(show(&settings()), (None, false));
        let personal_key = personal_key(7, 1);
        let id = personal_key.sheet.sheet_id;
        let mut settings = after_backup(0);
        settings.personal_key = Some(personal_key);
        assert_eq!(show(&settings), (Some(id.to_string()), false));
        settings.last_personal_sheet = Some(sheet_id(6));
        let expected = (Some(id.to_string()), false);
        assert_eq!(show(&settings), expected, "only the former sheet opens it");
        settings.last_personal_sheet = Some(id);
        assert_eq!(show(&settings), (Some(id.to_string()), true));
        settings.last_backup = None;
        assert!(!show(&settings).1, "another folder");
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
            None,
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
            sheet_id: Some(sheet_id(1)),
        });
        assert!(!is_due(&settings, 1, 1, DAY + HOUR - 1));
        assert!(is_due(&settings, 1, 2, DAY), "a new sheet");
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
            file_name: BackupFileNameCodec::encode(LABEL, day.at(12, 0, 0, 0)),
            written: written(sheet),
        }
    }

    #[expect(clippy::unnecessary_wraps)]
    fn written(sheet: u8) -> Option<WrittenFile> {
        Some(WrittenFile {
            digest: [0; 32],
            sheet_id: sheet_id(sheet),
        })
    }

    /// Days of the files that stay, newest first.
    fn kept(files: &[BackupFileInfo], today: Date) -> Vec<String> {
        kept_after(files, today, &[])
    }

    /// `replaced` tells which sheets were replaced at noon of which day.
    fn kept_after(files: &[BackupFileInfo], today: Date, replaced: &[(u8, Date)]) -> Vec<String> {
        let former: Vec<_> = replaced
            .iter()
            .map(|(sheet, day)| FormerSheet {
                sheet_id: sheet_id(*sheet),
                replaced_at: noon(*day).now,
            })
            .collect();
        let files_now = files.to_vec();
        let today = noon(today);
        let outdated =
            BackupRules::find_outdated_files(files_now, LABEL, sheet_id(1), &former, None, &today);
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
                let saved_at = day.at(11, 59, 9 - second, 0);
                BackupFileInfo {
                    file_name: BackupFileNameCodec::encode(LABEL, saved_at),
                    written: written(1),
                }
            })
            .collect();
        let outdated = BackupRules::find_outdated_files(
            names.clone(),
            LABEL,
            sheet_id(1),
            &[],
            None,
            &noon(day),
        );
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
        // However old the file was when the sheet was replaced.
        let replaced = [(2, date(2027, 6, 1))];
        assert_eq!(kept_after(&files, date(2027, 6, 1), &replaced), expected);
        assert_eq!(kept_after(&files, date(2027, 6, 30), &replaced), expected);
        assert_eq!(
            kept_after(&files, date(2027, 7, 1), &replaced),
            expected[..3]
        );
        // The clock was ahead when the sheet was replaced.
        assert_eq!(kept_after(&files, date(2027, 1, 13), &replaced), expected);
        // Until then the last three stay, whatever their sheet.
        let kept = kept_after(&files[..11], date(2028, 1, 11), &replaced);
        assert_eq!(kept.len(), 3);
    }

    #[test]
    fn every_former_sheet_keeps_a_file_of_its_own() {
        let mut files = vec![
            file(date(2027, 1, 1), 2),
            file(date(2027, 1, 2), 2),
            file(date(2027, 1, 3), 3),
        ];
        files.extend(daily(date(2027, 1, 4), 3));
        let today = date(2027, 1, 6);
        let kept = kept_after(&files, today, &[(2, today), (3, today)]);
        assert_eq!(
            kept,
            [
                "2027-01-06",
                "2027-01-05",
                "2027-01-04",
                "2027-01-03",
                "2027-01-02"
            ]
        );
    }

    /// A program that syncs the folder left three damaged files.
    #[test]
    fn damaged_files_do_not_push_out_the_last_whole_one() {
        let mut files = vec![file(date(2020, 1, 1), 1)];
        files.extend((1..=9).map(|day| BackupFileInfo {
            written: None,
            ..file(date(2027, 1, day), 1)
        }));
        files.push(file(date(2027, 1, 10), 1));
        assert_eq!(kept(&files, date(2027, 1, 10)).len(), files.len());
        let unknown = file(date(2019, 1, 1), 9);
        files.push(unknown);
        assert_eq!(kept(&files, date(2027, 1, 10)).len(), files.len());
    }

    #[test]
    fn a_sheet_is_remembered_once_it_is_replaced() {
        let settings = after_backup(DAY);
        let now = at(2 * DAY);
        let former = |settings: &BackupSettings, sheet, now| {
            BackupRules::find_former_sheets(settings, sheet_id(sheet), now)
        };
        assert_eq!(former(&settings, 1, now), []);
        let first = FormerSheet {
            sheet_id: sheet_id(1),
            replaced_at: now,
        };
        assert_eq!(former(&settings, 2, now), [first]);
        let settings = BackupSettings {
            former_sheets: vec![first],
            ..settings
        };
        assert_eq!(former(&settings, 2, at(3 * DAY)), [first], "the first time");
    }

    #[test]
    fn only_abandoned_files_of_this_device_are_deleted() {
        let today = date(2027, 1, 5);
        let mut files = daily(date(2020, 1, 1), 6);
        let other_name = |file_name: &str| BackupFileInfo {
            file_name: file_name.into(),
            written: written(1),
        };
        let abandoned = format!("{}.01234567.part", file(date(2027, 1, 3), 1).file_name);
        let in_use = format!("{}.01234567.part", file(date(2027, 1, 4), 1).file_name);
        for name in [
            abandoned.as_str(),
            &in_use,
            "Mentalibra-0a1b2c3d-holiday.mentalibra",
            "Mentalibra-ffffffff-2019-01-01-120000.mentalibra",
        ] {
            files.push(other_name(name));
        }
        let outdated =
            BackupRules::find_outdated_files(files, LABEL, sheet_id(1), &[], None, &noon(today));
        assert_eq!(outdated, [abandoned], "a week with backups stays");
    }

    /// Later files of the same day would push it out.
    #[test]
    fn the_last_file_with_a_private_part_stays() {
        let day = date(2027, 1, 20);
        let files: Vec<_> = (1..=6u8)
            .map(|hour| BackupFileInfo {
                written: Some(WrittenFile {
                    digest: [hour; 32],
                    sheet_id: sheet_id(1),
                }),
                file_name: BackupFileNameCodec::encode(LABEL, day.at(hour.cast_signed(), 0, 0, 0)),
            })
            .collect();
        let find = |private, former: &[FormerSheet], sheet| {
            let files = files.clone();
            let outdated = BackupRules::find_outdated_files(
                files,
                LABEL,
                sheet_id(sheet),
                former,
                private,
                &noon(day),
            );
            outdated.len()
        };
        assert_eq!(find(None, &[], 1), 3);
        assert_eq!(find(Some([2; 32]), &[], 1), 2);
        assert_eq!(find(Some([9; 32]), &[], 1), 3, "gone already");
        let former = FormerSheet {
            sheet_id: sheet_id(1),
            replaced_at: at(0),
        };
        let after_a_new_sheet = find(Some([2; 32]), &[former], 2);
        assert_eq!(after_a_new_sheet, 3, "nobody may open it any more");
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
            sheet_id: None,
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
                personal_sheet_id: None,
                includes_private_area: false,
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
        let known = session.read_known_devices();
        let (mut access, anchor) = (known.access, known.log.household_anchor);
        let find = BackupRules::find_usable_sheet;
        assert_eq!(find(&access, anchor, &family), None);
        let keyring = session.read_locked_keyring();
        let valid = valid_sheet(1, keyring.device_id);
        let sheet = valid.sheet;
        access.valid_sheet = Some(valid);
        assert_eq!(find(&access, anchor, &family), None);
        let sealed_by = |family: &AreaDocument, secrets: &DeviceSecrets| {
            let id = sheet.sheet_id;
            let seal = MessageSigner::sign_seal([7; 32], anchor, id, &secrets.endpoint);
            HouseholdDocumentMapper::write_sheet_seal(family.clone(), id, &seal)
        };
        let own = sealed_by(&family, &keyring.device_secrets);
        assert_eq!(find(&access, anchor, &own), Some((sheet, [7; 32])));
        // Another device of the household puts its own seal there.
        let tablet = SecretProvider::draw_device_secrets();
        let foreign = sealed_by(&family, &tablet);
        assert_eq!(find(&access, anchor, &foreign), None);
        let both = AreaMerge::run(own, foreign).unwrap().document;
        assert_eq!(find(&access, anchor, &both), Some((sheet, [7; 32])));
        access.valid_sheet = Some(valid_sheet(1, DeviceId::from_bytes([1; 16])));
        assert_eq!(find(&access, anchor, &both), None, "by nobody we know");
    }
}
