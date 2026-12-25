//! What the task page shows.

use std::{cmp::Reverse, collections::BTreeMap};

use jiff::{
    ToSpan,
    civil::{Date, Weekday},
};
use mentalibra_core::{
    household::MemberId,
    local_time::LocalTime,
    task_occurrence::{LocalDue, TaskOccurrence},
    visibility::Visibility,
};

use crate::dialog::{
    CompletionSummary, DueInput, PersonName, TaskFilter, TaskGroup, TaskInput, TaskRow,
};

/// How many days "done" goes back. Older ones stay stored.
const DONE_DAYS: i64 = 30;

/// Selects, groups and sorts tasks.
#[derive(Debug)]
pub struct TaskOverview;

impl TaskOverview {
    /// The tasks that match the filter: by group, then by when they are due,
    /// then by when they were created. Trash and what was done begin with the
    /// latest one.
    pub fn build(
        filter: TaskFilter,
        mut occurrences: Vec<TaskOccurrence>,
        persons: &[PersonName],
        local_time: &LocalTime,
    ) -> Vec<TaskRow> {
        let own = persons.iter().find(|person| person.is_me);
        let own = own.map(|person| person.person_id.as_str());
        let names: Names<'_> = persons
            .iter()
            .map(|person| (person.person_id.as_str(), person))
            .collect();
        occurrences.retain(|occurrence| matches(filter, occurrence, own));
        if filter == TaskFilter::Done {
            return list_done(&occurrences, &names, local_time);
        }
        occurrences.sort_by_key(|TaskOccurrence { entry, due, .. }| {
            let created = (entry.task.created_at, entry.task.task_id);
            // Only tasks in the trash have been trashed.
            (Reverse(entry.task.trashed_at), due.is_none(), *due, created)
        });
        occurrences
            .iter()
            .map(|occurrence| create_row(occurrence, &names, local_time.today))
            .collect()
    }
}

type Names<'a> = BTreeMap<&'a str, &'a PersonName>;

/// One row for each occurrence that was done in the last days.
fn list_done(
    occurrences: &[TaskOccurrence],
    names: &Names<'_>,
    local_time: &LocalTime,
) -> Vec<TaskRow> {
    let since = local_time.today.saturating_sub(DONE_DAYS.days());
    let mut rows: Vec<_> = occurrences
        .iter()
        .flat_map(|occurrence| {
            let last = occurrence.completions.last().map(|last| last.number);
            let completions = occurrence.completions.iter();
            completions.map(move |done| (occurrence, done, last == Some(done.number)))
        })
        .filter(|(occurrence, done, is_last)| {
            // A date far ahead, from a wrong clock for example, moves the
            // task there or ends it for good. It stays in the list, so that
            // it can be undone.
            let has_ended = *is_last && occurrence.is_done && is_recurring(occurrence);
            has_ended || Some(done.on).max(done.due) >= Some(since)
        })
        .map(|(occurrence, done, is_last)| {
            let completed_by = find_person(names, done.completed_by);
            let row = TaskRow {
                number: done.number,
                date: None,
                time: None,
                completion: Some(CompletionSummary {
                    on: done.on,
                    completed_by: completed_by.map(|person| person.name.clone()),
                    can_reopen: is_last && occurrence.can_reopen,
                }),
                ..create_row(occurrence, names, local_time.today)
            };
            (done.at, row)
        })
        .collect();
    rows.sort_by_key(|(at, _)| Reverse(*at));
    rows.into_iter().map(|(_, row)| row).collect()
}

fn is_recurring(occurrence: &TaskOccurrence) -> bool {
    let due = occurrence.entry.task.due.as_ref();
    due.is_some_and(|due| due.recurrence.is_some())
}

fn find_person<'a>(names: &Names<'a>, id: MemberId) -> Option<&'a PersonName> {
    names.get(id.to_string().as_str()).copied()
}

fn matches(filter: TaskFilter, occurrence: &TaskOccurrence, own: Option<&str>) -> bool {
    let entry = &occurrence.entry;
    if entry.task.trashed_at.is_some() != (filter == TaskFilter::Trash) {
        return false;
    }
    match filter {
        TaskFilter::Mine | TaskFilter::All | TaskFilter::Private if occurrence.is_done => false,
        TaskFilter::Mine => {
            let assignee = occurrence.assignee.map(|assignee| assignee.to_string());
            assignee.is_some() && assignee.as_deref() == own
        }
        TaskFilter::All | TaskFilter::Done | TaskFilter::Trash => true,
        TaskFilter::Private => entry.visibility == Visibility::Private,
    }
}

/// Nobody is named who does not belong to the household any more.
fn create_row(occurrence: &TaskOccurrence, names: &Names<'_>, today: Date) -> TaskRow {
    let TaskOccurrence { entry, due, .. } = occurrence;
    let task = &entry.task;
    let recurrence = task.due.as_ref().and_then(|due| due.recurrence.as_ref());
    let assignee = occurrence.assignee.and_then(|id| find_person(names, id));
    let persons = task.person_ids.iter();
    TaskRow {
        task_id: task.task_id.to_string(),
        number: occurrence.number,
        title: task.title.clone(),
        is_private: entry.visibility == Visibility::Private,
        group: choose_group(due.map(|due| due.date), today),
        date: due.map(|due| due.date),
        time: due.and_then(|due| due.time),
        assignee: occurrence.assignee.map(|assignee| assignee.to_string()),
        draft: TaskInput {
            title: task.title.clone(),
            visibility: entry.visibility,
            // For good, not only this time.
            assignee: task.assignee.map(|assignee| assignee.to_string()),
            person_ids: task.person_ids.iter().map(ToString::to_string).collect(),
            due: due.map(|LocalDue { date, time }| DueInput {
                date,
                time,
                rhythm: recurrence.map(Into::into),
            }),
        },
        is_substituted: occurrence.is_substituted,
        is_recurring: is_recurring(occurrence),
        assignee_name: assignee
            .filter(|person| person.is_member)
            .map(|person| person.name.clone()),
        person_names: persons
            .filter_map(|&id| find_person(names, id))
            .map(|person| person.name.clone())
            .collect(),
        has_unreadable_due: entry.has_unreadable_due,
        completion: None,
    }
}

/// A week ends on Sunday.
fn choose_group(date: Option<Date>, today: Date) -> TaskGroup {
    let Some(date) = date else {
        return TaskGroup::WithoutDate;
    };
    let days_left_in_week = Weekday::Sunday.since(today.weekday());
    let days_ahead = (date - today).get_days();
    match days_ahead {
        ..=-1 => TaskGroup::StillOpen,
        0 => TaskGroup::Today,
        days if days <= i32::from(days_left_in_week) => TaskGroup::ThisWeek,
        _ => TaskGroup::Later,
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, num::NonZeroU16};

    use jiff::civil::{date, time};
    use mentalibra_core::{
        household::{DeviceId, TaskId, Timestamp},
        task::{Completion, Recurrence, Rhythm, Task, TaskDue},
        task_draft::TaskEntry,
    };

    use super::*;

    const ALEX: MemberId = MemberId::from_bytes([1; 16]);
    const ROBIN: MemberId = MemberId::from_bytes([2; 16]);
    const MIA: MemberId = MemberId::from_bytes([3; 16]);
    const GONE: MemberId = MemberId::from_bytes([4; 16]);

    fn persons() -> Vec<PersonName> {
        [("Alex", ALEX), ("Robin", ROBIN), ("Mia", MIA)]
            .map(|(name, id)| PersonName {
                person_id: id.to_string(),
                name: name.into(),
                is_member: id != MIA,
                is_me: id == ALEX,
            })
            .to_vec()
    }

    fn task(title: &str, visibility: Visibility, assignee: Option<MemberId>) -> TaskOccurrence {
        TaskOccurrence {
            entry: TaskEntry {
                task: Task {
                    task_id: TaskId::from_bytes([title.as_bytes()[0]; 16]),
                    title: title.into(),
                    assignee,
                    person_ids: BTreeSet::new(),
                    due: None,
                    completions: Vec::new(),
                    created_at: Timestamp { unix_millis: 1 },
                    trashed_at: None,
                    substitute: None,
                    open_number: None,
                },
                visibility,
                has_unreadable_due: false,
            },
            number: 1,
            due: None,
            assignee,
            is_substituted: false,
            is_done: false,
            date: None,
            completions: Vec::new(),
            can_reopen: false,
        }
    }

    fn due(title: &str, date: Date, hour: Option<i8>) -> TaskOccurrence {
        TaskOccurrence {
            due: Some(LocalDue {
                date,
                time: hour.map(|hour| time(hour, 0, 0, 0)),
            }),
            ..task(title, Visibility::Shared, None)
        }
    }

    fn build(filter: TaskFilter, tasks: Vec<TaskOccurrence>, today: Date) -> Vec<TaskRow> {
        let local_time = LocalTime {
            now: Timestamp { unix_millis: 0 },
            today,
            time_zone: "UTC".into(),
        };
        TaskOverview::build(filter, tasks, &persons(), &local_time)
    }

    /// Wednesday.
    const TODAY: Date = date(2026, 12, 23);

    fn titles(rows: &[TaskRow]) -> Vec<&str> {
        rows.iter().map(|row| row.title.as_str()).collect()
    }

    #[test]
    fn each_filter_shows_its_tasks() {
        let tasks = || {
            vec![
                task("a mine", Visibility::Shared, Some(ALEX)),
                task("b Robin's", Visibility::Shared, Some(ROBIN)),
                task("c open", Visibility::Shared, None),
                task("d private", Visibility::Private, Some(ALEX)),
            ]
        };
        for (filter, expected) in [
            (TaskFilter::Mine, vec!["a mine", "d private"]),
            (
                TaskFilter::All,
                vec!["a mine", "b Robin's", "c open", "d private"],
            ),
            (TaskFilter::Private, vec!["d private"]),
        ] {
            let rows = build(filter, tasks(), TODAY);
            assert_eq!(titles(&rows), expected, "{filter:?}");
        }
    }

    #[test]
    fn deleted_tasks_are_only_in_the_trash_the_latest_first() {
        let tasks = || {
            let mut tasks = vec![
                task("a first", Visibility::Shared, Some(ALEX)),
                task("b last", Visibility::Private, Some(ALEX)),
                task("c there", Visibility::Private, Some(ALEX)),
            ];
            for (task, unix_millis) in tasks.iter_mut().zip([1, 2]) {
                task.entry.task.trashed_at = Some(Timestamp { unix_millis });
            }
            tasks
        };
        let rows = build(TaskFilter::Trash, tasks(), TODAY);
        assert_eq!(titles(&rows), ["b last", "a first"]);
        for filter in [TaskFilter::Mine, TaskFilter::All, TaskFilter::Private] {
            assert_eq!(titles(&build(filter, tasks(), TODAY)), ["c there"]);
        }
    }

    #[test]
    fn done_shows_each_occurrence_of_the_last_30_days_the_latest_first() {
        let done = |number, on, at, completed_by| Completion {
            number,
            device_id: DeviceId::from_bytes([1; 16]),
            due: None,
            at: Timestamp { unix_millis: at },
            on,
            completed_by,
        };
        let (last_day, day_before) = (date(2026, 11, 23), date(2026, 11, 22));
        let recurring = TaskOccurrence {
            number: 4,
            completions: vec![
                done(1, day_before, 1, ALEX),
                done(2, last_day, 2, GONE),
                done(3, TODAY, 4, ROBIN),
            ],
            can_reopen: true,
            ..due("a recurring", TODAY, Some(9))
        };
        let once = TaskOccurrence {
            is_done: true,
            completions: vec![Completion {
                due: Some(TODAY),
                ..done(1, day_before, 3, ALEX)
            }],
            ..task("b once", Visibility::Private, Some(ALEX))
        };
        let mut trashed = once.clone();
        trashed.entry.task.trashed_at = Some(Timestamp { unix_millis: 1 });
        let tasks = vec![recurring, once, trashed];
        let local_time = LocalTime {
            now: Timestamp { unix_millis: 0 },
            today: TODAY,
            time_zone: "UTC".into(),
        };
        let build = |filter| TaskOverview::build(filter, tasks.clone(), &persons(), &local_time);

        let rows = build(TaskFilter::Done);
        // The time is the one of the next occurrence.
        assert!(rows.iter().all(|row| row.time.is_none()));
        let rows: Vec<_> = rows
            .into_iter()
            .map(|row| (row.title, row.number, row.date, row.completion.unwrap()))
            .collect();
        let summary = |on, by: Option<&str>, can_reopen| CompletionSummary {
            on,
            completed_by: by.map(Into::into),
            can_reopen,
        };
        assert_eq!(
            rows,
            [
                (
                    "a recurring".into(),
                    3,
                    None,
                    summary(TODAY, Some("Robin"), true)
                ),
                (
                    "b once".into(),
                    1,
                    None,
                    summary(day_before, Some("Alex"), false)
                ),
                (
                    "a recurring".into(),
                    2,
                    None,
                    summary(last_day, None, false)
                ),
            ]
        );
        // The next occurrence is open, the task done once is not.
        let open = build(TaskFilter::All);
        assert_eq!(titles(&open), ["a recurring"]);
        assert_eq!((open[0].number, open[0].completion.as_ref()), (4, None));
        assert_eq!(build(TaskFilter::Mine), []);
        assert_eq!(build(TaskFilter::Private), []);
    }

    #[test]
    fn done_shows_the_last_one_of_a_series_that_ended_however_old_it_is() {
        let old = date(2020, 1, 1);
        let done = |number| Completion {
            number,
            device_id: DeviceId::from_bytes([1; 16]),
            due: Some(old),
            at: Timestamp { unix_millis: 1 },
            on: old,
            completed_by: ALEX,
        };
        let mut ended = TaskOccurrence {
            number: 2,
            is_done: true,
            completions: vec![done(1), done(2)],
            can_reopen: true,
            ..due("ended", old, None)
        };
        let numbers = |task: &TaskOccurrence| -> Vec<u32> {
            let rows = build(TaskFilter::Done, vec![task.clone()], TODAY);
            rows.iter().map(|row| row.number).collect()
        };
        let mut due = TaskDue {
            number: 1,
            date: old,
            rhythm_date: old,
            time: None,
            recurrence: None,
        };
        // Done once: nothing to repair.
        ended.entry.task.due = Some(due.clone());
        assert_eq!(numbers(&ended), Vec::<u32>::new());
        due.recurrence = Some(Recurrence {
            start: old,
            every: NonZeroU16::MIN,
            rhythm: Rhythm::Days,
        });
        ended.entry.task.due = Some(due);
        assert_eq!(numbers(&ended), [2]);
        ended.is_done = false;
        assert_eq!(numbers(&ended), Vec::<u32>::new());
    }

    #[test]
    fn nothing_is_mine_while_the_household_does_not_know_me() {
        let local_time = LocalTime {
            now: Timestamp { unix_millis: 0 },
            today: TODAY,
            time_zone: "UTC".into(),
        };
        let tasks = vec![task("open", Visibility::Shared, None)];
        assert_eq!(
            TaskOverview::build(TaskFilter::Mine, tasks, &[], &local_time),
            []
        );
    }

    #[test]
    fn tasks_are_grouped_by_when_they_are_due() {
        let tasks = vec![
            task("without", Visibility::Shared, None),
            due("next monday", date(2026, 12, 28), None),
            due("sunday", date(2026, 12, 27), None),
            due("tomorrow", date(2026, 12, 24), None),
            due("now", TODAY, None),
            due("yesterday", date(2026, 12, 22), None),
        ];
        let rows = build(TaskFilter::All, tasks, TODAY);
        let groups: Vec<_> = rows
            .iter()
            .map(|row| (row.title.as_str(), row.group))
            .collect();
        assert_eq!(
            groups,
            [
                ("yesterday", TaskGroup::StillOpen),
                ("now", TaskGroup::Today),
                ("tomorrow", TaskGroup::ThisWeek),
                ("sunday", TaskGroup::ThisWeek),
                ("next monday", TaskGroup::Later),
                ("without", TaskGroup::WithoutDate),
            ]
        );
    }

    #[test]
    fn on_sunday_tomorrow_is_not_this_week() {
        let sunday = date(2026, 12, 27);
        let rows = build(
            TaskFilter::All,
            vec![due("monday", date(2026, 12, 28), None)],
            sunday,
        );
        assert_eq!(rows[0].group, TaskGroup::Later);
    }

    #[test]
    fn a_day_comes_before_its_times_and_then_the_older_task() {
        let mut younger = due("a younger", TODAY, Some(9));
        younger.entry.task.created_at = Timestamp { unix_millis: 2 };
        let tasks = vec![
            due("evening", TODAY, Some(18)),
            younger,
            due("older", TODAY, Some(9)),
            due("day", TODAY, None),
        ];
        let rows = build(TaskFilter::All, tasks, TODAY);
        assert_eq!(titles(&rows), ["day", "older", "a younger", "evening"]);
        assert_eq!(rows[1].time, Some(time(9, 0, 0, 0)));
        assert_eq!(rows[1].date, Some(TODAY));
    }

    #[test]
    fn a_row_names_those_who_still_belong_to_the_household() {
        let mut shared = task("shared", Visibility::Shared, Some(ROBIN));
        shared.entry.task.person_ids = BTreeSet::from([MIA, GONE]);
        shared.entry.has_unreadable_due = true;
        let gone = task("the one of nobody", Visibility::Shared, Some(GONE));
        // Another device claims that a child is responsible.
        let child = task("under age", Visibility::Shared, Some(MIA));
        let rows = build(TaskFilter::All, vec![shared, gone, child], TODAY);
        assert_eq!(rows[0].assignee_name.as_deref(), Some("Robin"));
        assert_eq!(rows[0].person_names, ["Mia"]);
        assert!(rows[0].has_unreadable_due && !rows[0].is_private);
        assert_eq!(rows[1].assignee_name, None);
        assert!(!rows[1].has_unreadable_due);
        assert_eq!(rows[2].assignee_name, None);
        let private = task("private", Visibility::Private, Some(ALEX));
        assert!(build(TaskFilter::All, vec![private], TODAY)[0].is_private);
    }
}
