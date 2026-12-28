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
        // Whatever is due already is shown now.
        let nudges = schedule.nudges.iter();
        let nudges = nudges.map(|nudge| nudge.at.max(local_time.now)).min();
        if schedule.has_missed() {
            let others = schedule.find_quiet_end().unwrap_or(local_time.now);
            return Some(nudges.map_or(others, |nudge| nudge.min(others)));
        }
        // Nothing of it was missed, so all of it is still to come.
        let upcoming = schedule.planned.iter().map(|planned| planned.at);
        let tomorrow = local_time.today.tomorrow().ok();
        let tomorrow = tomorrow.and_then(|day| find_new_summary(sources, day, local_time));
        upcoming
            .chain(schedule.next_summary)
            .chain(tomorrow)
            .chain(nudges)
            .chain([add(local_time.now, LONGEST_WAIT)])
            .min()
    }

    /// What is to be shown now, all at once however long this device was off:
    /// at most one bundle of each kind, but every routine on its own.
    pub fn list_due(sources: &ReminderSources, local_time: &LocalTime) -> Vec<ReminderBundle> {
        if sources.device.is_silent {
            return Vec::new();
        }
        let schedule = Schedule::new(sources, local_time);
        let nudges = schedule.nudges.iter();
        let nudges = nudges.filter(|nudge| nudge.at <= local_time.now);
        let mut bundles = schedule.list_due_together();
        bundles.extend(nudges.map(|nudge| ReminderBundle {
            at: nudge.at,
            channel: NotificationChannel::Routines,
            items: vec![schedule.create_item(nudge)],
            keys: vec![nudge.key],
        }));
        bundles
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
    /// Of my routines. They neither wait for anything nor come along with
    /// something else.
    nudges: Vec<PlannedReminder>,
    /// When the summary of today should have come.
    missed_summary: Option<Timestamp>,
    /// When it is going to come.
    next_summary: Option<Timestamp>,
}

impl<'a> Schedule<'a> {
    fn new(sources: &'a ReminderSources, local_time: &'a LocalTime) -> Self {
        let device = &sources.device;
        let list_new = |planned| {
            let mut planned = ReminderHistory::list_new(device, planned);
            planned.retain(|planned| planned.ends.is_none_or(|ends| ends > local_time.now));
            planned
        };
        let summary = find_new_summary(sources, local_time.today, local_time);
        let is_missed = |at: &Timestamp| *at <= local_time.now;
        Self {
            sources,
            local_time,
            planned: list_new(PlannedReminders::list(sources, local_time)),
            nudges: list_new(PlannedReminders::list_nudges(sources)),
            missed_summary: summary.filter(is_missed),
            next_summary: summary.filter(|at| !is_missed(at)),
        }
    }

    /// Tasks and events in one bundle, and the summary of the day.
    fn list_due_together(&self) -> Vec<ReminderBundle> {
        if !self.has_missed() || self.is_too_quiet() {
            return Vec::new();
        }
        let summary = self.missed_summary;
        let coming = self.planned.iter();
        let mut coming: Vec<_> = coming.filter(|planned| self.comes_now(planned)).collect();
        coming.sort_by_key(|planned| (planned.key.begins, planned.at));
        let (others, summed_up): (Vec<_>, Vec<_>) = coming.into_iter().partition(|planned| {
            summary.is_none() || self.find_day(planned) > self.local_time.today
        });
        let reminders = others.iter().map(|planned| planned.at).min();
        let reminders = reminders.map(|at| ReminderBundle {
            at,
            channel: NotificationChannel::Reminders,
            items: others
                .iter()
                .map(|planned| self.create_item(planned))
                .collect(),
            keys: others.iter().map(|planned| planned.key).collect(),
        });
        let summary = summary.map(|at| ReminderBundle {
            at,
            channel: NotificationChannel::MorningSummary,
            items: MorningSummary::list(self.sources, self.local_time.today, self.local_time),
            keys: summed_up
                .iter()
                .map(|planned| planned.key)
                .chain([create_summary_key(self.local_time.today)])
                .collect(),
        });
        summary.into_iter().chain(reminders).collect()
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
            minutes_left: (planned.kind == ReminderItemKind::RoutineStart)
                .then(|| self.count_minutes(planned.key.begins)),
        }
    }

    /// The alarm rings some seconds into the minute, which still counts.
    fn count_minutes(&self, until: Timestamp) -> i64 {
        let left = until.unix_millis - self.local_time.now.unix_millis;
        (left + MINUTE - 1).div_euclid(MINUTE).max(0)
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
    use crate::{
        household::{RoutineId, StepId, TaskId},
        reminder::test_data::*,
        routine::{PlannedRoutine, PlannedStep, Routine, test_data::evening},
        run::{RoutineDay, RoutineRun, test_data::planned},
        run_plan_factory::RunPlanFactory,
        run_schedule::RunSchedule,
        run_update::RunUpdate,
    };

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

    /// Reminds of its first step, "Cook", a quarter of an hour before.
    fn routine(number: u8, day: Date, hour: i8, minute: i8) -> RoutineDay {
        let mut routine = Routine {
            routine_id: RoutineId::from_bytes([number; 16]),
            ..evening()
        };
        routine.steps.truncate(2);
        let begins = moment(day, hour, minute);
        let steps = [begins, add(begins, 30 * MINUTE)];
        let steps = steps.into_iter().zip(routine.steps.clone());
        let steps = steps.map(|(begins, step)| PlannedStep {
            step,
            begins,
            ends: add(begins, 30 * MINUTE),
        });
        let planned = PlannedRoutine {
            day,
            steps: steps.collect(),
            routine,
        };
        RoutineDay {
            progress: RunSchedule::build(&run_of(&planned), begins),
            planned,
        }
    }

    fn run_of(planned: &PlannedRoutine) -> RoutineRun {
        let mut plan = RunPlanFactory::create(&planned.routine, planned.day).unwrap();
        plan.goal = planned.steps.last().unwrap().ends;
        RoutineRun {
            plan,
            ..self::planned()
        }
    }

    fn with_routines(sources: ReminderSources, routines: &[RoutineDay]) -> ReminderSources {
        ReminderSources {
            routines: routines.to_vec(),
            ..sources
        }
    }

    const START: NotificationChannel = NotificationChannel::Routines;

    #[test]
    fn a_routine_reminds_once_before_its_first_step() {
        let mut sources = with_routines(nothing(), &[routine(1, TODAY, 17, 20)]);
        let at = moment(TODAY, 17, 5);
        assert_eq!(next(&sources, &local(TODAY, 12, 0)), Some(at));
        assert!(due(&sources, &local(TODAY, 17, 4)).is_empty());
        let now = LocalTime {
            now: add(at, 3_000),
            ..local(TODAY, 17, 5)
        };
        let bundles = ReminderSchedule::list_due(&sources, &now);
        let item = ReminderItem {
            kind: ReminderItemKind::RoutineStart,
            title: Some("Cook".into()),
            time: self::at(17, 20),
            is_tomorrow: false,
            minutes_left: Some(15),
        };
        let key = ReminderKey {
            begins: moment(TODAY, 17, 20),
            subject: ReminderSubject::RoutineStart([1; 16]),
        };
        let expected = ReminderBundle {
            at,
            channel: START,
            items: vec![item],
            keys: vec![key],
        };
        assert_eq!(bundles, [expected]);
        remember(&mut sources, &now);
        assert!(due(&sources, &now).is_empty());
        assert_eq!(next(&sources, &now), Some(add(now.now, LONGEST_WAIT)));
    }

    #[test]
    fn the_time_left_is_what_the_clock_says() {
        let sources = with_routines(nothing(), &[routine(1, TODAY, 17, 20)]);
        for ((hour, minute, seconds), expected) in [
            ((17, 5, 0), 15),
            ((17, 5, 59), 15),
            ((17, 18, 0), 2),
            ((17, 19, 30), 1),
            ((17, 20, 0), 0),
            ((17, 25, 0), 0),
        ] {
            let mut now = local(TODAY, hour, minute);
            now.now = add(now.now, seconds * 1_000);
            let bundles = ReminderSchedule::list_due(&sources, &now);
            assert_eq!(bundles[0].items[0].minutes_left, Some(expected));
        }
    }

    #[test]
    fn a_quarter_of_an_hour_after_the_begin_it_is_too_late() {
        let sources = with_routines(nothing(), &[routine(1, TODAY, 17, 20)]);
        assert_eq!(due(&sources, &local(TODAY, 17, 34)).len(), 1);
        assert!(due(&sources, &local(TODAY, 17, 35)).is_empty());
        let later = local(TODAY, 17, 35);
        assert_eq!(next(&sources, &later), Some(add(later.now, LONGEST_WAIT)));
    }

    #[test]
    fn two_routines_at_the_same_time_are_two_notifications() {
        let both = [routine(1, TODAY, 17, 20), routine(2, TODAY, 17, 20)];
        let sources = with_routines(nothing(), &both);
        let cook = (START, vec!["Cook".to_owned()]);
        let now = local(TODAY, 17, 5);
        assert_eq!(due(&sources, &now), [cook.clone(), cook]);
    }

    #[test]
    fn a_routine_neither_waits_nor_comes_early_nor_takes_others_along() {
        // Quiet until seven, when the summary comes.
        let dinner = ReminderSources {
            occurrences: vec![task("Task 1", TODAY, at(23, 20))],
            ..usual()
        };
        let sources = with_routines(dinner, &[routine(1, TODAY, 23, 30)]);
        let before = local(TODAY, 22, 30);
        assert_eq!(next(&sources, &before), Some(moment(TODAY, 23, 15)));
        let night = local(TODAY, 23, 21);
        let cook = (START, vec!["Cook".to_owned()]);
        assert_eq!(due(&sources, &night), [cook]);
        let mut sources = sources;
        remember(&mut sources, &night);
        assert_eq!(
            next(&sources, &night),
            Some(moment(TODAY.tomorrow().unwrap(), 7, 0))
        );

        // A task that is due does not bring the routine of ten minutes later.
        let task_first = ReminderSources {
            occurrences: vec![task("Task 1", TODAY, at(12, 0))],
            ..nothing()
        };
        let sources = with_routines(task_first, &[routine(1, TODAY, 12, 25)]);
        let noon = local(TODAY, 12, 0);
        assert_eq!(due(&sources, &noon), reminders(&["Task 1"]));
    }

    #[test]
    fn at_seven_the_summary_and_a_routine_come_side_by_side() {
        let morning = ReminderSources {
            occurrences: vec![task("Task 1", TODAY, at(7, 0))],
            ..usual()
        };
        let sources = with_routines(morning, &[routine(1, TODAY, 7, 15)]);
        let now = local(TODAY, 7, 0);
        let mut expected = summary(&["Task 1"]);
        expected.push((START, vec!["Cook".to_owned()]));
        assert_eq!(due(&sources, &now), expected);
    }

    #[test]
    fn a_missed_task_in_the_quiet_hours_does_not_hide_the_next_routine() {
        let sources = ReminderSources {
            occurrences: vec![task("Task 1", TODAY, at(20, 0))],
            ..usual()
        };
        let sources = with_routines(sources, &[routine(1, TODAY, 23, 0)]);
        let now = local(TODAY, 22, 0);
        assert!(due(&sources, &now).is_empty());
        assert_eq!(next(&sources, &now), Some(moment(TODAY, 22, 45)));
        let missed = local(TODAY, 22, 50);
        assert_eq!(next(&sources, &missed), Some(missed.now));
    }

    #[test]
    fn whoever_wants_no_reminders_is_not_reminded_of_routines() {
        let mut sources = with_routines(usual(), &[routine(1, TODAY, 17, 20)]);
        let now = local(TODAY, 17, 10);
        assert!(!due(&sources, &now).is_empty());
        sources.preferences.is_push_on = false;
        sources.preferences.morning_summary_at = None;
        assert!(due(&sources, &now).is_empty());
        assert_eq!(next(&sources, &now), None);
    }

    /// The evening of the design, in the middle of the break.
    fn at_the_break(change: impl FnOnce(RoutineRun) -> RoutineRun) -> ReminderSources {
        let mut day = routine(1, TODAY, 17, 20);
        day.planned.routine.steps = evening().steps;
        let mut run = run_of(&day.planned);
        run.plan.goal = moment(TODAY, 20, 0);
        for (number, minute) in [(1, 0), (3, 30)] {
            let step_id = StepId::from_bytes([number; 16]);
            run = RunUpdate::start_step(run, step_id, moment(TODAY, 18, minute)).unwrap();
        }
        day.progress = RunSchedule::build(&change(run), moment(TODAY, 18, 40));
        with_routines(nothing(), &[day])
    }

    fn after_break(at: Timestamp) -> Vec<ReminderBundle> {
        vec![ReminderBundle {
            at,
            channel: START,
            items: vec![ReminderItem {
                kind: ReminderItemKind::BreakEnd,
                title: Some("Teeth and pyjamas".into()),
                time: Some(TimeZoneConversion::to_datetime(at, ZONE).unwrap().time()),
                is_tomorrow: false,
                minutes_left: None,
            }],
            keys: vec![ReminderKey {
                begins: at,
                subject: ReminderSubject::BreakEnd([1; 16]),
            }],
        }]
    }

    #[test]
    fn after_a_break_the_next_step_is_named() {
        let sources = at_the_break(|run| run);
        let ends = moment(TODAY, 19, 0);
        assert_eq!(next(&sources, &local(TODAY, 18, 40)), Some(ends));
        let bundles = |sources, hour, minute| {
            ReminderSchedule::list_due(sources, &local(TODAY, hour, minute))
        };
        assert!(bundles(&sources, 18, 59).is_empty());
        assert_eq!(bundles(&sources, 19, 0), after_break(ends));
        assert_eq!(bundles(&sources, 19, 14).len(), 1);
        assert!(bundles(&sources, 19, 15).is_empty());
        let break_id = StepId::from_bytes([3; 16]);
        let longer = at_the_break(|run| RunUpdate::extend_step(run, break_id, 30).unwrap());
        assert!(bundles(&longer, 19, 0).is_empty());
        let ends = moment(TODAY, 19, 30);
        assert_eq!(bundles(&longer, 19, 30), after_break(ends));
    }

    #[test]
    fn only_a_break_says_that_it_is_over() {
        let now = local(TODAY, 19, 0);
        let go_on = |number: u8| {
            move |run| {
                let step_id = StepId::from_bytes([number; 16]);
                RunUpdate::start_step(run, step_id, moment(TODAY, 18, 50)).unwrap()
            }
        };
        let finish = |run| RunUpdate::finish(run, moment(TODAY, 18, 50)).unwrap();
        for sources in [
            at_the_break(go_on(4)),
            at_the_break(finish),
            at_the_break(|mut run| {
                // Nothing comes after it.
                run.plan.steps.truncate(3);
                run
            }),
        ] {
            assert!(due(&sources, &now).is_empty());
        }
    }

    #[test]
    fn whoever_began_early_or_does_not_want_to_is_not_nudged() {
        let now = local(TODAY, 17, 10);
        let nudged = |change: fn(RoutineRun) -> RoutineRun| {
            let mut day = routine(1, TODAY, 17, 20);
            day.progress = RunSchedule::build(&change(run_of(&day.planned)), now.now);
            due(&with_routines(nothing(), &[day]), &now).len()
        };
        assert_eq!(nudged(|run| run), 1);
        assert_eq!(nudged(RunUpdate::skip), 0);
        let begin = |run| {
            let step_id = StepId::from_bytes([1; 16]);
            RunUpdate::start_step(run, step_id, moment(TODAY, 17, 5)).unwrap()
        };
        assert_eq!(nudged(begin), 0);
    }
}
