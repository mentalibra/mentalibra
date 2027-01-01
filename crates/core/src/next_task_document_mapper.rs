//! Translates between tasks that follow others and the document of their area.

use std::collections::{BTreeSet, VecDeque};

use automerge::{AutoCommit, ROOT, ScalarValue};

use crate::{
    area_schema as schema,
    birthday_document_mapper::BirthdayDocumentMapper,
    completion_codec::CompletionCodec,
    document_fields::put,
    entry_fields::EntryFields,
    gift_task_factory::GiftTaskFactory,
    household::{AreaDocument, TaskId, Timestamp},
    next_step::StepAfterCompletion,
    next_step_codec::NextStepCodec,
    next_steps::NextSteps,
    next_task_codec::NextTaskCodec,
    next_task_factory::NextTaskFactory,
    task::{Task, TaskDue},
    task_document_mapper::{TaskDocumentMapper, offers_in, write_offers},
    task_draft::TaskEntry,
    task_entries::TaskEntries,
    task_identifiers::TaskIdentifiers,
    visibility::Visibility,
};

/// Keeps only what somebody changed about such a task. Everything else is
/// worked out from the completion before it, so it is there as soon as that
/// one is, it is gone when that one is undone, and two devices that did the
/// same never end up with two of them.
#[derive(Debug)]
pub(crate) struct NextTaskDocumentMapper;

impl NextTaskDocumentMapper {
    /// The tasks and whatever follows from them, over any number of steps.
    /// That always ends: something only follows once somebody did the one
    /// before, and nobody can make up an identifier that leads back.
    pub fn add(
        area: &AreaDocument,
        visibility: Visibility,
        mut entries: Vec<TaskEntry>,
    ) -> Vec<TaskEntry> {
        let document = &area.document;
        if visibility == Visibility::Shared {
            let birthdays = BirthdayDocumentMapper::list(area).into_iter();
            let gifts = birthdays.filter_map(|(it, event)| GiftTaskFactory::create(&it, &event));
            entries.extend(gifts.map(|task| read_changes(document, task, visibility)));
        }
        let known = entries.iter().map(|entry| entry.task.task_id);
        let mut known: BTreeSet<TaskId> = known.collect();
        let mut steps = VecDeque::from(list_detached(document));
        steps.extend(entries.iter().flat_map(|it| NextSteps::list(&it.task)));
        while let Some(step) = steps.pop_front() {
            let task = NextTaskFactory::create(&step);
            let Some(task) = task.filter(|task| known.insert(task.task_id)) else {
                continue;
            };
            let entry = read_changes(document, task, visibility);
            steps.extend(NextSteps::list(&entry.task));
            entries.push(entry);
        }
        NextSteps::mark_ends(entries)
    }

    /// Writes only what differs, for the same reason as in
    /// `TaskDocumentMapper`. Without the completion before it, there is no such
    /// task, and nothing is written.
    pub fn write(mut area: AreaDocument, task: &Task) -> AreaDocument {
        let entries = TaskDocumentMapper::list(&area, Visibility::Shared);
        let Some(TaskEntry { task: stored, .. }) = TaskEntries::find(entries, task.task_id) else {
            return area;
        };
        let document = &mut area.document;
        let prefix = schema::next_task_prefix(task.task_id);
        let offer_key = format!("{prefix}{}", schema::OFFER);
        write_offers(document, &ROOT, &offer_key, &task.offers);
        EntryFields::write(document, &prefix, list_changes(&stored, task));
        area
    }

    /// Lets everything that follows from this task go on without it. To be
    /// used before the task leaves the area.
    pub fn detach(mut area: AreaDocument, task_id: TaskId) -> AreaDocument {
        let entries = TaskDocumentMapper::list(&area, Visibility::Shared);
        let entry = TaskEntries::find(entries, task_id);
        for step in entry.iter().flat_map(|entry| NextSteps::list(&entry.task)) {
            let next_id = own_id_of(&step);
            let key = format!("{}{}", schema::next_task_prefix(next_id), schema::DETACHED);
            let origin = NextTaskCodec::encode_origin(&step);
            put(&mut area.document, &ROOT, &key, origin);
        }
        area
    }
}

/// Only those that stand under the identifier that belongs to them.
fn list_detached(document: &AutoCommit) -> Vec<StepAfterCompletion> {
    let ids = EntryFields::list_ids(document, schema::NEXT_TASK);
    let steps = ids.iter().filter_map(|id| {
        let task_id = TaskId::parse(id)?;
        let fields = EntryFields::read(document, &schema::next_task_prefix(task_id));
        let step = NextTaskCodec::decode_origin(fields.get(schema::DETACHED)?.as_str()?)?;
        let own_id = own_id_of(&step);
        (own_id == task_id).then_some(step)
    });
    steps.collect()
}

fn own_id_of(step: &StepAfterCompletion) -> TaskId {
    let answer = step.completion.answer.as_ref();
    TaskIdentifiers::from_origin(step.origin, step.template.step_id, answer)
}

fn read_changes(document: &AutoCommit, mut task: Task, visibility: Visibility) -> TaskEntry {
    let prefix = schema::next_task_prefix(task.task_id);
    let fields = EntryFields::read(document, &prefix);
    let text = |field: &str| fields.get(field)?.as_str();
    if let Some(title) = text(schema::TITLE) {
        title.clone_into(&mut task.title);
    }
    if let Some(notes) = text(schema::NOTES) {
        notes.clone_into(&mut task.notes);
    }
    if let Some(persons) = text(schema::PERSONS).and_then(NextTaskCodec::decode_persons) {
        task.person_ids = persons;
    }
    if let Some(assignment) = text(schema::ASSIGNMENT) {
        task = NextTaskCodec::assign(task, assignment);
    }
    if visibility == Visibility::Shared {
        let offer_key = format!("{prefix}{}", schema::OFFER);
        task.offers = offers_in(document, &ROOT, &offer_key);
    }
    let is_odd = |field: &str| fields.contains_key(field) && text(field).is_none();
    let due = text(schema::DUE).map(NextTaskCodec::decode_due);
    let has_unreadable_due = due == Some(None) || is_odd(schema::DUE);
    let due = due.filter(|due| !is_outdated(due.as_ref(), &task));
    if let Some(due) = due {
        task.due = due.flatten();
    } else if has_unreadable_due {
        task.due = None;
    }
    if let Some(steps) = text(schema::NEXT_STEPS) {
        task.next_steps = NextStepCodec::decode(steps).unwrap_or_default();
    }
    let question = text(schema::QUESTION).map(NextTaskCodec::decode_question);
    let has_unreadable_question = question == Some(None) || is_odd(schema::QUESTION);
    if let Some(question) = question {
        task.question = question.flatten();
    }
    let number = text(schema::NUMBER).and_then(|number| number.parse().ok());
    task.open_number = number.filter(|number| *number > 0);
    let trashed_at = fields.get(schema::TRASHED_AT).and_then(ScalarValue::as_i64);
    task.trashed_at = trashed_at.map(|unix_millis| Timestamp { unix_millis });
    let completions = fields.iter().filter_map(|(field, value)| {
        let key = field.strip_prefix(schema::COMPLETION)?;
        CompletionCodec::decode(key, value.as_str()?)
    });
    task.completions = completions.collect();
    task.completions
        .sort_by_key(|completion| (completion.number, completion.device_id));
    TaskEntry {
        task,
        visibility,
        responsibility: None,
        is_ended: false,
        has_unreadable_due,
        has_unreadable_question,
    }
}

/// Somebody moved this gift, and then the birthday was moved as well.
fn is_outdated(due: Option<&Option<TaskDue>>, task: &Task) -> bool {
    let follows_birthday = |due: &&TaskDue| due.lead_days > 0;
    let changed = due.and_then(Option::as_ref).filter(follows_birthday);
    changed.zip(task.due.as_ref()).is_some_and(|(due, new)| {
        (due.lead_days, &due.recurrence) != (new.lead_days, &new.recurrence)
    })
}

/// What to write so that `stored` becomes `task`.
fn list_changes(stored: &Task, task: &Task) -> Vec<(String, Option<ScalarValue>)> {
    let assignment = NextTaskCodec::encode_assignment(task);
    let trashed_at = task.trashed_at.map(|at| at.unix_millis.into());
    let parts: [(bool, &str, Option<ScalarValue>); 9] = [
        (
            stored.title != task.title,
            schema::TITLE,
            Some(task.title.as_str().into()),
        ),
        (
            stored.notes != task.notes,
            schema::NOTES,
            Some(task.notes.as_str().into()),
        ),
        (
            stored.person_ids != task.person_ids,
            schema::PERSONS,
            Some(NextTaskCodec::encode_persons(&task.person_ids).into()),
        ),
        (
            NextTaskCodec::encode_assignment(stored) != assignment,
            schema::ASSIGNMENT,
            Some(assignment.into()),
        ),
        (
            stored.due != task.due,
            schema::DUE,
            Some(NextTaskCodec::encode_due(task.due.as_ref()).into()),
        ),
        (
            stored.next_steps != task.next_steps,
            schema::NEXT_STEPS,
            Some(NextStepCodec::encode(&task.next_steps).into()),
        ),
        (
            stored.question != task.question,
            schema::QUESTION,
            Some(NextTaskCodec::encode_question(task.question.as_ref()).into()),
        ),
        (
            stored.open_number != task.open_number,
            schema::NUMBER,
            task.open_number.map(|number| number.to_string().into()),
        ),
        (
            stored.trashed_at != task.trashed_at,
            schema::TRASHED_AT,
            trashed_at,
        ),
    ];
    let parts = parts.into_iter().filter(|(is_other, ..)| *is_other);
    let mut changes: Vec<_> = parts
        .map(|(_, field, value)| (field.to_owned(), value))
        .collect();
    let key_of = |completion| {
        format!(
            "{}{}",
            schema::COMPLETION,
            CompletionCodec::encode_key(completion)
        )
    };
    let is_gone = |key: &String| !task.completions.iter().any(|it| key_of(it) == *key);
    let gone = stored.completions.iter().map(key_of).filter(is_gone);
    changes.extend(gone.map(|key| (key, None)));
    let new = task
        .completions
        .iter()
        .filter(|it| !stored.completions.contains(it));
    changes.extend(new.map(|it| (key_of(it), Some(CompletionCodec::encode(it).into()))));
    changes
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use jiff::civil::{Date, date, time};

    use super::*;
    use crate::{
        household::{AssignmentId, DeviceId, MemberId},
        household_document_mapper::test_data::founding_documents,
        local_time::LocalTime,
        next_step::{
            NextStep, TaskTemplate,
            test_data::{after_listing, template},
        },
        question::{
            Answer, Question,
            test_data::{new_size, shoes_fit, sold},
        },
        size_entries::SizeEntries,
        task::{Completion, DueTime, Recurrence, Rhythm, Substitute, test_data::completion},
        task_completions::TaskCompletions,
        task_draft::test_data::task_entry,
        task_occurrences::TaskOccurrences,
        task_offer::test_data::task_offer,
        task_update::TaskUpdate,
    };

    const SAM: MemberId = MemberId::from_bytes([1; 16]);
    const PHONE: DeviceId = DeviceId::from_bytes([1; 16]);
    const LAPTOP: DeviceId = DeviceId::from_bytes([2; 16]);
    const LISTED_ON: Date = date(2026, 3, 1);

    type Mapper = TaskDocumentMapper;

    fn on(day: Date) -> LocalTime {
        LocalTime {
            now: Timestamp { unix_millis: 5 },
            today: day,
            time_zone: "Europe/Berlin".to_owned(),
        }
    }

    fn with_steps(next_steps: Vec<NextStep>) -> Task {
        Task {
            title: "List the bike".to_owned(),
            assignee: Some(SAM),
            person_ids: BTreeSet::from([SAM]),
            next_steps,
            ..task_entry(1, Visibility::Shared).task
        }
    }

    fn family(task: &Task) -> AreaDocument {
        Mapper::write(founding_documents().remove(0), task)
    }

    fn list(area: &AreaDocument) -> Vec<TaskEntry> {
        Mapper::list(area, Visibility::Shared)
    }

    fn find(area: &AreaDocument, title: &str) -> TaskEntry {
        let mut entries = list(area).into_iter();
        entries.find(|entry| entry.task.title == title).unwrap()
    }

    fn change(area: AreaDocument, title: &str, change: impl FnOnce(Task) -> Task) -> AreaDocument {
        let task = change(find(&area, title).task);
        Mapper::write(area, &task)
    }

    /// Done by this device, whichever occurrence is up.
    fn complete(area: AreaDocument, title: &str, day: Date, device_id: DeviceId) -> AreaDocument {
        let entry = find(&area, title);
        let number = TaskOccurrences::find(entry.clone(), &on(day)).number;
        let task = TaskCompletions::complete(entry, number, &on(day), SAM, device_id).unwrap();
        Mapper::write(area, &task)
    }

    fn reopen(area: AreaDocument, title: &str, number: u32) -> AreaDocument {
        change(area, title, |task| TaskUpdate::reopen(task, number))
    }

    /// Title and day of everything that is still to be done.
    fn open(area: &AreaDocument) -> Vec<(String, Option<Date>)> {
        let occurrences = TaskOccurrences::list(list(area), &on(LISTED_ON));
        let open = occurrences.into_iter().filter(|it| !it.is_done);
        let mut open: Vec<_> = open.map(|it| (it.entry.task.title, it.date)).collect();
        open.sort_by_key(|(_, day)| *day);
        open
    }

    fn fork(area: &mut AreaDocument) -> AreaDocument {
        AreaDocument {
            area_id: area.area_id,
            document: area.document.fork(),
        }
    }

    /// Both ways, which must come to the same.
    fn merged(mut one: AreaDocument, mut other: AreaDocument) -> AreaDocument {
        let mut turned = fork(&mut other);
        turned.document.merge(&mut one.document).unwrap();
        one.document.merge(&mut other.document).unwrap();
        assert_eq!(list(&one), list(&turned));
        one
    }

    fn listed() -> AreaDocument {
        complete(
            family(&with_steps(after_listing())),
            "List the bike",
            LISTED_ON,
            PHONE,
        )
    }

    #[test]
    fn listing_something_brings_the_next_tasks_in_time() {
        let area = family(&with_steps(after_listing()));
        assert_eq!(open(&area), [("List the bike".to_owned(), None)]);
        let area = complete(area, "List the bike", LISTED_ON, PHONE);
        let expected = [
            ("Sold?", date(2026, 3, 8)),
            ("Lower the price", date(2026, 3, 22)),
            ("Extend the ad", date(2026, 4, 20)),
        ];
        let expected = expected.map(|(title, day)| (title.to_owned(), Some(day)));
        assert_eq!(open(&area), expected);
        let task = find(&area, "Sold?").task;
        assert_eq!(
            (task.assignee, task.person_ids),
            (Some(SAM), BTreeSet::from([SAM]))
        );
        // One more level.
        let area = complete(area, "Lower the price", date(2026, 3, 23), PHONE);
        let next = find(&area, "Tell the others").task;
        assert_eq!(next.due.unwrap().date, date(2026, 3, 24));
    }

    #[test]
    fn the_end_of_the_group_ends_all_of_it_until_it_is_undone() {
        let area = complete(listed(), "Extend the ad", date(2026, 4, 20), PHONE);
        let extend = open(&area)
            .into_iter()
            .find(|(title, _)| title == "Extend the ad");
        assert_eq!(extend.unwrap().1, Some(date(2026, 6, 9)));
        let before = open(&area);
        let area = complete(area, "Sold?", date(2026, 5, 1), PHONE);
        assert_eq!(open(&area), []);
        let area = reopen(area, "Sold?", 1);
        assert_eq!(open(&area), before);
    }

    #[test]
    fn the_end_of_a_series_leaves_the_others_alone() {
        let step = |number, title, next_steps| {
            NextStep::CreateTask(TaskTemplate {
                repeat_every_days: NonZeroU16::new(7),
                next_steps,
                ..template(number, title, 7)
            })
        };
        let steps = vec![
            step(1, "Still there?", vec![NextStep::EndSeries]),
            step(2, "Water it", Vec::new()),
        ];
        let area = complete(
            family(&with_steps(steps)),
            "List the bike",
            LISTED_ON,
            PHONE,
        );
        let area = complete(area, "Still there?", date(2026, 3, 8), PHONE);
        assert_eq!(
            open(&area),
            [("Water it".to_owned(), Some(date(2026, 3, 8)))]
        );
    }

    #[test]
    fn a_rhythm_ends_on_its_last_day() {
        let step = TaskTemplate {
            repeat_every_days: NonZeroU16::new(7),
            ends_after_days: Some(14),
            ..template(1, "Take the medicine", 7)
        };
        let steps = vec![NextStep::CreateTask(step)];
        let mut area = complete(
            family(&with_steps(steps)),
            "List the bike",
            LISTED_ON,
            PHONE,
        );
        for day in [date(2026, 3, 8), date(2026, 3, 15)] {
            assert_eq!(open(&area), [("Take the medicine".to_owned(), Some(day))]);
            area = complete(area, "Take the medicine", day, PHONE);
        }
        assert_eq!(open(&area), []);
    }

    #[test]
    fn each_time_it_is_done_something_follows() {
        let mut task = with_steps(vec![NextStep::CreateTask(template(1, "Hang it up", 0))]);
        let every = NonZeroU16::new(7).unwrap();
        task.due = Some(crate::task::TaskDue {
            recurrence: Some(Recurrence {
                start: LISTED_ON,
                every,
                rhythm: Rhythm::Days,
            }),
            ..crate::task::test_data::once(LISTED_ON)
        });
        let area = complete(family(&task), "List the bike", LISTED_ON, PHONE);
        let area = complete(area, "List the bike", date(2026, 3, 9), PHONE);
        let days = open(&area)
            .into_iter()
            .filter(|(title, _)| title == "Hang it up");
        let days: Vec<_> = days.map(|(_, day)| day.unwrap()).collect();
        assert_eq!(days, [LISTED_ON, date(2026, 3, 9)]);
    }

    #[test]
    fn everything_about_a_next_task_can_be_changed() {
        let area = listed();
        let before = find(&area, "Extend the ad").task;
        let changed = Task {
            title: "Extend both ads".to_owned(),
            notes: "The account is mine".to_owned(),
            person_ids: BTreeSet::new(),
            assignee: None,
            assignment_id: Some(AssignmentId::from_bytes([4; 16])),
            substitute: Some(Substitute {
                number: 2,
                assignee: Some(SAM),
                assignment_id: Some(AssignmentId::from_bytes([5; 16])),
            }),
            offers: vec![task_offer(1)],
            due: before.due.clone().map(|due| crate::task::TaskDue {
                date: date(2026, 4, 22),
                time: Some(DueTime {
                    time: time(17, 30, 0, 0),
                    time_zone: "Europe/Berlin".to_owned(),
                }),
                ..due
            }),
            open_number: Some(2),
            question: Some(shoes_fit()),
            next_steps: after_listing(),
            completions: vec![Completion {
                answer: Some(new_size("31")),
                ..completion(1, LISTED_ON)
            }],
            trashed_at: Some(Timestamp { unix_millis: 77 }),
            ..before.clone()
        };
        let area = Mapper::write(area, &changed);
        assert_eq!(find(&area, "Extend both ads").task, changed);
        // There and back again, and once without a date.
        let area = Mapper::write(area, &before);
        let restored = find(&area, "Extend the ad").task;
        assert_eq!(restored, before);
        let undated = Task {
            due: None,
            ..before
        };
        let mut area = Mapper::write(area, &undated);
        assert_eq!(find(&area, "Extend the ad").task, undated);
        assert!(!find(&area, "Extend the ad").has_unreadable_due);
        let heads = area.document.get_heads();
        let mut area = Mapper::write(area, &undated);
        assert_eq!(area.document.get_heads(), heads);
    }

    #[test]
    fn two_devices_that_do_the_same_get_one_next_task_and_keep_its_changes() {
        let mut start = family(&with_steps(after_listing()));
        let other = fork(&mut start);
        // The clocks differ, and one has already done more.
        let one = complete(start, "List the bike", LISTED_ON, PHONE);
        let one = change(one, "Extend the ad", |task| Task {
            title: "Extend both ads".to_owned(),
            ..task
        });
        let other = complete(other, "List the bike", date(2026, 3, 2), LAPTOP);
        let other = complete(other, "Extend the ad", date(2026, 4, 21), LAPTOP);
        let area = merged(one, other);
        assert_eq!(list(&area).len(), 4);
        let extend = find(&area, "Extend both ads").task;
        assert_eq!(extend.completions.len(), 1);
        // The later day counts, everywhere.
        assert_eq!(extend.due.unwrap().date, date(2026, 4, 21));
    }

    #[test]
    fn undoing_and_doing_it_again_brings_back_what_was_changed() {
        let mut start = listed();
        let other = fork(&mut start);
        let one = reopen(start, "List the bike", 1);
        assert_eq!(list(&one).len(), 1);
        let other = change(other, "Extend the ad", |task| Task {
            title: "Extend both ads".to_owned(),
            ..task
        });
        let area = merged(one, other);
        assert_eq!(list(&area).len(), 1);
        let area = complete(area, "List the bike", LISTED_ON, PHONE);
        assert_eq!(
            find(&area, "Extend both ads").task.origin.unwrap().number,
            1
        );
        // Without the one before, there is nothing to change.
        let gone = find(&area, "Extend both ads").task;
        let mut area = reopen(area, "List the bike", 1);
        let heads = area.document.get_heads();
        let mut area = Mapper::write(area, &gone);
        assert_eq!(area.document.get_heads(), heads);
    }

    #[test]
    fn undoing_one_of_two_leaves_the_other_one_done() {
        let area = complete(listed(), "Extend the ad", date(2026, 4, 20), PHONE);
        let area = complete(area, "Extend the ad", date(2026, 6, 9), PHONE);
        let area = reopen(area, "Extend the ad", 2);
        let left = find(&area, "Extend the ad").task.completions;
        assert_eq!(left.iter().map(|it| it.number).collect::<Vec<_>>(), [1]);
    }

    #[test]
    fn changing_the_steps_later_changes_nothing_that_followed() {
        let area = change(listed(), "List the bike", |task| Task {
            next_steps: vec![NextStep::EndSeries],
            ..task
        });
        assert_eq!(open(&area).len(), 3);
    }

    #[test]
    fn what_followed_goes_on_without_the_task_before() {
        let area = change(listed(), "Sold?", |task| Task {
            title: "Is it sold?".to_owned(),
            ..task
        });
        let before = open(&area);
        let task_id = find(&area, "List the bike").task.task_id;
        let mut area = NextTaskDocumentMapper::detach(area, task_id);
        assert_eq!(open(&area), before);
        crate::document_fields::delete(&mut area.document, &ROOT, &schema::task_key(task_id));
        assert_eq!(open(&area), before);
        // Still one group.
        let area = complete(area, "Is it sold?", date(2026, 3, 9), PHONE);
        assert_eq!(open(&area), []);
    }

    #[test]
    fn nobody_can_invent_a_next_task_under_another_identifier() {
        let mut area = listed();
        let entry = find(&area, "List the bike").task;
        let step = NextSteps::list(&entry).remove(0);
        let text = NextTaskCodec::encode_origin(&step);
        for id in ["odd".to_owned(), "f".repeat(32), entry.task_id.to_string()] {
            put(
                &mut area.document,
                &ROOT,
                &format!("next_task:{id}:detached"),
                text.as_str(),
            );
        }
        assert_eq!(list(&area).len(), 4);
    }

    #[test]
    fn broken_changes_of_another_device_do_no_harm() {
        let mut area = listed();
        let before = find(&area, "Extend the ad");
        let prefix = schema::next_task_prefix(before.task.task_id);
        for field in [
            "title",
            "notes",
            "trashed_at",
            "detached",
            "completion:1:odd",
        ] {
            put(&mut area.document, &ROOT, &format!("{prefix}{field}"), true);
        }
        for field in ["persons", "number", "completion:1:odd", "offer"] {
            put(
                &mut area.document,
                &ROOT,
                &format!("{prefix}{field}"),
                "odd",
            );
        }
        assert_eq!(find(&area, "Extend the ad"), before);
        put(&mut area.document, &ROOT, &format!("{prefix}number"), "0");
        assert_eq!(find(&area, "Extend the ad"), before);
        // Who has it and when it is due may come from a newer app.
        put(
            &mut area.document,
            &ROOT,
            &format!("{prefix}assignment"),
            "odd",
        );
        put(&mut area.document, &ROOT, &format!("{prefix}due"), "odd");
        put(
            &mut area.document,
            &ROOT,
            &format!("{prefix}next_steps"),
            "odd",
        );
        let key = format!("{prefix}question");
        put(&mut area.document, &ROOT, &key, "odd");
        let found = find(&area, "Extend the ad");
        assert!(found.has_unreadable_due && found.has_unreadable_question);
        assert_eq!((found.task.due, found.task.assignee), (None, None));
        assert_eq!(found.task.next_steps, []);
        // Something that is no text at all is not the same as nothing.
        put(&mut area.document, &ROOT, &format!("{prefix}due"), 7);
        put(&mut area.document, &ROOT, &key, 7);
        let found = find(&area, "Extend the ad");
        assert!(found.has_unreadable_due && found.has_unreadable_question);
        assert_eq!(found.task.due, None);
    }

    #[test]
    fn a_private_one_is_offered_to_nobody() {
        let area = change(listed(), "Sold?", |task| Task {
            offers: vec![task_offer(1)],
            ..task
        });
        assert_eq!(find(&area, "Sold?").task.offers.len(), 1);
        let private = Mapper::list(&area, Visibility::Private).into_iter();
        let mut private = private.filter(|entry| entry.task.title == "Sold?");
        assert_eq!(private.next().unwrap().task.offers, []);
    }

    #[test]
    fn a_completion_can_be_replaced_and_removed() {
        let day = |day| Completion {
            due: Some(day),
            ..completion(1, day)
        };
        let mut area = listed();
        for completions in [
            vec![day(LISTED_ON)],
            vec![day(date(2026, 3, 9))],
            Vec::new(),
        ] {
            area = change(area, "Sold?", |task| Task {
                completions: completions.clone(),
                ..task
            });
            assert_eq!(find(&area, "Sold?").task.completions, completions);
        }
    }

    fn answer(
        area: AreaDocument,
        title: &str,
        answer: &Answer,
        day: Date,
        device_id: DeviceId,
    ) -> AreaDocument {
        let entry = find(&area, title);
        let number = TaskOccurrences::find(entry.clone(), &on(day)).number;
        let task = TaskCompletions::answer(entry, number, answer, &on(day), SAM, device_id);
        Mapper::write(area, &task.unwrap())
    }

    fn asking(question: Question) -> AreaDocument {
        family(&Task {
            question: Some(question),
            ..with_steps(Vec::new())
        })
    }

    fn sizes(area: &AreaDocument) -> Vec<String> {
        let sizes = SizeEntries::merge(Vec::new(), &list(area)).into_iter();
        sizes.map(|size| size.value).collect()
    }

    #[test]
    fn a_new_size_is_remembered_and_brings_a_task() {
        let area = answer(
            asking(shoes_fit()),
            "List the bike",
            &new_size("31"),
            LISTED_ON,
            PHONE,
        );
        assert_eq!(sizes(&area), ["31"]);
        let expected = ("Buy shoes in 31".to_owned(), Some(date(2026, 3, 4)));
        assert_eq!(open(&area), [expected]);
        // Taken back, all of it is gone.
        let area = reopen(area, "List the bike", 1);
        assert_eq!(sizes(&area), Vec::<String>::new());
        assert_eq!(list(&area).len(), 1);
        let fits = answer(area, "List the bike", &Answer::SizeFits, LISTED_ON, PHONE);
        assert_eq!((sizes(&fits).len(), open(&fits)), (0, vec![]));
    }

    #[test]
    fn while_two_answers_differ_nothing_follows_until_somebody_chooses() {
        let mut start = asking(shoes_fit());
        let other = fork(&mut start);
        let one = answer(start, "List the bike", &new_size("31"), LISTED_ON, PHONE);
        let one = change(one, "Buy shoes in 31", |task| Task {
            notes: "Blue".to_owned(),
            ..task
        });
        let other = answer(
            other,
            "List the bike",
            &new_size("32"),
            date(2026, 3, 2),
            LAPTOP,
        );
        let mut area = merged(one, other);
        assert_eq!((list(&area).len(), sizes(&area).len()), (1, 0));
        // Both choose at once, first the same and then something else.
        let settle = |area: AreaDocument, chosen, by| {
            let occurrence = TaskOccurrences::find(find(&area, "List the bike"), &on(LISTED_ON));
            let chosen = occurrence.disputed.iter().find(|it| it.device_id == chosen);
            let chosen = chosen.unwrap().clone();
            Mapper::write(area, &TaskUpdate::settle(occurrence.entry.task, chosen, by))
        };
        let other = fork(&mut area);
        let agreed = merged(
            settle(fork(&mut area), PHONE, PHONE),
            settle(fork(&mut area), PHONE, LAPTOP),
        );
        assert_eq!(sizes(&agreed), ["31"]);
        assert_eq!(find(&agreed, "Buy shoes in 31").task.notes, "Blue");
        // The day stays that of the later answer.
        let due = find(&agreed, "Buy shoes in 31").task.due.unwrap();
        assert_eq!(due.date, date(2026, 3, 5));
        let differing = merged(settle(area, PHONE, PHONE), settle(other, LAPTOP, LAPTOP));
        assert_eq!((list(&differing).len(), sizes(&differing).len()), (1, 0));
        let settled = settle(differing, LAPTOP, PHONE);
        assert_eq!(sizes(&settled), ["32"]);
    }

    #[test]
    fn a_question_can_follow_and_end_all_of_it() {
        let ask = TaskTemplate {
            question: Some(sold()),
            repeat_every_days: NonZeroU16::new(7),
            ..template(1, "Sold?", 7)
        };
        let steps = vec![
            NextStep::CreateTask(ask),
            NextStep::CreateTask(template(2, "Extend", 50)),
        ];
        let done = |area| complete(area, "List the bike", LISTED_ON, PHONE);
        let area = done(family(&with_steps(steps)));
        let area = answer(area, "Sold?", &Answer::No, date(2026, 3, 8), PHONE);
        let titles: Vec<_> = open(&area).into_iter().map(|(title, _)| title).collect();
        assert_eq!(titles, ["Lower the price", "Sold?", "Extend"]);
        let area = answer(area, "Sold?", &Answer::Yes, date(2026, 3, 15), PHONE);
        let left: Vec<_> = open(&area).into_iter().map(|(title, _)| title).collect();
        // It came from an earlier answer and is a matter of its own.
        assert_eq!(left, ["Lower the price"]);
    }
}
