//! Doing occurrences of a task and undoing it.

use jiff::civil::Date;

use crate::{
    completion_factory::CompletionFactory,
    completion_rules::{CompletionRules, OccurrenceState},
    household::{DeviceId, MemberId},
    local_time::LocalTime,
    next_steps::NextSteps,
    question::Answer,
    task::{Completion, Task},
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
    ///
    /// A question has to be answered instead.
    pub fn complete(
        entry: TaskEntry,
        number: u32,
        local_time: &LocalTime,
        completed_by: MemberId,
        device_id: DeviceId,
    ) -> Option<Task> {
        let occurrence = TaskOccurrences::find(entry, local_time);
        let state = CompletionRules::find_state(&occurrence, number);
        let TaskEntry {
            task,
            has_unreadable_question,
            ..
        } = occurrence.entry;
        let is_question = has_unreadable_question || task.question.is_some();
        let by = (completed_by, device_id);
        match state {
            OccurrenceState::Unknown => None,
            OccurrenceState::Done => Some(task),
            OccurrenceState::Open if is_question => None,
            OccurrenceState::Open => {
                let next_steps = task.next_steps.clone();
                let done = create(&task, occurrence.date, number, local_time, by);
                let completion = Completion { next_steps, ..done };
                Some(TaskUpdate::complete(task, completion))
            }
        }
    }

    /// The task with this answer to its question. `None` if the occurrence is
    /// not open any more. Whoever calls this has checked the answer.
    pub fn answer(
        entry: TaskEntry,
        number: u32,
        answer: &Answer,
        local_time: &LocalTime,
        completed_by: MemberId,
        device_id: DeviceId,
    ) -> Option<Task> {
        let occurrence = TaskOccurrences::find(entry, local_time);
        let state = CompletionRules::find_state(&occurrence, number);
        let task = occurrence.entry.task;
        let question = task.question.as_ref()?;
        let next_steps = NextSteps::choose(question, answer);
        let by = (completed_by, device_id);
        let completion = Completion {
            answer: Some(answer.clone()),
            next_steps,
            ..create(&task, occurrence.date, number, local_time, by)
        };
        (state == OccurrenceState::Open).then(|| TaskUpdate::complete(task, completion))
    }

    /// The task with this occurrence open again. What another device
    /// does at the same time stays done. `None` if it is not the last one that
    /// was done.
    pub fn reopen(entry: TaskEntry, number: u32, local_time: &LocalTime) -> Option<Task> {
        let occurrence = TaskOccurrences::find(entry, local_time);
        let last = occurrence.completions.last()?;
        let may_reopen = occurrence.can_reopen && last.number == number;
        may_reopen.then(|| TaskUpdate::reopen(occurrence.entry.task, number))
    }
}

/// The day is that of the place the task is due at, if it is due at a time.
fn create(
    task: &Task,
    due: Option<Date>,
    number: u32,
    local_time: &LocalTime,
    (completed_by, device_id): (MemberId, DeviceId),
) -> Completion {
    let time = task.due.as_ref().and_then(|due| due.time.as_ref());
    let day_there =
        time.and_then(|time| TimeZoneConversion::to_date(local_time.now, &time.time_zone).ok());
    CompletionFactory::create(number, due, local_time, day_there, completed_by, device_id)
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use automerge::AutoCommit;
    use jiff::civil::{Date, date, time};

    use super::*;
    use crate::{
        household::{AreaDocument, AreaId, Timestamp},
        next_step::{NextStep, test_data::template},
        question::test_data::sold,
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
        synced_after(before, &[mine], theirs)
    }

    /// The same if this device changes the task several times before.
    fn synced_after(before: &TaskEntry, mine: &[&TaskEntry], theirs: &TaskEntry) -> TaskEntry {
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
        let mut mine = mine.iter().fold(area, |area, mine| write(area, &mine.task));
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
            assert_eq!(complete(number), None);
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
        let before = daily();
        let finished = done(&before, 1, &noon(DAY), PHONE);
        let undone = reopened(&finished, 1);
        // The other device did not know yet that it was done.
        let theirs = done(&before, 1, &noon(DAY), LAPTOP);
        let both = synced_after(&before, &[&finished, &undone], &theirs);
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
    fn an_end_can_be_undone_even_if_the_following_one_was_moved() {
        for (step, can_reopen) in [
            (NextStep::EndSeries, true),
            (NextStep::EndGroup, true),
            (NextStep::CreateTask(template(1, "Extend", 5)), false),
        ] {
            let mut entry = daily();
            entry.task.next_steps = vec![step];
            let ended = done(&entry, 1, &noon(DAY), PHONE);
            let mut moved = done(&entry, 1, &noon(DAY), LAPTOP);
            let due = moved.task.due.as_mut().unwrap();
            (due.number, due.date) = (2, date(2026, 12, 28));
            let both = synced(&entry, &ended, &moved);
            let both = NextSteps::mark_ends(vec![both]).remove(0);
            assert_eq!(
                (both.is_ended, find(&both).can_reopen),
                (can_reopen, can_reopen)
            );
            let undone = TaskCompletions::reopen(both, 1, &noon(DAY));
            let undone = undone.map(|task| TaskEntry { task, ..entry });
            let expected = can_reopen.then_some((2, Some(date(2026, 12, 28))));
            assert_eq!(undone.and_then(|entry| open(&entry)), expected);
        }
    }

    #[test]
    fn a_group_ended_elsewhere_does_not_make_this_one_undone() {
        let mut entry = done(&daily(), 1, &noon(DAY), PHONE);
        entry.task.due.as_mut().unwrap().number = 2;
        entry.is_ended = true;
        assert!(!find(&entry).can_reopen);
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
    fn who_got_further_counts_and_no_day_is_left_out() {
        let before = daily();
        let (monday, tuesday) = (noon(DAY), noon(date(2026, 12, 23)));
        let further = done(&done(&before, 1, &monday, PHONE), 2, &tuesday, PHONE);
        // Without a connection, the other one still sees the first.
        let behind = done(&before, 1, &tuesday, LAPTOP);
        let both = synced(&before, &further, &behind);
        // The 23rd was done, the 24th was not.
        assert_eq!(open(&both), Some((3, Some(date(2026, 12, 24)))));
        assert_eq!(
            open(&reopened(&both, 2)),
            Some((2, Some(date(2026, 12, 24))))
        );
        // Doing the first late still counts for that day.
        let late = done(&before, 1, &noon(date(2026, 12, 24)), LAPTOP);
        let both = synced(&before, &further, &late);
        assert_eq!(open(&both), Some((3, Some(date(2026, 12, 25)))));
    }

    #[test]
    fn who_got_further_goes_on_after_the_day_the_first_was_moved_to() {
        let before = daily();
        let further = done(&before, 1, &noon(DAY), PHONE);
        let further = done(&further, 2, &noon(date(2026, 12, 23)), PHONE);
        let mut moved = before.clone();
        moved.task.due.as_mut().unwrap().date = date(2026, 12, 28);
        let both = synced(&before, &further, &moved);
        assert_eq!(open(&both), Some((3, Some(date(2026, 12, 29)))));
    }

    #[test]
    fn the_next_one_is_at_the_same_time_there_after_the_clocks_change() {
        let mut due = rhythm(date(2027, 3, 27), Rhythm::Days);
        due.time = Some(DueTime {
            time: time(8, 0, 0, 0),
            time_zone: BERLIN.into(),
        });
        // Lagos has no summer time.
        let here = clock("2027-03-27T07:00Z", "Africa/Lagos");
        let before = with(Some(due));
        for (entry, day, hour) in [
            (before.clone(), 27, 8),
            (done(&before, 1, &here, PHONE), 28, 7),
        ] {
            let due = TaskOccurrences::find(entry, &here).due.unwrap();
            assert_eq!(due.date, date(2027, 3, day));
            assert_eq!(due.time, Some(time(hour, 0, 0, 0)));
        }
    }

    #[test]
    fn done_after_an_undone_one_stays_done() {
        let before = done(&daily(), 1, &noon(DAY), PHONE);
        let undone = reopened(&before, 1);
        let further = done(&before, 2, &noon(date(2026, 12, 23)), LAPTOP);
        let both = synced(&before, &undone, &further);
        assert_eq!(open(&both), Some((3, Some(date(2026, 12, 24)))));
        assert_eq!(find(&both).completions.len(), 1);
        // Undoing that one as well goes back to the first.
        assert_eq!(open(&reopened(&both, 2)), Some((1, Some(DAY))));
    }

    #[test]
    fn invented_completions_of_another_device_can_be_undone() {
        // A gap, the last number there is and the end of the calendar.
        let far_ahead = Completion {
            due: Some(Date::MAX),
            ..completion(5, DAY)
        };
        for (invented, next) in [
            (completion(5, DAY), Some((6, Some(date(2026, 12, 23))))),
            (completion(u32::MAX, DAY), None),
            (completion(1, Date::MAX), None),
            (far_ahead, None),
        ] {
            let mut entry = daily();
            let number = invented.number;
            entry.task.completions = vec![invented];
            assert_eq!(open(&entry), next);
            assert!(find(&entry).can_reopen);
            assert_eq!(reopened(&entry, number), daily());
        }
        // Nothing comes before the first.
        for before in [daily(), with(None)] {
            let mut entry = before.clone();
            entry.task.completions = vec![completion(0, DAY)];
            assert_eq!(open(&entry), open(&before));
        }
    }

    #[test]
    fn a_question_is_answered_and_not_ticked_off() {
        let mut entry = with(None);
        entry.task.question = Some(sold());
        let today = noon(DAY);
        let complete =
            |entry: &TaskEntry| TaskCompletions::complete(entry.clone(), 1, &today, ALEX, PHONE);
        let answer = |entry: &TaskEntry, number| {
            let entry = entry.clone();
            TaskCompletions::answer(entry, number, &Answer::Yes, &today, ALEX, PHONE)
        };
        assert_eq!(complete(&entry), None);
        let answered = answer(&entry, 1).unwrap();
        assert_eq!(answered.completions[0].answer, Some(Answer::Yes));
        assert_eq!(answered.completions[0].next_steps, [NextStep::EndGroup]);
        assert_eq!(answer(&entry, 2), None);
        let mut done = entry.clone();
        done.task = answered.clone();
        assert_eq!(answer(&done, 1), None);
        assert_eq!(complete(&done), Some(answered));
        assert_eq!(answer(&with(None), 1), None);
        let mut unreadable = with(None);
        unreadable.has_unreadable_question = true;
        assert_eq!(complete(&unreadable), None);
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
