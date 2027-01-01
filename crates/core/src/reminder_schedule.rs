//! When the next reminder comes and what it says.

use jiff::civil::{Date, DateTime};

use crate::{
    household::Timestamp,
    local_time::LocalTime,
    morning_summary::{MorningSummary, SummaryItem},
    planned_reminders::{PlannedReminder, PlannedReminders},
    reminder::{
        HeldReminder, NotificationChannel, ReminderBundle, ReminderItem, ReminderItemKind,
        ReminderKey, ReminderSources, ReminderSubject, TimeSpan,
    },
    reminder_history::ReminderHistory,
    reminder_text::MOST_LINES,
    reminder_time::ReminderTime,
    routine_spans::RoutineSpans,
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
        let planned = schedule.planned.iter();
        let planned = planned.map(|planned| schedule.find_time(planned));
        // Whatever is due already is shown now.
        let nudges = schedule.nudges.iter();
        let nudges = nudges.map(|nudge| nudge.at.max(local_time.now));
        let tomorrow = local_time.today.tomorrow().ok();
        let tomorrow = tomorrow.and_then(|day| find_new_summary(sources, day, local_time));
        planned
            .chain(schedule.find_missed_summary_time())
            .chain(schedule.next_summary)
            .chain(tomorrow)
            .chain(nudges)
            .chain([add(local_time.now, LONGEST_WAIT)])
            .min()
    }

    /// What waits for the end of a routine, or of the quiet hours after this
    /// device has missed it. To be kept before the alarm is set.
    pub fn list_held(sources: &ReminderSources, local_time: &LocalTime) -> Vec<HeldReminder> {
        if sources.device.is_silent {
            return Vec::new();
        }
        let schedule = Schedule::new(sources, local_time);
        let planned = schedule.planned.iter();
        let held = planned.filter(|planned| schedule.is_held(planned));
        held.map(|planned| schedule.create_held(planned)).collect()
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
    /// While my routines hold back what can wait.
    spans: Vec<TimeSpan>,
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
        let list_new = |planned: Vec<_>| {
            let mut planned = ReminderHistory::list_new(device, planned);
            planned.retain(|planned| planned.ends.is_none_or(|ends| ends > local_time.now));
            planned
        };
        let spans = RoutineSpans::list(&sources.routines, local_time.now);
        let time = ReminderTime {
            preferences: &sources.preferences,
            spans: &spans,
            held: &device.held,
            local_time,
        };
        let planned = PlannedReminders::list(sources, local_time).into_iter();
        let planned = planned.filter_map(|planned| time.postpone(planned));
        let planned = list_new(planned.collect());
        let summary = find_new_summary(sources, local_time.today, local_time);
        let is_missed = |at: &Timestamp| *at <= local_time.now;
        Self {
            sources,
            local_time,
            planned,
            spans,
            nudges: list_new(PlannedReminders::list_nudges(sources)),
            missed_summary: summary.filter(is_missed),
            next_summary: summary.filter(|at| !is_missed(at)),
        }
    }

    /// Tasks and events in one bundle, and the summary of the day.
    fn list_due_together(&self) -> Vec<ReminderBundle> {
        let now = self.local_time.now;
        let is_summary_due = self.find_missed_summary_time().is_some_and(|at| at <= now);
        let summary = self.missed_summary.filter(|_| is_summary_due);
        if summary.is_none() && !self.planned.iter().any(|planned| self.is_due(planned)) {
            return Vec::new();
        }
        let today = self.local_time.today;
        let items = summary.map(|_| MorningSummary::list(self.sources, today, self.local_time));
        let items = items.unwrap_or_default();
        let named = list_named(&items);
        // There is no room for it in the summary, so it comes at its own time.
        let is_left_out = |planned: &&PlannedReminder| {
            let subject = planned.key.subject;
            let is_entry = matches!(subject, ReminderSubject::Entry(_));
            let is_unnamed = is_entry && !named.contains(&subject);
            let is_in_summary = self.is_in_summary(planned, &named);
            summary.is_some() && is_unnamed && is_in_summary && !self.is_due(planned)
        };
        let coming = self.planned.iter();
        let coming = coming.filter(|planned| self.comes_now(planned));
        let mut coming: Vec<_> = coming.filter(|planned| !is_left_out(planned)).collect();
        coming.sort_by_key(|planned| (planned.key.begins, planned.at));
        let (summed_up, others): (Vec<_>, Vec<_>) = coming
            .into_iter()
            .partition(|planned| summary.is_some() && self.is_in_summary(planned, &named));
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
            items: items.into_iter().map(|summed_up| summed_up.item).collect(),
            keys: summed_up
                .iter()
                .map(|planned| planned.key)
                .chain([create_summary_key(today)])
                .collect(),
        });
        summary.into_iter().chain(reminders).collect()
    }

    /// Whether the summary of today takes care of it. `named` is what it says by
    /// name.
    fn is_in_summary(&self, planned: &PlannedReminder, named: &[ReminderSubject]) -> bool {
        let day = self.find_day(planned);
        let today = self.local_time.today;
        match planned.key.subject {
            // One from yesterday that still goes on is left out.
            ReminderSubject::PrivateEvent => day == today,
            // Somebody waits for an answer. A number does not say that.
            ReminderSubject::Offer(_) => named.contains(&planned.key.subject),
            ReminderSubject::Unanswered(id) => named.contains(&ReminderSubject::Offer(id)),
            ReminderSubject::StillOpen(id) => named.contains(&ReminderSubject::Entry(id)),
            ReminderSubject::OfferRelief(_) => false,
            _ => day <= today,
        }
    }

    /// When to come with a reminder, each on its own. An alarm may ring a
    /// little late, just after it has become quiet.
    fn find_time(&self, planned: &PlannedReminder) -> Timestamp {
        if is_recent(planned.at, self.local_time) {
            planned.at.max(self.local_time.now)
        } else {
            self.create_time().find_catch_up(planned).at
        }
    }

    fn is_due(&self, planned: &PlannedReminder) -> bool {
        self.find_time(planned) <= self.local_time.now
    }

    /// Whoever has refused what was held back may see it later.
    fn is_held(&self, planned: &PlannedReminder) -> bool {
        let was_held = self.find_held(planned).is_some();
        let has_waited = planned.at <= self.local_time.now;
        planned.held_since.is_some() || (has_waited && (was_held || !self.is_due(planned)))
    }

    /// What is due and still not shown keeps its time, so that it is given up
    /// at some point.
    fn create_held(&self, planned: &PlannedReminder) -> HeldReminder {
        let held = self.find_held(planned);
        let since = planned.held_since;
        let since = since.or_else(|| self.create_time().find_catch_up(planned).held_since);
        let at = self.find_time(planned);
        let was_until = held.filter(|_| self.is_due(planned)).map(|held| held.until);
        HeldReminder {
            key: planned.key,
            since: since.or(held.and_then(|held| held.since)),
            until: was_until.map_or(at, |until| until.min(at)),
        }
    }

    fn find_held(&self, planned: &PlannedReminder) -> Option<&HeldReminder> {
        let mut held = self.sources.device.held.iter();
        held.find(|held| held.key == planned.key)
    }

    fn find_missed_summary_time(&self) -> Option<Timestamp> {
        let now = self.local_time.now;
        self.missed_summary.map(|at| {
            let quiet_end = self.create_time().find_quiet_end(now);
            let quiet_end = quiet_end.filter(|_| !is_recent(at, self.local_time));
            quiet_end.unwrap_or(now)
        })
    }

    fn create_time(&self) -> ReminderTime<'_> {
        ReminderTime {
            preferences: &self.sources.preferences,
            spans: &self.spans,
            held: &self.sources.device.held,
            local_time: self.local_time,
        }
    }

    /// Whatever would come soon anyway comes now, unless the morning summary
    /// is about to bring it or a routine holds it back.
    fn comes_now(&self, planned: &PlannedReminder) -> bool {
        let now = self.local_time.now;
        // The alarm rings some seconds into the minute.
        let this_minute = now.unix_millis - now.unix_millis.rem_euclid(MINUTE);
        let is_soon = planned.at.unix_millis <= this_minute.saturating_add(CLOSE);
        let is_later = |summary| planned.at >= summary;
        let comes_along = is_soon && !self.next_summary.is_some_and(is_later);
        self.is_due(planned) || (comes_along && !self.is_held(planned))
    }

    fn create_item(&self, planned: &PlannedReminder) -> ReminderItem {
        let begins = self.convert(planned.key.begins);
        let is_task = planned.kind == ReminderItemKind::Task;
        let is_late = is_task && !is_recent(planned.key.begins, self.local_time);
        // It counts that it is open, not since when.
        let is_question = matches!(
            planned.key.subject,
            ReminderSubject::Offer(_)
                | ReminderSubject::Unanswered(_)
                | ReminderSubject::StillOpen(_)
                | ReminderSubject::OfferRelief(_)
        );
        ReminderItem {
            kind: planned.kind,
            title: planned.title.clone(),
            time: (!is_late && !is_question).then_some(begins.time()),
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

    /// Only a time beyond the year 9999 cannot be converted.
    fn convert(&self, at: Timestamp) -> DateTime {
        TimeZoneConversion::to_datetime(at, &self.local_time.time_zone).unwrap_or(DateTime::MAX)
    }
}

/// What the summary says by name. The rest is only counted.
fn list_named(items: &[SummaryItem]) -> Vec<ReminderSubject> {
    let named = items
        .iter()
        .filter(|summed_up| summed_up.item.title.is_some());
    let named = named.map(|summed_up| summed_up.subject);
    named.take(MOST_LINES).collect()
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
        follow_up::{FollowUp, FollowUpKind},
        household::{MemberId, OfferId, RoutineId, StepId, TaskId},
        reminder::{OpenOffer, test_data::*},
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
            let held = ReminderSchedule::list_held(&sources, &now);
            sources.device = ReminderHistory::hold(sources.device, held);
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

    /// Asked by somebody at that time, as far as this device knows.
    fn with_offer(
        sources: ReminderSources,
        title: &str,
        is_urgent: bool,
        seen_at: Timestamp,
    ) -> ReminderSources {
        let number = u8::try_from(title.len()).unwrap();
        let offer = OpenOffer {
            offer_id: OfferId::from_bytes([number; 16]),
            task_id: None,
            title: title.into(),
            is_request: false,
            is_urgent,
            due: None,
            follow_up_days: 3,
        };
        let mut offers = sources.offers.clone();
        offers.push(offer);
        ReminderSources {
            device: ReminderHistory::see_offers(sources.device, &offers, seen_at),
            offers,
            ..sources
        }
    }

    /// The summary of today was there already.
    fn after_seven() -> ReminderSources {
        let mut sources = usual();
        remember(&mut sources, &local(TODAY, 7, 0));
        sources
    }

    #[test]
    fn an_urgent_question_comes_at_once_and_only_once() {
        let mut sources = with_offer(nothing(), "Fetch", true, moment(TODAY, 12, 0));
        let now = local(TODAY, 12, 0);
        assert_eq!(next(&sources, &now), Some(now.now));
        let bundles = ReminderSchedule::list_due(&sources, &now);
        let expected = ReminderItem {
            kind: ReminderItemKind::Offer,
            title: Some("Fetch".into()),
            time: None,
            is_tomorrow: false,
            minutes_left: None,
        };
        assert_eq!(bundles[0].items, [expected]);
        remember(&mut sources, &now);
        for day in [TODAY, TODAY.tomorrow().unwrap()] {
            assert!(due(&sources, &local(day, 13, 0)).is_empty());
        }
        assert_eq!(sources.device.shown, [], "it is kept with the offer");
    }

    #[test]
    fn a_question_without_an_answer_comes_once_more() {
        let mut sources = with_offer(nothing(), "Fetch", false, moment(TODAY, 12, 0));
        let in_days = |days: i64| TODAY.checked_add(days.days()).unwrap();
        let again = local(in_days(3), 12, 0);
        assert_eq!(next(&sources, &local(TODAY, 12, 0)), Some(again.now));
        assert!(due(&sources, &local(in_days(3), 11, 0)).is_empty());
        let bundles = ReminderSchedule::list_due(&sources, &again);
        let expected = ReminderItem {
            kind: ReminderItemKind::Unanswered,
            title: Some("Fetch".into()),
            time: None,
            is_tomorrow: false,
            minutes_left: None,
        };
        assert_eq!(bundles[0].items, [expected]);
        // This device was off, and it still comes.
        assert_eq!(
            due(&sources, &local(in_days(9), 9, 0)),
            reminders(&["Fetch"])
        );
        remember(&mut sources, &again);
        for days in 3..20 {
            assert!(due(&sources, &local(in_days(days), 13, 0)).is_empty());
        }
    }

    fn follow_up(kind: FollowUpKind, at: Timestamp) -> FollowUp {
        FollowUp {
            task_id: task("Boots", TODAY, None).entry.task.task_id,
            number: 1,
            title: "Boots".into(),
            kind,
            at,
        }
    }

    #[test]
    fn what_is_still_open_comes_without_a_time_and_not_at_night() {
        let member_id = MemberId::from_bytes([2; 16]);
        for (kind, item_kind) in [
            (FollowUpKind::RemindAgain, Some(ReminderItemKind::Task)),
            (
                FollowUpKind::OfferRelief,
                Some(ReminderItemKind::OfferRelief),
            ),
            // Only the other one hears of it.
            (FollowUpKind::AskRelief(member_id), None),
        ] {
            let mut sources = ReminderSources {
                follow_ups: vec![follow_up(kind, moment(TODAY, 21, 30))],
                ..after_seven()
            };
            assert!(due(&sources, &local(TODAY, 21, 30)).is_empty());
            let morning = local(TODAY.tomorrow().unwrap(), 7, 0);
            // The summary has nothing to say.
            let bundles = ReminderSchedule::list_due(&sources, &morning).into_iter();
            let items = bundles.flat_map(|bundle| bundle.items);
            let expected = item_kind.map(|kind| ReminderItem {
                kind,
                title: Some("Boots".into()),
                time: None,
                is_tomorrow: false,
                minutes_left: None,
            });
            assert_eq!(items.collect::<Vec<_>>(), Vec::from_iter(expected));
            remember(&mut sources, &morning);
            assert!(due(&sources, &morning).is_empty());
        }
    }

    #[test]
    fn the_summary_says_it_unless_it_asks_something_else() {
        let member = with_offer(usual(), "Fetch", false, moment(TODAY, 6, 0));
        let mut asked = ReminderSources {
            occurrences: vec![task("Boots", TODAY, None)],
            ..member
        };
        let seven = local(TODAY, 7, 0);
        let first = follow_up(FollowUpKind::RemindAgain, seven.now);
        asked.follow_ups = vec![first];
        assert_eq!(due(&asked, &seven), summary(&["Fetch", "Boots"]));
        asked.follow_ups = vec![follow_up(FollowUpKind::OfferRelief, seven.now)];
        let both = [summary(&["Fetch", "Boots"]), reminders(&["Boots"])].concat();
        assert_eq!(due(&asked, &seven), both);
        // The question itself is part of the summary.
        asked.follow_ups.clear();
        asked.device.seen_offers[0].seen_at = moment(date(2027, 1, 2), 7, 0);
        asked.device.starts_at = moment(date(2027, 1, 2), 6, 0);
        assert_eq!(due(&asked, &seven), summary(&["Fetch", "Boots"]));
        // Not if there is no room for it.
        asked.occurrences = (0..5)
            .map(|number| task(&format!("Task {number}"), TODAY, Some(clock(8, number))))
            .collect();
        let named = ["Task 0", "Task 1", "Task 2", "Task 3", "Task 4", "Fetch"];
        assert_eq!(
            due(&asked, &seven),
            [summary(&named), reminders(&["Fetch"])].concat()
        );
        asked.offers.clear();
        asked
            .occurrences
            .push(task("Boots", TODAY, Some(clock(9, 0))));
        asked.follow_ups = vec![follow_up(FollowUpKind::RemindAgain, seven.now)];
        assert_eq!(due(&asked, &seven).len(), 2);
    }

    #[test]
    fn a_question_that_can_wait_only_comes_in_the_morning() {
        let sources = with_offer(after_seven(), "Fetch", false, moment(TODAY, 12, 0));
        assert!(due(&sources, &local(TODAY, 12, 0)).is_empty());
        let tomorrow = local(TODAY.tomorrow().unwrap(), 7, 0);
        assert_eq!(next(&sources, &local(TODAY, 12, 0)), Some(tomorrow.now));
        assert_eq!(due(&sources, &tomorrow), summary(&["Fetch"]));
    }

    #[test]
    fn a_question_waits_for_the_end_of_the_quiet_hours_but_for_no_routine() {
        let night = with_offer(after_seven(), "Fetch", true, moment(TODAY, 23, 0));
        assert!(due(&night, &local(TODAY, 23, 0)).is_empty());
        let tomorrow = local(TODAY.tomorrow().unwrap(), 7, 0);
        assert_eq!(next(&night, &local(TODAY, 23, 0)), Some(tomorrow.now));
        // Once is enough: the summary names it.
        assert_eq!(due(&night, &tomorrow), summary(&["Fetch"]));

        let evening = with_offer(after_seven(), "Fetch", true, moment(TODAY, 17, 5));
        let running = local(TODAY, 17, 5);
        let spans = ReminderSources {
            routines: vec![whole_evening(running.now, |run| run)],
            ..evening
        };
        assert!(due(&spans, &running).contains(&reminders(&["Fetch"])[0]));
        // Also if the device was off when it came.
        let later = local(TODAY, 17, 40);
        assert!(due(&spans, &later).contains(&reminders(&["Fetch"])[0]));
    }

    #[test]
    fn a_question_the_summary_has_no_room_for_comes_beside_it() {
        let mut sources = usual();
        for title in ["A", "BB", "CCC", "DDDD", "EEEEE", "FFFFFF"] {
            sources = with_offer(sources, title, false, moment(TODAY, 6, 30));
        }
        let now = local(TODAY, 7, 0);
        let sources = with_offer(sources, "Fetch it", true, moment(TODAY, 6, 30));
        let bundles = due(&sources, &now);
        assert_eq!(bundles[0].1.len(), 7);
        assert_eq!(bundles[1..], reminders(&["Fetch it"]));
    }

    #[test]
    fn after_two_days_a_question_is_no_news_any_more() {
        let seen = moment(TODAY, 12, 0);
        let sources = with_offer(nothing(), "Fetch", true, seen);
        let at = |millis| LocalTime {
            now: add(seen, millis),
            ..local(TODAY.tomorrow().unwrap().tomorrow().unwrap(), 12, 0)
        };
        let two_days = 48 * 60 * MINUTE;
        assert_eq!(due(&sources, &at(two_days - 1)).len(), 1);
        assert!(due(&sources, &at(two_days)).is_empty());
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

    /// The evening of the design, planned from 17:20 to 20:00.
    fn whole_evening(now: Timestamp, change: impl FnOnce(RoutineRun) -> RoutineRun) -> RoutineDay {
        let mut day = routine(1, TODAY, 17, 20);
        day.planned.routine.steps = evening().steps;
        let mut run = run_of(&day.planned);
        run.plan.goal = moment(TODAY, 20, 0);
        day.progress = RunSchedule::build(&change(run), now);
        day
    }

    fn plan(sources: &mut ReminderSources, now: &LocalTime) {
        let held = ReminderSchedule::list_held(sources, now);
        sources.device = ReminderHistory::hold(sources.device.clone(), held);
    }

    #[test]
    fn what_can_wait_comes_when_the_routine_is_over() {
        let noon = local(TODAY, 12, 0);
        let mut sources = with_routines(nothing(), &[whole_evening(noon.now, |run| run)]);
        sources.occurrences = vec![
            task("Before", TODAY, at(17, 0)),
            task("Meanwhile", TODAY, at(18, 0)),
            task("Soon after", TODAY, at(20, 10)),
        ];
        sources.entries = vec![event("Call", TODAY, at(20, 0).zip(at(20, 30)))];
        let end = moment(TOMORROW, 0, 0);
        let expected = [
            "01-05 17:00 Reminders 1",
            "01-05 17:05 Routines 1",
            // Too late if it waited.
            "01-05 19:30 Reminders 1",
            "01-05 20:00 Reminders 2",
        ];
        assert_eq!(play(sources, &noon, end), expected);
    }

    #[test]
    fn nothing_that_is_held_back_comes_along() {
        let noon = local(TODAY, 12, 0);
        let mut sources = with_routines(nothing(), &[whole_evening(noon.now, |run| run)]);
        sources.occurrences = vec![task("Held", TODAY, at(18, 0))];
        sources.entries = vec![event("Call", TODAY, at(20, 0).zip(at(20, 30)))];
        sources.preferences.event_lead_minutes = 10;
        let rings = local(TODAY, 19, 50);
        assert_eq!(due(&sources, &rings), reminders(&["Call"]));
    }

    #[test]
    fn a_routine_that_ended_early_lets_go_at_once() {
        let begin =
            |run| RunUpdate::start_step(run, StepId::from_bytes([1; 16]), moment(TODAY, 17, 20));
        let begin = |run| begin(run).unwrap();
        let six = local(TODAY, 17, 30);
        let mut sources = with_routines(nothing(), &[whole_evening(six.now, begin)]);
        sources.occurrences = vec![task("Laundry", TODAY, at(18, 0))];
        sources.entries = vec![event("Call", TODAY, at(20, 0).zip(at(20, 30)))];
        sources.preferences.event_lead_minutes = 15;
        plan(&mut sources, &six);
        assert_eq!(sources.device.held.len(), 1);
        // The call comes through and is the last thing this device has shown.
        let rings = local(TODAY, 19, 45);
        plan(&mut sources, &rings);
        assert_eq!(due(&sources, &rings), reminders(&["Call"]));
        remember(&mut sources, &rings);
        // Only now it hears that the routine was over at half past six.
        let now = local(TODAY, 19, 50);
        sources.routines = vec![whole_evening(now.now, |run| {
            RunUpdate::finish(begin(run), moment(TODAY, 18, 30)).unwrap()
        })];
        plan(&mut sources, &now);
        assert_eq!(next(&sources, &now), Some(now.now));
        assert_eq!(due(&sources, &now), reminders(&["Laundry"]));
        remember(&mut sources, &now);
        plan(&mut sources, &now);
        assert_eq!(due(&sources, &now), []);
        assert_eq!(sources.device.held, []);
    }

    #[test]
    fn what_was_missed_before_a_routine_waits_for_its_end() {
        let now = local(TODAY, 18, 0);
        let mut sources = with_routines(nothing(), &[whole_evening(now.now, |run| run)]);
        sources.occurrences = vec![task("Missed", TODAY, at(12, 0))];
        assert_eq!(due(&sources, &now), []);
        assert_eq!(next(&sources, &now), Some(moment(TODAY, 20, 0)));
        assert_eq!(ReminderSchedule::list_held(&sources, &now).len(), 1);
        // The alarm of a quarter past rings a little late.
        sources
            .occurrences
            .push(task("Just now", TODAY, at(17, 19)));
        let now = local(TODAY, 17, 25);
        assert_eq!(due(&sources, &now)[..1], reminders(&["Just now"]));
    }

    #[test]
    fn what_waits_outlives_whatever_else_is_shown() {
        let yesterday = TODAY.yesterday().unwrap();
        let now = local(TODAY, 18, 0);
        let mut sources = with_routines(nothing(), &[whole_evening(now.now, |run| run)]);
        sources.device = ReminderHistory::begin(moment(yesterday, 8, 0));
        sources.occurrences = vec![task("Missed", yesterday, at(9, 0))];
        plan(&mut sources, &now);
        remember(&mut sources, &now);
        plan(&mut sources, &now);
        let over = local(TODAY, 20, 0);
        assert_eq!(next(&sources, &now), Some(over.now));
        assert_eq!(due(&sources, &over), reminders(&["Missed"]));
    }

    #[test]
    fn a_routine_that_is_gone_does_not_start_the_wait_again() {
        let now = local(TODAY, 18, 0);
        let mut sources = with_routines(nothing(), &[whole_evening(now.now, |run| run)]);
        sources.occurrences = vec![task("Missed", TODAY, at(12, 0))];
        plan(&mut sources, &now);
        assert_eq!(sources.device.held[0].since, Some(moment(TODAY, 17, 20)));
        // Another one takes its place.
        let mut other = whole_evening(now.now, |run| run);
        other.planned.steps[0].begins = moment(TODAY, 19, 50);
        let span = [moment(TODAY, 19, 50), moment(TOMORROW, 0, 0)];
        other.progress.steps.truncate(1);
        other.progress.steps[0].begins = span[0];
        other.progress.steps[0].step.minutes = 250;
        other.progress.goal = span[1];
        other.progress.hold_until = span[1];
        sources.routines = vec![other];
        let now = local(TODAY, 20, 0);
        plan(&mut sources, &now);
        assert_eq!(sources.device.held[0].until, moment(TODAY, 21, 20));
    }

    #[test]
    fn the_summary_leaves_what_it_does_not_name_for_its_own_time() {
        let mut sources = usual();
        let early = (0..MOST_LINES).map(|number| task(&format!("Early {number}"), TODAY, at(6, 0)));
        sources.occurrences = early.collect();
        sources.occurrences.push(task("Bus", TODAY, at(7, 5)));
        sources.device.private_times = vec![private_time(TODAY, Some(moment(TODAY, 7, 5)), false)];
        let end = moment(TODAY, 8, 0);
        let expected = ["01-05 07:00 MorningSummary 7", "01-05 07:05 Reminders 1"];
        assert_eq!(play(sources, &local(TODAY, 6, 30), end), expected);
    }

    #[test]
    fn only_what_waits_is_held() {
        let mut sources = nothing();
        sources.occurrences = vec![
            task("Due", TODAY, at(12, 0)),
            task("Later", TODAY, at(18, 0)),
        ];
        let now = local(TODAY, 13, 0);
        assert_eq!(ReminderSchedule::list_held(&sources, &now), []);
        // The phone has refused it, although it does not wait any more.
        let key = |sources: &ReminderSources, title| {
            let planned = PlannedReminders::list(sources, &now).into_iter();
            let mut planned = planned.filter(|planned| planned.title.as_deref() == Some(title));
            planned.next().unwrap().key
        };
        let known = sources.clone();
        let held = |title, until| HeldReminder {
            key: key(&known, title),
            since: Some(moment(TODAY, 9, 0)),
            until,
        };
        let (earlier, later) = (moment(TODAY, 12, 30), moment(TODAY, 18, 0));
        let expected = [held("Due", earlier)];
        let known_later = [held("Due", later)];
        sources.device.held = vec![expected[0], held("Later", later)];
        assert_eq!(ReminderSchedule::list_held(&sources, &now), expected);
        // It is due earlier than was known.
        sources.device.held = known_later.to_vec();
        let expected = [held("Due", now.now)];
        assert_eq!(ReminderSchedule::list_held(&sources, &now), expected);
        sources.device.is_silent = true;
        assert_eq!(ReminderSchedule::list_held(&sources, &now), []);
    }

    #[test]
    fn the_morning_summary_leaves_what_waits_for_later() {
        let mut morning = routine(1, TODAY, 7, 0);
        morning.planned.routine.lead_minutes = 0;
        let mut sources = with_routines(usual(), &[morning]);
        sources.occurrences = vec![
            task("Bins", TODAY, at(7, 30)),
            task("Night", TODAY, at(3, 0)),
        ];
        sources.device = ReminderHistory::begin(moment(TODAY, 0, 0));
        let end = moment(TODAY, 23, 0);
        let expected = [
            "01-05 07:00 MorningSummary 2",
            "01-05 07:00 Routines 1",
            "01-05 08:00 Reminders 2",
        ];
        assert_eq!(play(sources, &local(TODAY, 1, 0), end), expected);
    }

    #[test]
    fn the_summary_only_covers_what_it_names() {
        let mut sources = usual();
        sources.preferences.quiet_until = clock(6, 0);
        sources.device = ReminderHistory::begin(moment(TODAY, 0, 0));
        // It goes on since yesterday, so the summary does not name it.
        let yesterday = TODAY.yesterday().unwrap();
        let mut party = private_time(yesterday, Some(moment(yesterday, 23, 0)), true);
        party.ends = Some(moment(TODAY, 9, 0));
        sources.device.private_times = vec![party];
        sources.device.starts_at = moment(yesterday, 12, 0);
        sources.device.last_check_at = moment(yesterday, 12, 0);
        sources.occurrences = vec![task("Old", yesterday, at(12, 30))];
        let now = local(TODAY, 7, 0);
        let expected = [summary(&["Old"]), reminders(&["private"])].concat();
        assert_eq!(due(&sources, &now), expected);
    }

    #[test]
    fn a_late_alarm_does_not_open_the_quiet_hours_for_others() {
        let mut sources = usual();
        sources.occurrences = vec![task("Missed", TODAY, at(12, 0))];
        sources.entries = vec![event("Flight", TOMORROW, at(6, 0).zip(at(8, 0)))];
        let late = local(TODAY, 21, 13);
        assert_eq!(due(&sources, &late), reminders(&["Flight"]));
        plan(&mut sources, &late);
        remember(&mut sources, &late);
        let seven = local(TOMORROW, 7, 0);
        assert_eq!(next(&sources, &late), Some(seven.now));
        assert_eq!(due(&sources, &seven), summary(&["Flight", "Missed"]));
    }

    #[test]
    fn a_summary_that_was_missed_waits_for_the_end_of_the_quiet_hours() {
        let mut sources = usual();
        sources.preferences.quiet_from = clock(9, 0);
        sources.preferences.quiet_until = clock(11, 0);
        sources.occurrences = vec![task("Paper", TODAY, None)];
        let now = local(TODAY, 10, 0);
        assert_eq!(due(&sources, &now), []);
        assert_eq!(next(&sources, &now), Some(moment(TODAY, 11, 0)));
        let rings = local(TODAY, 11, 0);
        assert_eq!(due(&sources, &rings), summary(&["Paper"]));
    }

    /// Numbers that look random and are the same every time.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, sides: i64) -> i64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005);
            self.0 = self.0.wrapping_add(1_442_695_040_888_963_407);
            i64::try_from(self.0 >> 33).unwrap() % sides
        }

        fn draw_moment(&mut self) -> Timestamp {
            add(moment(TODAY, 0, 0), self.roll(24 * 60) * MINUTE)
        }

        fn draw_clock(&mut self) -> Time {
            clock(self.roll(24) as i8, self.roll(60) as i8)
        }
    }

    /// A routine and what the household taps, one after the other.
    struct Evening {
        run: RoutineRun,
        planned: PlannedRoutine,
        taps: Vec<Tap>,
    }

    struct Tap {
        /// When this device hears of it.
        heard_at: Timestamp,
        at: Timestamp,
        kind: i64,
    }

    impl Evening {
        fn draw(dice: &mut Dice, number: u8, is_heard_late: bool) -> Self {
            let begins = dice.draw_moment();
            let mut planned = routine(number, TODAY, 12, 0).planned;
            let mut from = begins;
            for step in &mut planned.steps {
                step.step.minutes = 1 + dice.roll(150) as u16;
                step.begins = from;
                from = add(from, i64::from(step.step.minutes) * MINUTE);
                step.ends = from;
            }
            let steps = planned.steps.iter().map(|step| step.step.clone());
            planned.routine.steps = steps.collect();
            let run = run_of(&planned);
            let mut at = add(begins, (dice.roll(60) - 30) * MINUTE);
            let taps = (0..dice.roll(4)).map(|_| {
                at = add(at, dice.roll(90) * MINUTE);
                let late = if is_heard_late { dice.roll(180) } else { 0 };
                Tap {
                    heard_at: add(at, late * MINUTE),
                    at,
                    kind: dice.roll(5),
                }
            });
            let taps = taps.collect();
            Self { run, planned, taps }
        }

        fn look(&self, now: Timestamp) -> RoutineDay {
            let mut run = self.run.clone();
            let step_id = |index: usize| run.plan.steps[index].step_id;
            let (first, second) = (step_id(0), step_id(1));
            for tap in self.taps.iter().filter(|tap| tap.heard_at <= now) {
                let before = run.clone();
                let after = match tap.kind {
                    0 | 1 => RunUpdate::start_step(run, first, tap.at),
                    2 => RunUpdate::start_step(run, second, tap.at),
                    3 => RunUpdate::extend_step(run, second, 30),
                    _ => RunUpdate::finish(run, tap.at),
                };
                run = after.unwrap_or(before);
            }
            RoutineDay {
                planned: self.planned.clone(),
                progress: RunSchedule::build(&run, now),
            }
        }
    }

    /// What this device shows until two days later, whatever is tapped.
    fn watch(
        mut sources: ReminderSources,
        evenings: &[Evening],
        start: Timestamp,
        delay: i64,
    ) -> Vec<(ReminderKey, Timestamp)> {
        let taps = evenings.iter().flat_map(|evening| &evening.taps);
        let heard: Vec<_> = taps.map(|tap| tap.heard_at).collect();
        let end = moment(TOMORROW, 23, 0);
        let mut shown = Vec::new();
        let mut now = start;
        for _ in 0..200 {
            let local_time = LocalTime {
                now,
                today: TimeZoneConversion::to_datetime(now, ZONE).unwrap().date(),
                time_zone: ZONE.into(),
            };
            let look = |evening: &Evening| evening.look(now);
            sources.routines = evenings.iter().map(look).collect();
            plan(&mut sources, &local_time);
            for bundle in ReminderSchedule::list_due(&sources, &local_time) {
                shown.extend(bundle.keys.iter().map(|key| (*key, now)));
                sources.device = ReminderHistory::add(sources.device, &bundle.keys, now);
            }
            let alarm = next(&sources, &local_time).unwrap();
            assert!(alarm > now, "the alarm rings in vain");
            let taps = heard.iter().copied().filter(|at| *at > now);
            // The phone may let the alarm ring late.
            now = taps.chain([add(alarm, delay)]).min().unwrap();
            if now > end {
                return shown;
            }
        }
        panic!("the alarm rings all the time");
    }

    #[test]
    fn whatever_happens_every_reminder_comes_exactly_once_and_in_time() {
        let start = moment(TODAY.yesterday().unwrap(), 0, 0);
        for seed in 0..16 {
            let mut dice = Dice(seed);
            let mut sources = nothing();
            sources.device = ReminderHistory::begin(start);
            sources.preferences.quiet_from = dice.draw_clock();
            sources.preferences.quiet_until = dice.draw_clock();
            sources.preferences.event_lead_minutes = dice.roll(120) as u16;
            let mut draw = |prefix: &str, number| {
                let begins = dice.draw_moment();
                let time = TimeZoneConversion::to_datetime(begins, ZONE).unwrap();
                (format!("{prefix}{}", "x".repeat(number)), time.time())
            };
            let tasks = (0..6).map(|number| draw("task", number));
            let tasks = tasks.map(|(title, time)| task(&title, TODAY, Some(time)));
            sources.occurrences = tasks.collect();
            let events = (0..6).map(|number| draw("event", number));
            let events =
                events.map(|(title, time)| event(&title, TODAY, Some((time, clock(23, 59)))));
            sources.entries = events.collect();
            let is_heard_late = seed % 2 == 1;
            let evenings: Vec<_> = (1..=dice.roll(4) as u8)
                .map(|number| Evening::draw(&mut dice, number, is_heard_late))
                .collect();
            let preferences = sources.preferences;
            let quiet = preferences.quiet_until - preferences.quiet_from;
            let quiet = (quiet.total(jiff::Unit::Minute).unwrap() as i64).rem_euclid(24 * 60);

            let expected = PlannedReminders::list(&sources, &local(TODAY, 0, 0));
            let delay = if seed % 4 > 1 {
                dice.roll(15) * MINUTE
            } else {
                0
            };
            let shown = watch(sources, &evenings, start, delay);
            for planned in expected {
                let times = shown.iter().filter(|(key, _)| *key == planned.key);
                let times: Vec<_> = times.map(|(_, at)| *at).collect();
                assert_eq!(times.len(), 1, "seed {seed}: {planned:?} {times:?}");
                let late = (times[0].unix_millis - planned.at.unix_millis) / MINUTE;
                let is_event = planned.kind == ReminderItemKind::Event;
                assert!(
                    !is_event || times[0] <= add(planned.key.begins, delay),
                    "seed {seed}"
                );
                let longest = 4 * 60 + quiet + delay / MINUTE;
                assert!(late <= longest, "seed {seed}: {late}");
            }
        }
    }
}
