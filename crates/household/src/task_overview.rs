//! What the task page shows.

use std::{cmp::Reverse, collections::BTreeMap};

use jiff::civil::{Date, Weekday};
use mentalibra_core::{
    household::MemberId, local_time::LocalTime, task_occurrence::TaskOccurrence,
    visibility::Visibility,
};

use crate::dialog::{PersonName, TaskFilter, TaskGroup, TaskRow};

/// Selects, groups and sorts tasks.
#[derive(Debug)]
pub struct TaskOverview;

impl TaskOverview {
    /// The tasks that match the filter: by group, then by when they are due,
    /// then by when they were created. The trash begins with the latest one.
    pub fn build(
        filter: TaskFilter,
        mut occurrences: Vec<TaskOccurrence>,
        persons: &[PersonName],
        local_time: &LocalTime,
    ) -> Vec<TaskRow> {
        let own = persons.iter().find(|person| person.is_me);
        let own = own.map(|person| person.person_id.as_str());
        occurrences.retain(|occurrence| matches(filter, occurrence, own));
        occurrences.sort_by_key(|TaskOccurrence { entry, due }| {
            let created = (entry.task.created_at, entry.task.task_id);
            // Only tasks in the trash have been trashed.
            (Reverse(entry.task.trashed_at), due.is_none(), *due, created)
        });
        let names: BTreeMap<_, _> = persons
            .iter()
            .map(|person| (person.person_id.as_str(), person))
            .collect();
        occurrences
            .into_iter()
            .map(|occurrence| create_row(occurrence, &names, local_time.today))
            .collect()
    }
}

fn matches(filter: TaskFilter, occurrence: &TaskOccurrence, own: Option<&str>) -> bool {
    let entry = &occurrence.entry;
    if entry.task.trashed_at.is_some() != (filter == TaskFilter::Trash) {
        return false;
    }
    match filter {
        TaskFilter::Mine => {
            let assignee = entry.task.assignee.map(|assignee| assignee.to_string());
            assignee.is_some() && assignee.as_deref() == own
        }
        TaskFilter::All | TaskFilter::Trash => true,
        TaskFilter::Private => entry.visibility == Visibility::Private,
    }
}

/// Nobody is named who does not belong to the household any more.
fn create_row(
    TaskOccurrence { entry, due }: TaskOccurrence,
    names: &BTreeMap<&str, &PersonName>,
    today: Date,
) -> TaskRow {
    let find_person = |id: MemberId| names.get(id.to_string().as_str()).copied();
    let assignee = entry.task.assignee.and_then(find_person);
    let persons = entry.task.person_ids.iter().copied();
    TaskRow {
        task_id: entry.task.task_id.to_string(),
        title: entry.task.title,
        is_private: entry.visibility == Visibility::Private,
        group: choose_group(due.map(|due| due.date), today),
        date: due.map(|due| due.date),
        time: due.and_then(|due| due.time),
        assignee_name: assignee
            .filter(|person| person.is_member)
            .map(|person| person.name.clone()),
        person_names: persons
            .filter_map(find_person)
            .map(|person| person.name.clone())
            .collect(),
        has_unreadable_due: entry.has_unreadable_due,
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
    use std::collections::BTreeSet;

    use jiff::civil::{date, time};
    use mentalibra_core::{
        household::{TaskId, Timestamp},
        task::Task,
        task_draft::TaskEntry,
        task_occurrence::LocalDue,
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
                    created_at: Timestamp { unix_millis: 1 },
                    trashed_at: None,
                },
                visibility,
                has_unreadable_due: false,
            },
            due: None,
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
