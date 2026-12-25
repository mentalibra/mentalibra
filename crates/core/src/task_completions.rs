//! Doing occurrences of a task and undoing it.

use crate::{
    completion_factory::CompletionFactory,
    completion_rules::{CompletionRules, OccurrenceState},
    household::{DeviceId, MemberId},
    local_time::LocalTime,
    task::Task,
    task_draft::TaskEntry,
    task_occurrences::TaskOccurrences,
    task_update::TaskUpdate,
    time_zone_conversion::TimeZoneConversion,
};

/// Completes and reopens single occurrences.
#[derive(Debug)]
pub struct TaskCompletions;

impl TaskCompletions {
    /// The task with this occurrence done. `None` if it never comes to it,
    /// because the page is out of date.
    ///
    /// An occurrence that is known to be done stays as it is: a second tap
    /// days later must not move the next date.
    pub fn complete(
        entry: TaskEntry,
        number: u32,
        local_time: &LocalTime,
        completed_by: MemberId,
        device_id: DeviceId,
    ) -> Option<Task> {
        let occurrence = TaskOccurrences::find(entry, local_time);
        let state = CompletionRules::find_state(&occurrence, number);
        let task = occurrence.entry.task;
        match state {
            OccurrenceState::Unknown => None,
            OccurrenceState::Done => Some(task),
            OccurrenceState::Open => {
                let time = task.due.as_ref().and_then(|due| due.time.as_ref());
                let day_there = time.and_then(|time| {
                    TimeZoneConversion::to_date(local_time.now, &time.time_zone).ok()
                });
                let completion = CompletionFactory::create(
                    number,
                    local_time,
                    day_there,
                    completed_by,
                    device_id,
                );
                Some(TaskUpdate::complete(task, completion))
            }
        }
    }

    /// The task with this occurrence open again. `None` if it is not the last
    /// one that was done.
    pub fn reopen(entry: TaskEntry, number: u32, local_time: &LocalTime) -> Option<Task> {
        let occurrence = TaskOccurrences::find(entry, local_time);
        let last = occurrence.completions.last()?;
        let may_reopen = occurrence.can_reopen && last.number == number;
        may_reopen.then(|| TaskUpdate::reopen(occurrence.entry.task, number))
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use automerge::AutoCommit;
    use jiff::civil::{Date, date, time};

    use super::*;
    use crate::{
        household::{AreaDocument, AreaId, Timestamp},
        task::{
            Completion, DueTime, Recurrence, Rhythm, TaskDue,
            test_data::{completion, once},
        },
        task_document_mapper::TaskDocumentMapper,
        task_draft::test_data::task_entry,
        task_occurrence::TaskOccurrence,
        visibility::Visibility,
    };

    const ALEX: MemberId = MemberId::from_bytes([1; 16]);
    const PHONE: DeviceId = DeviceId::from_bytes([2; 16]);
    const LAPTOP: DeviceId = DeviceId::from_bytes([3; 16]);
    const BERLIN: &str = "Europe/Berlin";

    fn clock(utc: &str, time_zone: &str) -> LocalTime {
        let now: jiff::Timestamp = utc.parse().unwrap();
        let now = Timestamp {
            unix_millis: now.as_millisecond(),
        };
        LocalTime {
            now,
            today: TimeZoneConversion::to_date(now, time_zone).unwrap(),
            time_zone: time_zone.into(),
        }
    }

    /// Noon in Berlin.
    fn noon(day: Date) -> LocalTime {
        clock(&format!("{day}T11:00Z"), BERLIN)
    }

    fn rhythm(start: Date, rhythm: Rhythm) -> TaskDue {
        TaskDue {
            recurrence: Some(Recurrence {
                start,
                every: NonZeroU16::MIN,
                rhythm,
            }),
            ..once(start)
        }
    }

    fn with(due: Option<TaskDue>) -> TaskEntry {
        let mut entry = task_entry(1, Visibility::Shared);
        entry.task.due = due;
        entry
    }

    fn find(entry: &TaskEntry) -> TaskOccurrence {
        TaskOccurrences::find(entry.clone(), &noon(date(2026, 12, 25)))
    }

    /// Number and date of the open occurrence, `None` if all is done.
    fn open(entry: &TaskEntry) -> Option<(u32, Option<Date>)> {
        let found = find(entry);
        (!found.is_done).then_some((found.number, found.due.map(|due| due.date)))
    }

    fn change(entry: &TaskEntry, change: impl FnOnce(TaskEntry) -> Option<Task>) -> TaskEntry {
        TaskEntry {
            task: change(entry.clone()).unwrap(),
            ..entry.clone()
        }
    }

    fn done(entry: &TaskEntry, number: u32, at: &LocalTime, device: DeviceId) -> TaskEntry {
        change(entry, |entry| {
            TaskCompletions::complete(entry, number, at, ALEX, device)
        })
    }

    fn reopened(entry: &TaskEntry, number: u32) -> TaskEntry {
        let now = noon(date(2026, 12, 25));
        change(entry, |entry| TaskCompletions::reopen(entry, number, &now))
    }

    /// What two devices show that begin with the same task, change it at the
    /// same time and then sync, in either direction.
    fn synced(before: &TaskEntry, mine: &TaskEntry, theirs: &TaskEntry) -> TaskEntry {
        let write = TaskDocumentMapper::write;
        let area = AreaDocument {
            area_id: AreaId::from_bytes([1; 16]),
            document: AutoCommit::new(),
        };
        let mut area = write(area, &before.task);
        let fork = |area: &mut AreaDocument| AreaDocument {
            area_id: area.area_id,
            document: area.document.fork(),
        };
        let mut other = write(fork(&mut area), &theirs.task);
        let mut mine = write(area, &mine.task);
        let mut turned = fork(&mut other);
        turned.document.merge(&mut mine.document).unwrap();
        mine.document.merge(&mut other.document).unwrap();
        let read = |area| TaskDocumentMapper::list(area, Visibility::Shared).remove(0);
        assert_eq!(read(&mine), read(&turned));
        read(&mine)
    }

    const DAY: Date = date(2026, 12, 22);

    fn daily() -> TaskEntry {
        with(Some(rhythm(DAY, Rhythm::Days)))
    }

    #[test]
    fn a_task_without_a_rhythm_is_done_once_and_can_be_reopened() {
        for due in [None, Some(once(DAY))] {
            let entry = with(due);
            assert!(!find(&entry).can_reopen);
            let finished = done(&entry, 1, &noon(DAY), PHONE);
            assert_eq!(open(&finished), None);
            let found = find(&finished);
            assert!(found.can_reopen);
            assert_eq!(found.completions.len(), 1);
            assert_eq!(found.completions[0].completed_by, ALEX);
            assert_eq!(reopened(&finished, 1), entry);
        }
    }

    #[test]
    fn after_a_recurring_task_comes_exactly_one_next() {
        let entry = done(&daily(), 1, &noon(DAY), PHONE);
        assert_eq!(open(&entry), Some((2, Some(date(2026, 12, 23)))));
        // Three weeks of nothing are one open task, not many.
        let entry = done(&entry, 2, &noon(date(2027, 1, 13)), PHONE);
        assert_eq!(open(&entry), Some((3, Some(date(2027, 1, 14)))));
        assert_eq!(find(&entry).completions.len(), 2);
        // Undoing makes the next one disappear. Older ones are history.
        let entry = reopened(&entry, 2);
        assert_eq!(open(&entry), Some((2, Some(date(2026, 12, 23)))));
    }

    #[test]
    fn a_second_tap_changes_nothing_and_an_unknown_one_is_refused() {
        let entry = done(&daily(), 1, &noon(DAY), PHONE);
        let days_later = noon(date(2026, 12, 30));
        assert_eq!(done(&entry, 1, &days_later, PHONE), entry);
        let once = done(&with(None), 1, &noon(DAY), PHONE);
        assert_eq!(done(&once, 1, &days_later, LAPTOP), once);
        for number in [0, 3, u32::MAX] {
            let complete =
                |number| TaskCompletions::complete(entry.clone(), number, &days_later, ALEX, PHONE);
            // Zero comes before everything that was done.
            assert_eq!(complete(number).is_some(), number == 0);
        }
        for number in [0, 2, 3] {
            assert_eq!(
                TaskCompletions::reopen(entry.clone(), number, &days_later),
                None
            );
        }
        assert_eq!(TaskCompletions::reopen(daily(), 1, &days_later), None);
    }

    #[test]
    fn done_by_two_around_midnight_gives_one_next_after_the_later_day() {
        let before = daily();
        let late = done(&before, 1, &clock("2026-12-22T22:59Z", BERLIN), PHONE);
        let later = done(&before, 1, &clock("2026-12-22T23:01Z", BERLIN), LAPTOP);
        for (mine, theirs) in [(&late, &later), (&later, &late)] {
            let both = synced(&before, mine, theirs);
            assert_eq!(open(&both), Some((2, Some(date(2026, 12, 24)))));
            // Reopening here takes both away.
            assert_eq!(open(&reopened(&both, 1)), Some((1, Some(DAY))));
        }
    }

    #[test]
    fn undone_while_somebody_else_does_it_stays_done() {
        let before = done(&daily(), 1, &noon(DAY), PHONE);
        let undone = reopened(&before, 1);
        // The other device did not know yet that it was done.
        let mut theirs = before.clone();
        theirs.task.completions.push(Completion {
            device_id: LAPTOP,
            ..before.task.completions[0]
        });
        let both = synced(&before, &undone, &theirs);
        assert_eq!(open(&both), Some((2, Some(date(2026, 12, 23)))));
        let of_laptop = |done: &Completion| done.device_id == LAPTOP;
        assert!(find(&both).completions.iter().all(of_laptop));
    }

    #[test]
    fn done_while_the_rhythm_changes_goes_on_with_the_new_rhythm() {
        let before = daily();
        let finished = done(&before, 1, &noon(DAY), PHONE);
        let monthly = with(Some(rhythm(DAY, Rhythm::Months)));
        let both = synced(&before, &finished, &monthly);
        assert_eq!(open(&both), Some((2, Some(date(2027, 1, 22)))));
    }

    #[test]
    fn done_while_it_was_moved_goes_on_after_both_days() {
        let start = date(2027, 1, 31);
        let before = with(Some(rhythm(start, Rhythm::Months)));
        for (moved_to, next) in [
            (date(2027, 1, 28), date(2027, 2, 28)),
            (date(2027, 3, 1), date(2027, 3, 31)),
        ] {
            let finished = done(&before, 1, &noon(date(2027, 1, 28)), PHONE);
            let mut moved = before.clone();
            moved.task.due.as_mut().unwrap().date = moved_to;
            let both = synced(&before, &finished, &moved);
            assert_eq!(open(&both), Some((2, Some(next))));
        }
    }

    #[test]
    fn once_the_following_one_was_moved_the_last_cannot_be_undone() {
        let mut entry = done(&daily(), 1, &noon(DAY), PHONE);
        let due = entry.task.due.as_mut().unwrap();
        due.number = 2;
        due.date = date(2026, 12, 28);
        due.rhythm_date = date(2026, 12, 23);
        assert_eq!(open(&entry), Some((2, Some(date(2026, 12, 28)))));
        assert!(!find(&entry).can_reopen);
        assert_eq!(find(&entry).completions.len(), 1);
        let entry = done(&entry, 2, &noon(date(2026, 12, 24)), PHONE);
        assert_eq!(open(&entry), Some((3, Some(date(2026, 12, 29)))));
        assert!(find(&entry).can_reopen);
    }

    #[test]
    fn on_a_journey_the_day_of_the_task_counts() {
        let berlin = |hour| DueTime {
            time: time(hour, 0, 0, 0),
            time_zone: "America/Los_Angeles".into(),
        };
        let mut due = rhythm(DAY, Rhythm::Days);
        due.time = Some(berlin(20));
        let entry = with(Some(due));
        // In Los Angeles it is still the 22nd, in Berlin already the 23rd.
        let there = clock("2026-12-23T05:00Z", BERLIN);
        assert_eq!(there.today, date(2026, 12, 23));
        let entry = done(&entry, 1, &there, PHONE);
        assert_eq!(entry.task.completions[0].on, DAY);
        let next = TaskOccurrences::find(entry.clone(), &clock("2026-12-23T05:00Z", BERLIN));
        // The 23rd at 20:00 there is the 24th at 05:00 in Berlin.
        assert_eq!(next.due.unwrap().date, date(2026, 12, 24));
        assert_eq!(next.due.unwrap().time, Some(time(5, 0, 0, 0)));
        // An unknown time zone counts like the one of the device.
        let mut unknown = daily();
        unknown.task.due.as_mut().unwrap().time = Some(DueTime {
            time_zone: "Europe/Entenhausen".into(),
            ..berlin(20)
        });
        let unknown = done(&unknown, 1, &there, PHONE);
        assert_eq!(unknown.task.completions[0].on, date(2026, 12, 23));
    }

    #[test]
    fn invented_completions_of_another_device_do_no_lasting_harm() {
        let mut entry = daily();
        // Occurrences yet to come do not count.
        entry.task.completions = vec![completion(5, DAY), completion(u32::MAX, date(2026, 12, 23))];
        assert_eq!(open(&entry), Some((1, Some(DAY))));
        assert_eq!(find(&entry).completions, []);
        assert!(!find(&entry).can_reopen);
        // A day at the end of the calendar ends the series until it is undone.
        entry.task.completions = vec![completion(1, Date::MAX)];
        assert_eq!(open(&entry), None);
        assert_eq!(open(&reopened(&entry, 1)), Some((1, Some(DAY))));
        // The last number there is.
        let due = entry.task.due.as_mut().unwrap();
        due.number = u32::MAX;
        entry.task.completions = vec![completion(u32::MAX, DAY)];
        assert_eq!(open(&entry), None);
        assert_eq!(find(&entry).completions.len(), 1);
    }

    #[test]
    fn a_task_whose_date_cannot_be_read_cannot_be_done() {
        let mut entry = with(None);
        entry.has_unreadable_due = true;
        entry.task.completions = vec![completion(1, DAY)];
        assert_eq!(open(&entry), Some((1, None)));
        assert_eq!(find(&entry).completions, []);
        let now = noon(DAY);
        assert_eq!(
            TaskCompletions::complete(entry.clone(), 1, &now, ALEX, PHONE),
            None
        );
        assert_eq!(TaskCompletions::reopen(entry, 1, &now), None);
    }
}
