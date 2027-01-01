//! What the task page shows.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
    iter,
};

use jiff::{
    ToSpan,
    civil::{Date, Weekday},
};
use mentalibra_core::{
    completion_rules::CompletionRules,
    hand_over::HandOverStep,
    household::MemberId,
    local_time::LocalTime,
    next_step::NextStep,
    offer_wait::OfferWait,
    responsibility::USUAL_FOLLOW_UP_DAYS,
    task::Completion,
    task_draft::{AssignmentScope, TaskAssignment},
    task_occurrence::TaskOccurrence,
    task_offer_rules::TaskOfferRules,
    visibility::Visibility,
};

use crate::{
    dialog::{
        AnswerDispute, AssignmentChoice, CompletionSummary, GivenAnswer, OfferKind, PersonName,
        TaskFilter, TaskGroup, TaskOfferSummary, TaskRow,
    },
    hand_over_mapping::shorten_note,
    member_names::MemberNames,
};

/// How many days "done" goes back. Older ones stay stored.
const DONE_DAYS: i64 = 30;

/// Selects, groups and sorts tasks.
#[derive(Debug)]
pub(crate) struct TaskOverview;

impl TaskOverview {
    /// The tasks that match the filter: by group, then by when they are due,
    /// then by when they were created. Trash and what was done begin with the
    /// latest one.
    pub fn build(
        filter: TaskFilter,
        mut occurrences: Vec<TaskOccurrence>,
        members: MemberNames<'_>,
        local_time: &LocalTime,
    ) -> Vec<TaskRow> {
        let names = Names::from(members);
        let me = members.membership.me;
        occurrences.retain(|occurrence| matches(filter, occurrence, me));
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
            .map(|occurrence| create_row(occurrence, &names, local_time))
            .collect()
    }

    /// Those with an offer that needs me: I can answer it, or somebody declined
    /// mine.
    pub fn list_offers(
        occurrences: &[TaskOccurrence],
        members: MemberNames<'_>,
        local_time: &LocalTime,
    ) -> Vec<TaskRow> {
        let occurrences = occurrences.iter().filter(|occurrence| {
            let current = TaskOfferRules::find_current(occurrence, members.membership);
            current.is_some_and(|offer| {
                let me = members.membership.me;
                let is_asked = TaskOfferRules::find_asked_member(offer) == Some(me);
                let is_declined = offer.declined.is_some();
                is_asked && !is_declined || offer.proposed_by == me && is_declined
            })
        });
        let occurrences = occurrences.cloned().collect();
        Self::build(TaskFilter::All, occurrences, members, local_time)
    }
}

/// Everybody by identifier.
struct Names<'a> {
    persons: BTreeMap<&'a str, &'a PersonName>,
    members: MemberNames<'a>,
}

impl<'a> From<MemberNames<'a>> for Names<'a> {
    fn from(members: MemberNames<'a>) -> Self {
        let persons = members.persons.iter();
        let persons = persons.map(|person| (person.person_id.as_str(), person));
        Self {
            persons: persons.collect(),
            members,
        }
    }
}

/// One row for each occurrence that was done in the last days. As long as
/// answers differ, nobody knows yet what was done.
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
            let all = &occurrence.entry.task.completions;
            let disputed = CompletionRules::list_disputed(all).into_iter();
            let disputed: BTreeSet<u32> = disputed.map(|same| same[0].number).collect();
            let completions = occurrence.completions.iter();
            let settled = completions.filter(move |done| !disputed.contains(&done.number));
            settled.map(move |done| (occurrence, done, last == Some(done.number)))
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
                    answer: done.answer.as_ref().map(Into::into),
                    can_reopen: is_last && occurrence.can_reopen,
                }),
                offer: None,
                choices: Vec::new(),
                ..create_row(occurrence, names, local_time)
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
    names.persons.get(id.to_string().as_str()).copied()
}

fn matches(filter: TaskFilter, occurrence: &TaskOccurrence, me: MemberId) -> bool {
    let entry = &occurrence.entry;
    if entry.task.trashed_at.is_some() != (filter == TaskFilter::Trash) {
        return false;
    }
    // Somebody still has to say what is right.
    let is_settled = occurrence.is_done && occurrence.disputed.is_empty();
    match filter {
        TaskFilter::Mine | TaskFilter::All | TaskFilter::Private if is_settled => false,
        TaskFilter::Mine => occurrence.assignee == Some(me),
        TaskFilter::All | TaskFilter::Done | TaskFilter::Trash => true,
        TaskFilter::Private => entry.visibility == Visibility::Private,
    }
}

/// Nobody is named who does not belong to the household any more.
fn create_row(occurrence: &TaskOccurrence, names: &Names<'_>, local_time: &LocalTime) -> TaskRow {
    let TaskOccurrence { entry, due, .. } = occurrence;
    let task = &entry.task;
    let assignee = occurrence.assignee.and_then(|id| find_person(names, id));
    let persons = task.person_ids.iter();
    TaskRow {
        task_id: task.task_id.to_string(),
        number: occurrence.number,
        title: task.title.clone(),
        is_private: entry.visibility == Visibility::Private,
        group: choose_group(due.map(|due| due.date), local_time.today),
        date: due.map(|due| due.date),
        time: due.and_then(|due| due.time),
        assignee: occurrence.assignee.map(|assignee| assignee.to_string()),
        draft: occurrence.into(),
        is_substituted: occurrence.is_substituted,
        is_recurring: is_recurring(occurrence),
        follows_task: task.origin.is_some() || task.gift_for.is_some(),
        assignee_name: assignee
            .filter(|person| person.is_member)
            .map(|person| person.name.clone()),
        person_names: persons
            .filter_map(|&id| find_person(names, id))
            .map(|person| person.name.clone())
            .collect(),
        has_unreadable_due: entry.has_unreadable_due,
        has_unreadable_question: entry.has_unreadable_question,
        latest_size: None,
        dispute: describe_dispute(&occurrence.disputed, names),
        completion: None,
        list: None,
        offer: summarize(occurrence, names.members, local_time),
        choices: list_choices(occurrence, names.members),
    }
}

/// `None` while everybody agrees.
fn describe_dispute(disputed: &[Completion], names: &Names<'_>) -> Option<AnswerDispute> {
    let answers = disputed.iter().filter_map(|completion| {
        let person = find_person(names, completion.completed_by);
        let titles = completion.next_steps.iter().filter_map(|step| match step {
            NextStep::CreateTask(template) => Some(template.title.clone()),
            NextStep::EndSeries | NextStep::EndGroup => None,
        });
        Some(GivenAnswer {
            device_id: completion.device_id.to_string(),
            answered_at: completion.at.unix_millis.to_string(),
            answered_by: person.map(|person| person.name.clone()),
            answer: completion.answer.as_ref()?.into(),
            next_titles: titles.collect(),
        })
    });
    Some(AnswerDispute {
        number: disputed.first()?.number,
        answers: answers.collect(),
    })
}

/// `None` if it is between others, or if I already said that I would rather
/// not.
fn summarize(
    occurrence: &TaskOccurrence,
    names: MemberNames<'_>,
    local_time: &LocalTime,
) -> Option<TaskOfferSummary> {
    let me = names.membership.me;
    let offer = TaskOfferRules::find_current(occurrence, names.membership)?;
    let asked = TaskOfferRules::find_asked_member(offer);
    let is_open = offer.declined.is_none();
    let (kind, other) = match offer.proposed_by {
        by if by == me => (OfferKind::WaitingForOther, asked),
        by if asked == Some(me) && is_open && offer.to == me => (OfferKind::OfferedToMe, Some(by)),
        by if asked == Some(me) && is_open => (OfferKind::AskedOfMe, Some(by)),
        _ => return None,
    };
    let refusal = offer.declined.as_ref();
    let responsibility = occurrence.entry.responsibility.as_ref();
    let days = responsibility.map_or(USUAL_FOLLOW_UP_DAYS, |one| one.follow_up_days);
    let (asked_at, due) = (offer.offered_at, occurrence.due);
    let ends = OfferWait::find_end(asked_at, due, days, &local_time.time_zone);
    Some(TaskOfferSummary {
        offer_id: offer.offer_id.to_string(),
        kind,
        scope: offer.scope,
        other_name: other.and_then(|member_id| names.find_other(member_id)),
        note: shorten_note(&offer.note),
        is_urgent: offer.is_urgent,
        refusal: refusal.map(|refusal| shorten_note(&refusal.note)),
        is_unanswered: is_open && ends <= local_time.now,
    })
}

/// Everything the rules allow, so that the page offers nothing else.
fn list_choices(occurrence: &TaskOccurrence, names: MemberNames<'_>) -> Vec<AssignmentChoice> {
    let me = names.membership.me;
    let others = names.list_others().map(|(member_id, _)| Some(member_id));
    let targets: Vec<_> = iter::once(Some(me)).chain(others).chain([None]).collect();
    let is_recurring = is_recurring(occurrence);
    let mut choices = Vec::new();
    for scope in [AssignmentScope::OnlyThisTime, AssignmentScope::FromNowOn] {
        for &assignee in &targets {
            let decide = |scope| {
                let assignment = TaskAssignment {
                    number: occurrence.number,
                    assignee,
                    scope,
                    note: String::new(),
                    is_urgent: false,
                };
                TaskOfferRules::decide(occurrence, &assignment, names.membership)
            };
            let step = decide(scope);
            // For one that does not come back, both mean the same. For good is
            // simpler, but not if somebody has to answer only then.
            let is_for_good = scope == AssignmentScope::FromNowOn;
            let is_same =
                decide(AssignmentScope::OnlyThisTime) == decide(AssignmentScope::FromNowOn);
            if !is_recurring && is_for_good != is_same {
                continue;
            }
            let asked = match step {
                None => continue,
                Some(HandOverStep::AtOnce) => None,
                Some(HandOverStep::NeedsAnswer { from, to }) => {
                    from.filter(|_| to == me).or(Some(to))
                }
            };
            choices.push(AssignmentChoice {
                scope,
                assignee: assignee.map(|member_id| member_id.to_string()),
                assignee_name: assignee.and_then(|member_id| names.find_other(member_id)),
                asked_name: asked.and_then(|member_id| names.find_other(member_id)),
            });
        }
    }
    choices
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
    use std::num::NonZeroU16;

    use jiff::civil::{date, time};
    use mentalibra_core::{
        household::{DeviceId, EventId, OfferId, TaskId, Timestamp},
        membership::Membership,
        next_step::TaskOrigin,
        question::Answer,
        responsibility::Refusal,
        task::{Completion, Recurrence, Rhythm, Task, TaskDue},
        task_draft::TaskEntry,
        task_occurrence::LocalDue,
        task_offer::TaskOffer,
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
            disputed: Vec::new(),
            entry: TaskEntry {
                has_unreadable_question: false,
                is_ended: false,
                task: Task {
                    gift_for: None,
                    question: None,
                    last_date: None,
                    next_steps: Vec::new(),
                    origin: None,
                    notes: String::new(),
                    offers: Vec::new(),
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
                    responsibility_id: None,
                    assignment_id: None,
                },
                visibility,
                has_unreadable_due: false,
                responsibility: None,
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

    fn membership() -> Membership {
        Membership {
            me: ALEX,
            member_ids: [ALEX, ROBIN].into(),
            reachable_ids: [ALEX, ROBIN].into(),
        }
    }

    /// The rows of the page, as Alex sees them.
    fn show(
        filter: TaskFilter,
        tasks: Vec<TaskOccurrence>,
        persons: &[PersonName],
        local_time: &LocalTime,
    ) -> Vec<TaskRow> {
        let names = MemberNames {
            persons,
            membership: &membership(),
        };
        TaskOverview::build(filter, tasks, names, local_time)
    }

    fn build(filter: TaskFilter, tasks: Vec<TaskOccurrence>, today: Date) -> Vec<TaskRow> {
        let local_time = LocalTime {
            now: Timestamp { unix_millis: 0 },
            today,
            time_zone: "UTC".into(),
        };
        show(filter, tasks, &persons(), &local_time)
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
    fn what_comes_after_something_else_says_so() {
        let mut next = task("a", Visibility::Shared, None);
        next.entry.task.origin = Some(TaskOrigin {
            task_id: TaskId::from_bytes([9; 16]),
            number: 1,
        });
        let mut gift = task("b", Visibility::Shared, None);
        gift.entry.task.gift_for = Some(EventId::from_bytes([9; 16]));
        let usual = task("c", Visibility::Shared, None);
        let rows = build(TaskFilter::All, vec![next, gift, usual], TODAY);
        let follows: Vec<_> = rows.iter().map(|row| row.follows_task).collect();
        assert_eq!(follows, [true, true, false]);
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
    fn what_is_still_disputed_is_not_done() {
        let said = |number, device, answer| Completion {
            answer: Some(answer),
            next_steps: Vec::new(),
            number,
            device_id: DeviceId::from_bytes([device; 16]),
            due: None,
            at: Timestamp { unix_millis: 1 },
            on: TODAY,
            completed_by: ALEX,
        };
        let mut task = due("a question", TODAY, None);
        task.entry.task.completions = vec![
            said(1, 1, Answer::Yes),
            said(1, 2, Answer::No),
            said(2, 1, Answer::No),
            said(3, 1, Answer::Yes),
            said(3, 2, Answer::No),
        ];
        let completions = task.entry.task.completions.iter().cloned();
        task.completions = completions
            .filter(|it| it.device_id == DeviceId::from_bytes([1; 16]))
            .collect();
        task.can_reopen = true;
        let rows = build(TaskFilter::Done, vec![task], TODAY);
        let rows: Vec<_> = rows
            .into_iter()
            .map(|row| (row.number, row.completion.unwrap().can_reopen))
            .collect();
        assert_eq!(rows, [(2, false)]);
    }

    #[test]
    fn done_shows_each_occurrence_of_the_last_30_days_the_latest_first() {
        let done = |number, on, at, completed_by| Completion {
            answer: None,
            next_steps: Vec::new(),
            number,
            device_id: DeviceId::from_bytes([1; 16]),
            due: None,
            at: Timestamp { unix_millis: at },
            on,
            completed_by,
        };
        let (last_day, day_before) = (date(2026, 11, 23), date(2026, 11, 22));
        let mut recurring = TaskOccurrence {
            number: 4,
            completions: vec![
                done(1, day_before, 1, ALEX),
                done(2, last_day, 2, GONE),
                done(3, TODAY, 4, ROBIN),
            ],
            can_reopen: true,
            ..due("a recurring", TODAY, Some(9))
        };
        // About the next one.
        recurring.entry.task.offers = vec![TaskOffer {
            number: 4,
            ..offer(ROBIN, None, ALEX)
        }];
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
        let build = |filter| show(filter, tasks.clone(), &persons(), &local_time);

        let rows = build(TaskFilter::Done);
        // The time is the one of the next occurrence.
        assert!(rows.iter().all(|row| row.time.is_none()));
        assert!(rows.iter().all(|row| row.offer.is_none()));
        assert!(rows.iter().all(|row| row.choices.is_empty()));
        let rows: Vec<_> = rows
            .into_iter()
            .map(|row| (row.title, row.number, row.date, row.completion.unwrap()))
            .collect();
        let summary = |on, by: Option<&str>, can_reopen| CompletionSummary {
            answer: None,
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
        assert!(open[0].offer.is_some() && !open[0].choices.is_empty());
        assert_eq!(build(TaskFilter::Mine), []);
        assert_eq!(build(TaskFilter::Private), []);
    }

    #[test]
    fn done_shows_the_last_one_of_a_series_that_ended_however_old_it_is() {
        let old = date(2020, 1, 1);
        let done = |number| Completion {
            answer: None,
            next_steps: Vec::new(),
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
            lead_days: 0,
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
        assert_eq!(show(TaskFilter::Mine, tasks, &[], &local_time), []);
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

    /// Of the first occurrence of a task that Alex has.
    fn offer(proposed_by: MemberId, from: Option<MemberId>, to: MemberId) -> TaskOffer {
        TaskOffer {
            offer_id: OfferId::from_bytes([9; 16]),
            assignment_id: None,
            number: 1,
            scope: AssignmentScope::FromNowOn,
            from,
            to,
            proposed_by,
            note: "Please".into(),
            is_urgent: true,
            offered_at: Timestamp { unix_millis: 1 },
            declined: None,
        }
    }

    fn with_offer(owner: Option<MemberId>, offer: TaskOffer) -> TaskOccurrence {
        let mut occurrence = task("boots", Visibility::Shared, owner);
        occurrence.entry.task.offers = vec![offer];
        occurrence
    }

    fn declined(offer: TaskOffer) -> TaskOffer {
        let refusal = Refusal {
            at: Timestamp { unix_millis: 2 },
            note: "Next week".into(),
        };
        TaskOffer {
            declined: Some(refusal),
            ..offer
        }
    }

    #[test]
    fn after_some_days_it_says_that_nobody_answered() {
        let is_unanswered = |offer, days: i64| {
            let local_time = LocalTime {
                now: Timestamp {
                    unix_millis: 1 + days * 24 * 60 * 60_000,
                },
                today: TODAY,
                time_zone: "UTC".into(),
            };
            let tasks = vec![with_offer(Some(ALEX), offer)];
            let mut rows = show(TaskFilter::All, tasks, &persons(), &local_time);
            rows.remove(0).offer.unwrap().is_unanswered
        };
        let gives = offer(ALEX, Some(ALEX), ROBIN);
        assert!(!is_unanswered(gives.clone(), 2));
        assert!(is_unanswered(gives.clone(), 3));
        assert!(!is_unanswered(declined(gives), 3));
    }

    #[test]
    fn an_offer_is_shown_to_both_sides() {
        let show = |owner, offer| {
            let occurrence = with_offer(owner, offer);
            let offer = build(TaskFilter::All, vec![occurrence], TODAY)
                .remove(0)
                .offer;
            offer.map(|offer| (offer.kind, offer.other_name, offer.refusal))
        };
        let shown = |kind, refusal: Option<&str>| {
            Some((kind, Some("Robin".to_owned()), refusal.map(Into::into)))
        };
        let (alexs, robins) = (Some(ALEX), Some(ROBIN));
        let gives = offer(ALEX, alexs, ROBIN);
        let waiting = shown(OfferKind::WaitingForOther, None);
        assert_eq!(show(alexs, gives.clone()), waiting);
        let refused = shown(OfferKind::WaitingForOther, Some("Next week"));
        assert_eq!(show(alexs, declined(gives.clone())), refused);
        assert_eq!(show(robins, offer(ALEX, robins, ALEX)), waiting);
        let gets = offer(ROBIN, robins, ALEX);
        assert_eq!(
            show(robins, gets.clone()),
            shown(OfferKind::OfferedToMe, None)
        );
        assert_eq!(show(robins, declined(gets)), None);
        let asks = offer(ROBIN, alexs, ROBIN);
        assert_eq!(show(alexs, asks), shown(OfferKind::AskedOfMe, None));
        // The task went elsewhere meanwhile.
        assert_eq!(show(None, gives), None);

        let row = with_offer(alexs, offer(ALEX, alexs, ROBIN));
        let row = build(TaskFilter::All, vec![row], TODAY).remove(0);
        let shown = row.offer.unwrap();
        assert_eq!(shown.offer_id, OfferId::from_bytes([9; 16]).to_string());
        assert_eq!((shown.note.as_str(), shown.is_urgent), ("Please", true));
        assert_eq!(shown.scope, AssignmentScope::FromNowOn);
    }

    #[test]
    fn only_offers_that_need_me_are_listed() {
        let needs_me = |owner, offer| {
            let local_time = LocalTime {
                now: Timestamp { unix_millis: 0 },
                today: TODAY,
                time_zone: "UTC".into(),
            };
            let names = MemberNames {
                persons: &persons(),
                membership: &membership(),
            };
            let occurrences = [
                with_offer(owner, offer),
                task("without", Visibility::Shared, None),
            ];
            let rows = TaskOverview::list_offers(&occurrences, names, &local_time);
            titles(&rows) == ["boots"]
        };
        let (alexs, robins) = (Some(ALEX), Some(ROBIN));
        assert!(needs_me(robins, offer(ROBIN, robins, ALEX)));
        assert!(needs_me(alexs, offer(ROBIN, alexs, ROBIN)));
        assert!(!needs_me(alexs, offer(ALEX, alexs, ROBIN)));
        assert!(needs_me(alexs, declined(offer(ALEX, alexs, ROBIN))));
        assert!(!needs_me(robins, declined(offer(ROBIN, robins, ALEX))));
    }

    #[test]
    fn the_page_offers_only_who_can_take_care() {
        use AssignmentScope::{FromNowOn, OnlyThisTime};
        let list = |occurrence: TaskOccurrence| {
            let rows = build(TaskFilter::All, vec![occurrence], TODAY);
            let choices = rows.into_iter().flat_map(|row| row.choices);
            let choices = choices.map(|choice| {
                let assignee = choice.assignee.map(|id| MemberId::parse(&id).unwrap());
                let is_named = choice.assignee_name.is_some();
                assert_eq!(is_named, assignee.is_some_and(|id| id != ALEX));
                (choice.scope, assignee, choice.asked_name)
            });
            choices.collect::<Vec<_>>()
        };
        let recurring = |assignee| {
            let mut occurrence = task("bins", Visibility::Shared, assignee);
            occurrence.entry.task.due = Some(TaskDue {
                lead_days: 0,
                number: 1,
                date: TODAY,
                rhythm_date: TODAY,
                time: None,
                recurrence: Some(Recurrence {
                    start: TODAY,
                    every: NonZeroU16::MIN,
                    rhythm: Rhythm::Days,
                }),
            });
            occurrence
        };
        let once = |assignee| task("boots", Visibility::Shared, assignee);
        let (alex, robin) = (Some(ALEX), Some(ROBIN));
        let asked = || Some("Robin".to_owned());

        // Without a rhythm there is only one time.
        let mine = [(FromNowOn, robin, asked()), (FromNowOn, None, None)];
        assert_eq!(list(once(alex)), mine);
        let open = [(FromNowOn, alex, None), (FromNowOn, robin, asked())];
        assert_eq!(list(once(None)), open);
        // Helping out needs no answer.
        assert_eq!(list(once(robin)), [(OnlyThisTime, alex, None)]);
        assert_eq!(
            list(recurring(robin)),
            [(OnlyThisTime, alex, None), (FromNowOn, alex, asked())]
        );
        assert_eq!(
            list(recurring(alex)),
            [
                (OnlyThisTime, robin, asked()),
                (OnlyThisTime, None, None),
                (FromNowOn, robin, asked()),
                (FromNowOn, None, None),
            ]
        );
        let private = task("boots", Visibility::Private, alex);
        assert_eq!(list(private), []);
    }
}
