//! When a reminder may come.

use jiff::civil::DateTime;

use crate::{
    household::Timestamp,
    local_time::LocalTime,
    planned_reminders::{PlannedReminder, to_timestamp},
    quiet_hours::QuietHours,
    reminder::{HeldReminder, ReminderItemKind, ReminderPreferences, TimeSpan},
    time_zone_conversion::TimeZoneConversion,
};

const MINUTE: i64 = 60_000;

/// No routine holds a reminder back for longer.
const LONGEST_HOLD: i64 = 4 * 60 * MINUTE;

/// The quiet hours can end twice, before and after the clocks go back. Then
/// it is looked at again after this time.
const REPEATED_HOUR_STEP: i64 = 15 * MINUTE;

/// Moves a reminder out of the quiet hours and out of the routines. Both are
/// looked at for this one reminder alone, whatever else is due.
#[derive(Debug)]
pub(crate) struct ReminderTime<'a> {
    pub preferences: &'a ReminderPreferences,
    /// In order and without overlaps.
    pub spans: &'a [TimeSpan],
    /// What waited already when this device looked last.
    pub held: &'a [HeldReminder],
    pub local_time: &'a LocalTime,
}

/// When a reminder comes that was missed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CatchUp {
    pub at: Timestamp,
    /// Since when a routine holds it back, if one does.
    pub held_since: Option<Timestamp>,
}

impl ReminderTime<'_> {
    /// Moves a reminder that is planned for the time somebody chose. `None`
    /// only beyond the year 9999.
    pub fn postpone(&self, mut planned: PlannedReminder) -> Option<PlannedReminder> {
        planned.at = self.leave_quiet_hours(&planned)?;
        if let Some(span) = self.find_span(&planned, planned.at)
            && let since = self.find_hold_start(&planned, planned.at)
            && let Some(release) = self.find_release(&planned, span, since)
        {
            planned.at = release;
            planned.held_since = Some(since);
        }
        Some(planned)
    }

    /// When a reminder comes that this device has missed. That is now, unless
    /// it is quiet or a routine has begun since.
    pub fn find_catch_up(&self, planned: &PlannedReminder) -> CatchUp {
        let now = self.local_time.now;
        let at = self.find_quiet_end(now).unwrap_or(now);
        let begun_since = |span: &&TimeSpan| planned.at < span.begins;
        let span = self.find_span(planned, at).filter(begun_since);
        // Counted from its beginning, so that looking again changes nothing.
        let release = span.and_then(|span| {
            let since = self.find_hold_start(planned, span.begins);
            let release = self.find_release(planned, span, since)?;
            (release > at).then_some(CatchUp {
                at: release,
                held_since: Some(since),
            })
        });
        release.unwrap_or(CatchUp {
            at,
            held_since: None,
        })
    }

    /// `begins`, unless another routine held it back before.
    fn find_hold_start(&self, planned: &PlannedReminder, begins: Timestamp) -> Timestamp {
        let mut held = self.held.iter().filter(|held| held.key == planned.key);
        let since = held.find_map(|held| held.since);
        since.map_or(begins, |since| since.min(begins))
    }

    /// When the quiet hours end, if there are any at `at`.
    pub fn find_quiet_end(&self, at: Timestamp) -> Option<Timestamp> {
        let local = self.to_local(at)?;
        if !QuietHours::contain(self.preferences, local.time()) {
            return None;
        }
        let end = self.to_moment(QuietHours::find_end(self.preferences, local))?;
        // An hour that is there twice ends for the first time before.
        Some(if end <= at {
            add(at, REPEATED_HOUR_STEP)
        } else {
            end
        })
    }

    fn leave_quiet_hours(&self, planned: &PlannedReminder) -> Option<Timestamp> {
        let local = self.to_local(planned.at)?;
        if !QuietHours::contain(self.preferences, local.time()) {
            return Some(planned.at);
        }
        let end = self.to_moment(QuietHours::find_end(self.preferences, local))?;
        let is_event = planned.kind == ReminderItemKind::Event;
        if !is_event || end <= planned.key.begins {
            return Some(end);
        }
        // Too late for something that begins before. A skipped hour may move
        // the last minute.
        let last_minute = QuietHours::find_last_minute(self.preferences, local);
        Some(self.to_moment(last_minute)?.min(planned.at))
    }

    /// When the routine lets go of what it holds back since `from`. `None` if
    /// that is too late: then the reminder comes through.
    fn find_release(
        &self,
        planned: &PlannedReminder,
        span: &TimeSpan,
        from: Timestamp,
    ) -> Option<Timestamp> {
        let release = span.ends.min(add(from, LONGEST_HOLD));
        // Somebody may have chosen another time for it since.
        let is_over = release <= planned.at;
        let is_quiet = QuietHours::contain(self.preferences, self.to_local(release)?.time());
        let is_event = planned.kind == ReminderItemKind::Event;
        let is_too_late = is_event && release >= self.find_latest(planned.key.begins)?;
        (!is_over && !is_quiet && !is_too_late).then_some(release)
    }

    /// The latest useful moment for the reminder of an event.
    fn find_latest(&self, begins: Timestamp) -> Option<Timestamp> {
        let local = self.to_local(begins)?;
        if !QuietHours::contain(self.preferences, local.time()) {
            return Some(begins);
        }
        let last_minute = QuietHours::find_last_minute(self.preferences, local);
        Some(self.to_moment(last_minute)?.min(begins))
    }

    /// Who needs help right now cannot wait for the end of a routine.
    fn find_span(&self, planned: &PlannedReminder, at: Timestamp) -> Option<&TimeSpan> {
        let is_offer = matches!(
            planned.kind,
            ReminderItemKind::Offer | ReminderItemKind::Request
        );
        let mut spans = self.spans.iter().filter(|_| !is_offer);
        spans.find(|span| (span.begins..span.ends).contains(&at))
    }

    fn to_moment(&self, local: DateTime) -> Option<Timestamp> {
        to_timestamp(local.date(), local.time(), &self.local_time.time_zone)
    }

    fn to_local(&self, at: Timestamp) -> Option<DateTime> {
        TimeZoneConversion::to_datetime(at, &self.local_time.time_zone).ok()
    }
}

fn add(at: Timestamp, millis: i64) -> Timestamp {
    Timestamp {
        unix_millis: at.unix_millis.saturating_add(millis),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reminder::{ReminderKey, ReminderSubject, USUAL_PREFERENCES, test_data::*};

    /// A task, or an event half an hour after `at`.
    fn planned(at: Timestamp, kind: ReminderItemKind) -> PlannedReminder {
        let is_event = kind == ReminderItemKind::Event;
        PlannedReminder {
            key: ReminderKey {
                begins: add(at, if is_event { 30 * MINUTE } else { 0 }),
                subject: ReminderSubject::Entry([1; 16]),
            },
            at,
            kind,
            title: None,
            ends: None,
            held_since: None,
        }
    }

    fn today(hour: i8, minute: i8) -> Timestamp {
        moment(TODAY, hour, minute)
    }

    fn span(begins: Timestamp, ends: Timestamp) -> Vec<TimeSpan> {
        vec![TimeSpan { begins, ends }]
    }

    fn postpone(spans: &[TimeSpan], at: Timestamp, kind: ReminderItemKind) -> (Timestamp, bool) {
        let time = ReminderTime {
            preferences: &USUAL_PREFERENCES,
            spans,
            held: &[],
            local_time: &local(TODAY, 6, 0),
        };
        let planned = time.postpone(planned(at, kind)).unwrap();
        (planned.at, planned.held_since.is_some())
    }

    const TASK: ReminderItemKind = ReminderItemKind::Task;
    const EVENT: ReminderItemKind = ReminderItemKind::Event;

    #[test]
    fn quiet_hours_move_a_task_later_and_an_event_earlier() {
        for (at, kind, expected) in [
            (today(20, 59), TASK, today(20, 59)),
            (today(22, 0), TASK, moment(TOMORROW, 7, 0)),
            (today(20, 59), EVENT, today(20, 59)),
            (today(22, 0), EVENT, today(20, 59)),
            (moment(TOMORROW, 5, 30), EVENT, today(20, 59)),
            // It begins when they end.
            (moment(TOMORROW, 6, 30), EVENT, moment(TOMORROW, 7, 0)),
            (moment(TOMORROW, 6, 29), EVENT, today(20, 59)),
        ] {
            assert_eq!(postpone(&[], at, kind), (expected, false));
        }
    }

    #[test]
    fn a_routine_holds_a_task_back_until_it_is_over() {
        let evening = span(today(17, 20), today(20, 0));
        for (at, expected) in [
            (today(17, 19), (today(17, 19), false)),
            (today(17, 20), (today(20, 0), true)),
            (today(19, 59), (today(20, 0), true)),
            (today(20, 0), (today(20, 0), false)),
        ] {
            assert_eq!(postpone(&evening, at, TASK), expected);
        }
        let later = [evening, span(today(20, 30), today(20, 45))].concat();
        let expected = (today(20, 45), true);
        assert_eq!(postpone(&later, today(20, 30), TASK), expected);
    }

    #[test]
    fn a_task_does_not_slip_into_the_quiet_hours() {
        for (ends, expected) in [
            (today(20, 59), (today(20, 59), true)),
            (today(21, 0), (today(19, 0), false)),
        ] {
            let evening = span(today(18, 0), ends);
            assert_eq!(postpone(&evening, today(19, 0), TASK), expected);
        }
    }

    #[test]
    fn an_event_comes_through_if_it_begins_meanwhile() {
        let evening = span(today(17, 20), today(20, 0));
        for (at, expected) in [
            (today(17, 30), (today(17, 30), false)),
            (today(19, 30), (today(19, 30), false)),
            (today(19, 31), (today(20, 0), true)),
        ] {
            assert_eq!(postpone(&evening, at, EVENT), expected);
        }
    }

    #[test]
    fn an_event_in_the_quiet_hours_comes_before_them() {
        // It begins at ten past nine, the last minute is 20:59.
        for (ends, expected) in [
            (today(20, 58), (today(20, 58), true)),
            (today(20, 59), (today(20, 40), false)),
        ] {
            let evening = span(today(18, 0), ends);
            assert_eq!(postpone(&evening, today(20, 40), EVENT), expected);
        }
    }

    #[test]
    fn a_routine_goes_on_after_the_quiet_hours() {
        let morning = span(moment(TOMORROW, 6, 30), moment(TOMORROW, 8, 0));
        let expected = (moment(TOMORROW, 8, 0), true);
        assert_eq!(postpone(&morning, today(23, 0), TASK), expected);
    }

    #[test]
    fn after_four_hours_it_comes_anyway() {
        let long = span(today(10, 0), today(18, 0));
        assert_eq!(postpone(&long, today(11, 0), TASK), (today(15, 0), true));
        assert_eq!(postpone(&long, today(15, 0), TASK), (today(18, 0), true));
    }

    fn catch_up(
        spans: &[TimeSpan],
        at: Timestamp,
        now: &LocalTime,
        kind: ReminderItemKind,
    ) -> Timestamp {
        let time = ReminderTime {
            preferences: &USUAL_PREFERENCES,
            spans,
            held: &[],
            local_time: now,
        };
        time.find_catch_up(&planned(at, kind)).at
    }

    #[test]
    fn what_was_missed_waits_for_a_routine_that_has_begun_since() {
        let evening = span(today(17, 20), today(20, 0));
        let now = local(TODAY, 18, 0);
        for (at, expected) in [
            (today(12, 0), today(20, 0)),
            (today(17, 19), today(20, 0)),
            // It came through already.
            (today(17, 20), today(18, 0)),
        ] {
            assert_eq!(catch_up(&evening, at, &now, TASK), expected);
        }
        // An event that has begun does not wait.
        assert_eq!(catch_up(&evening, today(12, 0), &now, EVENT), now.now);
        let over = local(TODAY, 20, 0);
        assert_eq!(catch_up(&evening, today(12, 0), &over, TASK), over.now);
    }

    #[test]
    fn looking_again_does_not_make_it_wait_longer() {
        let long = span(today(12, 0), today(18, 0));
        for (hour, expected) in [(13, 16), (15, 16), (16, 16), (17, 17)] {
            let now = local(TODAY, hour, 0);
            let expected = today(expected, 0);
            assert_eq!(catch_up(&long, today(9, 0), &now, TASK), expected);
        }
    }

    #[test]
    fn what_was_missed_waits_for_the_end_of_the_quiet_hours() {
        let morning = span(moment(TOMORROW, 6, 30), moment(TOMORROW, 8, 0));
        let night = local(TODAY, 23, 0);
        let at = today(12, 0);
        let seven = moment(TOMORROW, 7, 0);
        assert_eq!(catch_up(&[], at, &night, TASK), seven);
        let eight = moment(TOMORROW, 8, 0);
        assert_eq!(catch_up(&morning, at, &night, TASK), eight);
    }

    /// Of a task that a routine holds back since ten o'clock.
    fn held(at: Timestamp) -> [HeldReminder; 1] {
        [HeldReminder {
            key: planned(at, TASK).key,
            since: Some(today(10, 0)),
            until: today(14, 0),
        }]
    }

    #[test]
    fn another_routine_does_not_make_it_wait_longer() {
        let afternoon = span(today(13, 0), today(17, 0));
        let look = |at, now: &LocalTime| {
            let held = held(at);
            let time = ReminderTime {
                preferences: &USUAL_PREFERENCES,
                spans: &afternoon,
                held: &held,
                local_time: now,
            };
            let planned = planned(at, TASK);
            (
                time.find_catch_up(&planned),
                time.postpone(planned).unwrap(),
            )
        };
        let waits = |at| CatchUp {
            at,
            held_since: Some(today(10, 0)),
        };
        let missed = today(9, 0);
        let now = local(TODAY, 13, 30);
        assert_eq!(look(missed, &now).0, waits(today(14, 0)));
        for (hour, minute) in [(14, 0), (15, 0)] {
            let now = local(TODAY, hour, minute);
            let expected = CatchUp {
                at: now.now,
                held_since: None,
            };
            assert_eq!(look(missed, &now).0, expected);
        }
        // Planned for a time within the routine.
        let postponed = look(today(13, 10), &now).1;
        assert_eq!(postponed.at, today(14, 0));
        assert_eq!(postponed.held_since, Some(today(10, 0)));
        // Somebody chose a later time for it.
        for at in [today(14, 0), today(15, 0)] {
            let postponed = look(at, &now).1;
            assert_eq!((postponed.at, postponed.held_since), (at, None));
        }
    }
}
