//! When the next reminder comes and what it says.

use jiff::civil::{Date, DateTime};

use crate::{
    household::Timestamp,
    local_time::LocalTime,
    morning_summary::MorningSummary,
    planned_reminders::{PlannedReminder, PlannedReminders, to_timestamp},
    quiet_hours::QuietHours,
    reminder::{
        NotificationChannel, ReminderBundle, ReminderItem, ReminderItemKind, ReminderKey,
        ReminderSources, ReminderSubject,
    },
    reminder_history::ReminderHistory,
    time_zone_conversion::TimeZoneConversion,
};

const MINUTE: i64 = 60_000;

/// Reminders this close together come at once. An alarm this late still
/// counts as in time.
const CLOSE: i64 = 15 * MINUTE;

/// Rhythms are worked out for 35 days from yesterday on. Before they run out,
/// the alarm rings without showing anything, only to look again.
const LONGEST_WAIT: i64 = 33 * 24 * 60 * MINUTE;

/// Decides for one alarm what it is set to and what is shown when it rings.
/// Both follow from the same list, so that it never rings in vain.
#[derive(Debug)]
pub struct ReminderSchedule;

impl ReminderSchedule {
    /// When to look again. That is now if something was missed. `None` if
    /// this device does not remind at all.
    pub fn find_next(sources: &ReminderSources, local_time: &LocalTime) -> Option<Timestamp> {
        let preferences = &sources.preferences;
        let is_on = preferences.is_push_on || preferences.morning_summary_at.is_some();
        if sources.device.is_silent || !is_on {
            return None;
        }
        let schedule = Schedule::new(sources, local_time);
        if schedule.has_missed() {
            return Some(schedule.find_quiet_end().unwrap_or(local_time.now));
        }
        // Nothing of it was missed, so all of it is still to come.
        let upcoming = schedule.planned.iter().map(|planned| planned.at);
        let tomorrow = local_time.today.tomorrow().ok();
        let tomorrow = tomorrow.and_then(|day| find_new_summary(sources, day, local_time));
        upcoming
            .chain(schedule.next_summary)
            .chain(tomorrow)
            .chain([add(local_time.now, LONGEST_WAIT)])
            .min()
    }

    /// What is to be shown now, all at once however long this device was off:
    /// at most one bundle of each kind.
    pub fn list_due(sources: &ReminderSources, local_time: &LocalTime) -> Vec<ReminderBundle> {
        if sources.device.is_silent {
            return Vec::new();
        }
        let schedule = Schedule::new(sources, local_time);
        if !schedule.has_missed() || schedule.is_too_quiet() {
            return Vec::new();
        }
        let summary = schedule.missed_summary;
        let coming = schedule.planned.iter();
        let mut coming: Vec<_> = coming
            .filter(|planned| schedule.comes_now(planned))
            .collect();
        coming.sort_by_key(|planned| (planned.key.begins, planned.at));
        let (others, summed_up): (Vec<_>, Vec<_>) = coming.into_iter().partition(|planned| {
            summary.is_none() || schedule.find_day(planned) > local_time.today
        });
        let reminders = others.iter().map(|planned| planned.at).min();
        let reminders = reminders.map(|at| ReminderBundle {
            at,
            channel: NotificationChannel::Reminders,
            items: others
                .iter()
                .map(|planned| schedule.create_item(planned))
                .collect(),
            keys: others.iter().map(|planned| planned.key).collect(),
        });
        let summary = summary.map(|at| ReminderBundle {
            at,
            channel: NotificationChannel::MorningSummary,
            items: MorningSummary::list(sources, local_time.today, local_time),
            keys: summed_up
                .iter()
                .map(|planned| planned.key)
                .chain([create_summary_key(local_time.today)])
                .collect(),
        });
        summary.into_iter().chain(reminders).collect()
    }

    /// Soon enough to wait for it, late enough to turn the screen off.
    pub fn find_test_time(local_time: &LocalTime) -> Timestamp {
        add(local_time.now, MINUTE)
    }
}

/// Everything that is still to be shown.
struct Schedule<'a> {
    sources: &'a ReminderSources,
    local_time: &'a LocalTime,
    planned: Vec<PlannedReminder>,
    /// When the summary of today should have come.
    missed_summary: Option<Timestamp>,
    /// When it is going to come.
    next_summary: Option<Timestamp>,
}

impl<'a> Schedule<'a> {
    fn new(sources: &'a ReminderSources, local_time: &'a LocalTime) -> Self {
        let device = &sources.device;
        let planned = PlannedReminders::list(sources, local_time);
        let mut planned = ReminderHistory::list_new(device, planned);
        planned.retain(|planned| planned.ends.is_none_or(|ends| ends > local_time.now));
        let summary = find_new_summary(sources, local_time.today, local_time);
        let is_missed = |at: &Timestamp| *at <= local_time.now;
        Self {
            sources,
            local_time,
            planned,
            missed_summary: summary.filter(is_missed),
            next_summary: summary.filter(|at| !is_missed(at)),
        }
    }

    fn list_missed(&self) -> impl Iterator<Item = Timestamp> {
        let planned = self.planned.iter().map(|planned| planned.at);
        planned
            .filter(|at| *at <= self.local_time.now)
            .chain(self.missed_summary)
    }

    fn has_missed(&self) -> bool {
        self.list_missed().next().is_some()
    }

    /// When the quiet hours end, if they hold back everything there is. An
    /// alarm may ring a little late, just after they have begun.
    fn find_quiet_end(&self) -> Option<Timestamp> {
        let now = self.find_local_now();
        let preferences = &self.sources.preferences;
        let is_quiet = QuietHours::contain(preferences, now.time());
        let has_recent = self.list_missed().any(|at| is_recent(at, self.local_time));
        if !is_quiet || has_recent {
            return None;
        }
        let end = QuietHours::find_end(preferences, now);
        let end = to_timestamp(end.date(), end.time(), &self.local_time.time_zone)?;
        // An hour that is there twice ends for the first time before now.
        let is_over = end <= self.local_time.now;
        Some(if is_over {
            add(self.local_time.now, CLOSE)
        } else {
            end
        })
    }

    fn is_too_quiet(&self) -> bool {
        self.find_quiet_end().is_some()
    }

    /// Whatever would come soon anyway comes now, unless the morning summary
    /// is about to bring it.
    fn comes_now(&self, planned: &PlannedReminder) -> bool {
        let now = self.local_time.now;
        // The alarm rings some seconds into the minute.
        let this_minute = now.unix_millis - now.unix_millis.rem_euclid(MINUTE);
        let is_soon = planned.at.unix_millis <= this_minute.saturating_add(CLOSE);
        let is_later = |summary| planned.at >= summary;
        planned.at <= now || (is_soon && !self.next_summary.is_some_and(is_later))
    }

    fn create_item(&self, planned: &PlannedReminder) -> ReminderItem {
        let begins = self.convert(planned.key.begins);
        let is_task = planned.kind == ReminderItemKind::Task;
        let is_late = is_task && !is_recent(planned.key.begins, self.local_time);
        ReminderItem {
            kind: planned.kind,
            title: planned.title.clone(),
            time: (!is_late).then_some(begins.time()),
            is_tomorrow: begins.date() > self.local_time.today,
        }
    }

    fn find_day(&self, planned: &PlannedReminder) -> Date {
        self.convert(planned.key.begins).date()
    }

    fn find_local_now(&self) -> DateTime {
        self.convert(self.local_time.now)
    }

    /// Only a time beyond the year 9999 cannot be converted.
    fn convert(&self, at: Timestamp) -> DateTime {
        TimeZoneConversion::to_datetime(at, &self.local_time.time_zone).unwrap_or(DateTime::MAX)
    }
}

/// When the summary of that day comes, unless it was there already.
fn find_new_summary(
    sources: &ReminderSources,
    day: Date,
    local_time: &LocalTime,
) -> Option<Timestamp> {
    let key = create_summary_key(day);
    MorningSummary::find_time(sources, day, local_time)
        .filter(|at| ReminderHistory::is_new_summary(&sources.device, &key, *at))
}

/// The same on a journey and after the summary was moved to another time.
fn create_summary_key(day: Date) -> ReminderKey {
    let since_1970 = day.duration_since(Date::constant(1970, 1, 1));
    ReminderKey {
        begins: Timestamp {
            unix_millis: since_1970.as_hours() * 60 * MINUTE,
        },
        subject: ReminderSubject::MorningSummary,
    }
}

/// Whether it was a moment ago, or is still to come.
fn is_recent(at: Timestamp, local_time: &LocalTime) -> bool {
    add(at, CLOSE) > local_time.now
}

fn add(at: Timestamp, millis: i64) -> Timestamp {
    Timestamp {
        unix_millis: at.unix_millis.saturating_add(millis),
    }
}

#[cfg(test)]
mod tests {
    use jiff::{
        ToSpan,
        civil::{Time, date},
    };

    use super::*;
    use crate::{household::TaskId, reminder::test_data::*};

    fn next(sources: &ReminderSources, now: &LocalTime) -> Option<Timestamp> {
        ReminderSchedule::find_next(sources, now)
    }

    /// Kind and titles of each notification.
    fn due(sources: &ReminderSources, now: &LocalTime) -> Vec<(NotificationChannel, Vec<String>)> {
        let bundles = ReminderSchedule::list_due(sources, now);
        let titles = |items: Vec<ReminderItem>| {
            let titles = items.into_iter().map(|item| item.title);
            titles
                .map(|title| title.unwrap_or("private".into()))
                .collect()
        };
        bundles
            .into_iter()
            .filter(|bundle| !bundle.items.is_empty())
            .map(|bundle| (bundle.channel, titles(bundle.items)))
            .collect()
    }

    fn remember(sources: &mut ReminderSources, now: &LocalTime) {
        for bundle in ReminderSchedule::list_due(sources, now) {
            sources.device = ReminderHistory::add(sources.device.clone(), &bundle.keys, now.now);
        }
    }

    fn reminders(titles: &[&str]) -> Vec<(NotificationChannel, Vec<String>)> {
        let titles = titles.iter().map(|title| (*title).to_owned()).collect();
        vec![(NotificationChannel::Reminders, titles)]
    }

    fn summary(titles: &[&str]) -> Vec<(NotificationChannel, Vec<String>)> {
        let titles = titles.iter().map(|title| (*title).to_owned()).collect();
        vec![(NotificationChannel::MorningSummary, titles)]
    }

    fn at(hour: i8, minute: i8) -> Option<Time> {
        Some(clock(hour, minute))
    }

    /// Lets every alarm ring until `end` and says what came when.
    fn play(mut sources: ReminderSources, start: &LocalTime, end: Timestamp) -> Vec<String> {
        let mut shown = Vec::new();
        let mut now = start.clone();
        for _ in 0..100 {
            let next = next(&sources, &now).unwrap();
            if next > end {
                return shown;
            }
            // Android needs a few seconds.
            now.now = add(next, 3_000);
            let local = TimeZoneConversion::to_datetime(now.now, ZONE).unwrap();
            now.today = local.date();
            for bundle in ReminderSchedule::list_due(&sources, &now) {
                let count = bundle.items.len();
                let time = local.strftime("%m-%d %H:%M");
                if count > 0 {
                    shown.push(format!("{time} {:?} {count}", bundle.channel));
                }
                sources.device = ReminderHistory::add(sources.device, &bundle.keys, now.now);
            }
        }
        panic!("the alarm rings all the time");
    }

    #[test]
    fn the_alarm_rings_for_the_next_reminder_and_shows_it() {
        let mut sources = nothing();
        sources.occurrences = vec![
            task("Later", TODAY, at(18, 0)),
            task("Laundry", TODAY, at(15, 0)),
        ];
        let morning = local(TODAY, 8, 0);
        assert_eq!(next(&sources, &morning), Some(moment(TODAY, 15, 0)));
        assert_eq!(due(&sources, &morning), []);
        let rings = local(TODAY, 15, 0);
        assert_eq!(due(&sources, &rings), reminders(&["Laundry"]));
        let bundle = &ReminderSchedule::list_due(&sources, &rings)[0];
        assert_eq!(bundle.at, moment(TODAY, 15, 0));
        assert_eq!(bundle.items[0].time, at(15, 0));
        assert!(!bundle.items[0].is_tomorrow);
        remember(&mut sources, &rings);
        assert_eq!(due(&sources, &rings), []);
        assert_eq!(next(&sources, &rings), Some(moment(TODAY, 18, 0)));
    }

    #[test]
    fn what_comes_within_a_quarter_hour_comes_at_once() {
        let mut sources = nothing();
        let times = [
            ("A", 0),
            ("B", 14),
            ("C", 15),
            ("D", 16),
            ("E", 30),
            ("F", 32),
        ];
        sources.occurrences = times
            .map(|(title, minute)| task(title, TODAY, at(15, minute)))
            .into();
        let mut rings = local(TODAY, 15, 0);
        rings.now = add(rings.now, 20_000);
        assert_eq!(due(&sources, &rings), reminders(&["A", "B", "C"]));
        let end = moment(TOMORROW, 0, 0);
        let expected = [
            "01-05 15:00 Reminders 3",
            "01-05 15:16 Reminders 2",
            "01-05 15:32 Reminders 1",
        ];
        assert_eq!(play(sources, &local(TODAY, 8, 0), end), expected);
    }

    #[test]
    fn a_new_entry_right_after_a_notification_is_not_lost() {
        let mut sources = nothing();
        sources.occurrences = vec![task("A", TODAY, at(15, 0)), task("B", TODAY, at(15, 10))];
        let rings = local(TODAY, 15, 0);
        remember(&mut sources, &rings);
        sources.occurrences.push(task("New", TODAY, at(15, 10)));
        assert_eq!(next(&sources, &rings), Some(moment(TODAY, 15, 10)));
        let rings = local(TODAY, 15, 10);
        assert_eq!(due(&sources, &rings), reminders(&["New"]));
    }

    #[test]
    fn a_minute_is_as_long_as_its_seconds() {
        let mut sources = nothing();
        sources.occurrences = vec![task("A", TODAY, at(15, 0)), task("B", TODAY, at(15, 16))];
        let mut rings = local(TODAY, 15, 0);
        rings.now = add(rings.now, 40_000);
        assert_eq!(due(&sources, &rings), reminders(&["A"]));
    }

    #[test]
    fn an_entry_that_arrives_after_its_time_is_not_lost() {
        let mut sources = nothing();
        sources.occurrences = vec![task("A", TODAY, at(15, 0))];
        let mut rings = local(TODAY, 15, 0);
        rings.now = add(rings.now, 3_000);
        remember(&mut sources, &rings);
        // Another device has synced it while this one rang.
        sources.occurrences.push(task("B", TODAY, at(15, 0)));
        assert_eq!(next(&sources, &rings), Some(rings.now));
        assert_eq!(due(&sources, &rings), reminders(&["B"]));
    }

    #[test]
    fn the_summary_does_not_ring_twice_in_the_same_moment() {
        let mut sources = usual();
        sources.occurrences = vec![task("Paper", TODAY, None)];
        let rings = local(TODAY, 7, 0);
        remember(&mut sources, &rings);
        assert_eq!(next(&sources, &rings), Some(moment(TOMORROW, 7, 0)));
    }

    #[test]
    fn quiet_hours_that_end_in_a_repeated_hour_end_once() {
        // Two o'clock comes twice on that day.
        let day = date(2027, 10, 31);
        let mut sources = nothing();
        sources.preferences.quiet_from = clock(22, 0);
        sources.preferences.quiet_until = clock(2, 30);
        sources.device = ReminderHistory::begin(moment(day, 0, 0));
        sources.occurrences = vec![task("Bread", day, at(1, 0))];
        let mut now = local(day, 2, 10);
        assert_eq!(next(&sources, &now), Some(moment(day, 2, 30)));
        now.now = add(now.now, 60 * MINUTE);
        assert_eq!(next(&sources, &now), Some(add(now.now, CLOSE)));
        assert_eq!(due(&sources, &now), []);
    }

    #[test]
    fn a_thousand_tasks_at_once_are_one_notification() {
        let mut sources = nothing();
        let flood = task("Flood", TODAY, at(15, 0));
        let flood = (0..1_000_u128).map(|number| {
            let mut task = flood.clone();
            task.entry.task.task_id = TaskId::from_bytes(number.to_be_bytes());
            task
        });
        sources.occurrences = flood.collect();
        let end = moment(TOMORROW, 0, 0);
        let expected = ["01-05 15:00 Reminders 1000"];
        assert_eq!(play(sources, &local(TODAY, 8, 0), end), expected);
    }

    #[test]
    fn the_morning_summary_takes_in_what_comes_soon_after() {
        let mut sources = usual();
        sources.occurrences = vec![
            // Waits for the end of the quiet hours.
            task("Night", TODAY, at(3, 0)),
            task("Soon", TODAY, at(7, 15)),
            task("Later", TODAY, at(7, 16)),
        ];
        sources.device = ReminderHistory::begin(moment(TODAY, 0, 0));
        let start = local(TODAY, 1, 0);
        assert_eq!(next(&sources, &start), Some(moment(TODAY, 7, 0)));
        let rings = local(TODAY, 7, 0);
        assert_eq!(due(&sources, &rings), summary(&["Night", "Soon", "Later"]));
        let expected = ["01-05 07:00 MorningSummary 3", "01-05 07:16 Reminders 1"];
        let end = moment(TODAY, 23, 0);
        assert_eq!(play(sources, &start, end), expected);
    }

    #[test]
    fn what_comes_just_before_the_morning_summary_does_not_bring_it_along() {
        let mut sources = usual();
        sources.preferences.quiet_until = clock(6, 0);
        sources.occurrences = vec![
            task("Before", TODAY, at(6, 50)),
            task("Also", TODAY, at(6, 59)),
            task("With it", TODAY, at(7, 0)),
        ];
        let rings = local(TODAY, 6, 50);
        assert_eq!(due(&sources, &rings), reminders(&["Before", "Also"]));
        let expected = ["01-05 06:50 Reminders 2", "01-05 07:00 MorningSummary 3"];
        let end = moment(TODAY, 23, 0);
        assert_eq!(play(sources, &local(TODAY, 6, 0), end), expected);
    }

    #[test]
    fn something_of_tomorrow_comes_beside_the_morning_summary() {
        let mut sources = usual();
        sources.preferences.event_lead_minutes = 720;
        sources.preferences.quiet_until = clock(0, 0);
        sources.preferences.quiet_from = clock(0, 0);
        sources.preferences.morning_summary_at = at(18, 0);
        sources.device = ReminderHistory::begin(moment(TODAY, 17, 0));
        sources.occurrences = vec![task("Paper", TODAY, None)];
        sources.entries = vec![event("Flight", TOMORROW, at(6, 0).zip(at(8, 0)))];
        let due = due(&sources, &local(TODAY, 18, 0));
        assert_eq!(due, [summary(&["Paper"]), reminders(&["Flight"])].concat());
    }

    #[test]
    fn an_event_early_tomorrow_reminds_the_evening_before() {
        let mut sources = usual();
        sources.entries = vec![event("Flight", TOMORROW, at(6, 0).zip(at(8, 0)))];
        sources.device = ReminderHistory::begin(moment(TODAY, 12, 0));
        let noon = local(TODAY, 12, 0);
        assert_eq!(next(&sources, &noon), Some(moment(TODAY, 20, 59)));
        // An inexact alarm rings when it is quiet already.
        let late = local(TODAY, 21, 13);
        let bundles = ReminderSchedule::list_due(&sources, &late);
        assert!(bundles[0].items[0].is_tomorrow);
        assert_eq!(bundles[0].items[0].time, at(6, 0));
    }

    #[test]
    fn whatever_was_missed_comes_once() {
        let day = |days: i32| TODAY.checked_add(days.days()).unwrap();
        for (today, hour) in [(TODAY, 16), (day(1), 12), (day(21), 12)] {
            let mut sources = usual();
            sources.occurrences = vec![
                task("Laundry", TODAY, at(15, 0)),
                task("Dishes", TODAY, at(8, 0)),
            ];
            sources.entries = vec![event("Over", TODAY, at(9, 0).zip(at(10, 0)))];
            let now = local(today, hour, 0);
            assert_eq!(next(&sources, &now), Some(now.now));
            assert_eq!(due(&sources, &now).len(), 1);
            sources.preferences.morning_summary_at = None;
            assert_eq!(due(&sources, &now), reminders(&["Dishes", "Laundry"]));
            let due = ReminderSchedule::list_due(&sources, &now);
            assert_eq!(due[0].at, moment(TODAY, 8, 0));
            // It is still open, no matter since when.
            assert_eq!(due[0].items[0].time, None);
        }
    }

    #[test]
    fn a_missed_event_counts_until_it_is_over() {
        let mut sources = nothing();
        sources.entries = vec![event("Party", TODAY, at(12, 0).zip(at(15, 0)))];
        let during = local(TODAY, 14, 59);
        let due_items = ReminderSchedule::list_due(&sources, &during);
        assert_eq!(due_items[0].items[0].time, at(12, 0));
        let after = local(TODAY, 15, 0);
        assert_eq!(due(&sources, &after), []);
        assert_eq!(next(&sources, &after), Some(add(after.now, LONGEST_WAIT)));
    }

    #[test]
    fn a_missed_task_has_its_time_for_a_quarter_hour() {
        let mut sources = nothing();
        sources.occurrences = vec![task("Laundry", TODAY, at(15, 0))];
        for (minute, time) in [(14, at(15, 0)), (15, None)] {
            let now = local(TODAY, 15, minute);
            let due = ReminderSchedule::list_due(&sources, &now);
            assert_eq!(due[0].items[0].time, time);
        }
    }

    #[test]
    fn nothing_missed_rings_in_the_quiet_hours() {
        let mut sources = usual();
        sources.occurrences = vec![task("Laundry", TODAY, at(15, 0))];
        sources.device = ReminderHistory::begin(moment(TODAY, 12, 0));
        let night = local(TODAY, 22, 0);
        assert_eq!(due(&sources, &night), []);
        assert_eq!(next(&sources, &night), Some(moment(TOMORROW, 7, 0)));
        let evening = local(TODAY, 20, 0);
        assert_eq!(due(&sources, &evening), reminders(&["Laundry"]));
    }

    #[test]
    fn a_silent_device_shows_nothing() {
        let mut sources = usual();
        sources.occurrences = vec![task("Laundry", TODAY, at(8, 0))];
        let now = local(TODAY, 8, 0);
        assert_eq!(due(&sources, &now).len(), 1);
        sources.device.is_silent = true;
        assert_eq!(due(&sources, &now), []);
        assert_eq!(next(&sources, &now), None);
    }

    #[test]
    fn reminders_and_summary_go_off_one_by_one() {
        let mut sources = usual();
        let now = local(TODAY, 6, 30);
        sources.device = ReminderHistory::begin(now.now);
        sources.occurrences = vec![task("Laundry", TODAY, at(8, 0))];
        sources.preferences.is_push_on = false;
        assert_eq!(next(&sources, &now), Some(moment(TODAY, 7, 0)));
        sources.preferences.morning_summary_at = None;
        assert_eq!(next(&sources, &now), None);
        sources.preferences.is_push_on = true;
        assert_eq!(next(&sources, &now), Some(moment(TODAY, 8, 0)));
    }

    #[test]
    fn a_day_without_entries_has_no_morning_summary() {
        let mut sources = usual();
        let day = date(2027, 2, 1);
        sources.entries = vec![event("Holiday", day, None)];
        let end = moment(date(2027, 3, 1), 0, 0);
        let expected = ["02-01 07:00 MorningSummary 1"];
        assert_eq!(play(sources, &local(TODAY, 6, 0), end), expected);
    }

    #[test]
    fn the_alarm_looks_again_before_rhythms_run_out() {
        let day = |days: i32| TODAY.checked_add(days.days()).unwrap();
        let expected = Some(moment(day(33), 12, 0));
        assert_eq!(next(&nothing(), &local(TODAY, 12, 0)), expected);
    }

    #[test]
    fn a_day_that_was_empty_in_the_morning_gets_no_summary_later() {
        let mut sources = usual();
        let morning = local(TODAY, 7, 0);
        assert_eq!(due(&sources, &morning), []);
        remember(&mut sources, &morning);
        sources.occurrences = vec![task("Paper", TODAY, None)];
        let later = local(TODAY, 10, 0);
        assert_eq!(due(&sources, &later), []);
        assert_eq!(next(&sources, &later), Some(moment(TOMORROW, 7, 0)));
    }

    #[test]
    fn a_summary_at_another_time_comes_from_tomorrow_on() {
        let mut sources = usual();
        sources.occurrences = vec![task("Paper", TODAY, None)];
        remember(&mut sources, &local(TODAY, 7, 0));
        sources.preferences.morning_summary_at = at(8, 0);
        let now = local(TODAY, 7, 30);
        assert_eq!(next(&sources, &now), Some(moment(TOMORROW, 8, 0)));
        // Nothing waits for it either.
        sources.occurrences = vec![task("A", TODAY, at(7, 55)), task("B", TODAY, at(8, 5))];
        assert_eq!(due(&sources, &local(TODAY, 7, 55)), reminders(&["A", "B"]));
        assert_eq!(due(&sources, &local(TODAY, 8, 0)).len(), 1);
    }

    #[test]
    fn quiet_hours_of_nearly_a_day_ring_once() {
        let mut sources = nothing();
        sources.preferences.quiet_from = clock(7, 0);
        sources.preferences.quiet_until = clock(6, 59);
        sources.occurrences = vec![task("Bread", TODAY, at(7, 0))];
        let mut rings = local(TOMORROW, 7, 0);
        rings.now = add(rings.now, 10_000);
        assert_eq!(due(&sources, &rings), reminders(&["Bread"]));
        remember(&mut sources, &rings);
        assert!(next(&sources, &rings) > Some(rings.now));
    }

    #[test]
    fn a_reminder_comes_once_even_if_its_moment_changes() {
        let mut sources = nothing();
        sources.entries = vec![event("Party", TODAY, at(16, 0).zip(at(18, 0)))];
        remember(&mut sources, &local(TODAY, 15, 30));
        sources.preferences.event_lead_minutes = 10;
        assert_eq!(due(&sources, &local(TODAY, 15, 50)), []);
    }

    #[test]
    fn each_bundle_knows_what_it_takes_care_of() {
        let mut sources = usual();
        sources.preferences.event_lead_minutes = 720;
        sources.preferences.quiet_until = clock(21, 0);
        sources.preferences.morning_summary_at = at(18, 0);
        sources.device = ReminderHistory::begin(moment(TODAY, 17, 0));
        sources.occurrences = vec![task("Paper", TODAY, at(18, 0))];
        sources.entries = vec![event("Flight", TOMORROW, at(6, 0).zip(at(8, 0)))];
        let bundles = ReminderSchedule::list_due(&sources, &local(TODAY, 18, 0));
        let begins = bundles.iter().map(|bundle| {
            let keys = bundle.keys.iter();
            keys.map(|key| key.begins).collect::<Vec<_>>()
        });
        let evening = moment(TODAY, 18, 0);
        // The summary is known by its day.
        let day = add(moment(TODAY, 0, 0), 60 * MINUTE);
        let expected = [vec![evening, day], vec![moment(TOMORROW, 6, 0)]];
        assert_eq!(begins.collect::<Vec<_>>(), expected);
    }

    #[test]
    fn a_skipped_hour_never_makes_a_reminder_late() {
        // Two o'clock does not exist on that day.
        let day = date(2027, 3, 28);
        let mut sources = nothing();
        sources.device = ReminderHistory::begin(moment(day, 0, 0));
        sources.entries = vec![event("Shift", day, at(3, 15).zip(at(8, 0)))];
        assert_eq!(next(&sources, &local(day, 1, 0)), Some(moment(day, 1, 45)));
    }

    #[test]
    fn quiet_hours_beside_a_skipped_hour_never_make_a_reminder_late() {
        // Two o'clock does not exist on that day.
        let day = date(2027, 3, 28);
        for (quiet_from, quiet_until, starts, lead, expected) in [
            // They end after it begins, although not on the clock.
            (at(1, 0), at(2, 40), at(3, 15), 30, moment(day, 0, 59)),
            // The minute before them would be after it begins.
            (at(2, 30), at(4, 0), at(3, 20), 5, moment(day, 3, 15)),
        ] {
            let mut sources = nothing();
            sources.preferences.quiet_from = quiet_from.unwrap();
            sources.preferences.quiet_until = quiet_until.unwrap();
            sources.preferences.event_lead_minutes = lead;
            sources.device = ReminderHistory::begin(moment(day, 0, 0));
            sources.entries = vec![event("Shift", day, starts.zip(at(8, 0)))];
            assert_eq!(next(&sources, &local(day, 0, 30)), Some(expected));
        }
    }

    #[test]
    fn a_skipped_hour_moves_the_summary() {
        // Two o'clock does not exist on that day.
        let day = date(2027, 3, 28);
        let mut sources = nothing();
        sources.preferences.morning_summary_at = at(2, 30);
        sources.device = ReminderHistory::begin(moment(day, 0, 0));
        sources.occurrences = vec![task("Paper", day, None)];
        let now = local(day, 1, 0);
        assert_eq!(next(&sources, &now), Some(moment(day, 3, 30)));
    }

    #[test]
    fn a_journey_moves_the_summary_but_not_the_event() {
        let mut sources = usual();
        let begins = moment(TODAY, 20, 0);
        sources.device = ReminderHistory::begin(moment(TODAY, 10, 0));
        sources.device.private_times = vec![private_time(TODAY, Some(begins), true)];
        let now = LocalTime {
            time_zone: "America/New_York".into(),
            ..local(TODAY, 12, 0)
        };
        // Seven in the morning there.
        assert_eq!(next(&sources, &now), Some(moment(TODAY, 13, 0)));
        sources.preferences.morning_summary_at = None;
        assert_eq!(next(&sources, &now), Some(moment(TODAY, 19, 30)));
    }

    #[test]
    fn something_private_is_known_by_its_time() {
        let mut sources = nothing();
        let begins = moment(TODAY, 15, 0);
        sources.device.private_times = vec![private_time(TODAY, Some(begins), false)];
        assert_eq!(due(&sources, &local(TODAY, 15, 0)), reminders(&["private"]));
        let rings = local(TODAY, 15, 0);
        remember(&mut sources, &rings);
        assert_eq!(due(&sources, &rings), []);
    }

    #[test]
    fn the_test_reminder_comes_in_a_minute() {
        let at = ReminderSchedule::find_test_time(&local(TODAY, 15, 0));
        assert_eq!(at, moment(TODAY, 15, 1));
    }
}
