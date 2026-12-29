//! Translates between tasks and the document of the area they are kept in.

use std::collections::{BTreeMap, BTreeSet};

use automerge::{AutoCommit, ObjId, ROOT, ReadDoc};

use crate::{
    area_schema as schema,
    completion_codec::CompletionCodec,
    document_fields::{
        child, delete, long_text, map_in, new_long_text, new_map, number, put, put_or_delete,
        read_all, scalar, shorten, text, update_long_text,
    },
    household::{
        AreaDocument, AssignmentId, MemberId, OfferId, ResponsibilityId, TaskId, Timestamp,
    },
    next_step::NextStep,
    next_step_codec::NextStepCodec,
    next_task_document_mapper::NextTaskDocumentMapper,
    question::Question,
    question_codec::QuestionCodec,
    responsibility::Refusal,
    responsibility_codec::ResponsibilityCodec,
    schema_version_update::SchemaVersionUpdate,
    task::{Completion, Substitute, Task, TaskDue},
    task_assignment_codec::TaskAssignmentCodec,
    task_draft::TaskEntry,
    task_due_codec::TaskDueCodec,
    task_offer::TaskOffer,
    task_offer_codec::TaskOfferCodec,
    visibility::Visibility,
};

/// Writes and reads tasks. Each has an entry of its own at the root, for the
/// same reason as in `PersonDocumentMapper`.
#[derive(Debug)]
pub struct TaskDocumentMapper;

/// A due date as the document has it.
#[derive(Debug, PartialEq, Eq)]
enum StoredDue {
    Missing,
    Readable(TaskDue),
    /// Broken, or written by a newer app.
    Unreadable,
}

/// Who takes care of a task, whichever fields say so.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Assignment {
    responsibility_id: Option<ResponsibilityId>,
    assignee: Option<MemberId>,
    assignment_id: Option<AssignmentId>,
    substitute: Option<Substitute>,
}

impl From<&Task> for Assignment {
    fn from(task: &Task) -> Self {
        Self {
            responsibility_id: task.responsibility_id,
            assignee: task.assignee,
            assignment_id: task.assignment_id,
            substitute: task.substitute,
        }
    }
}

/// The fields older apps do not know. As soon as one of them is there, theirs
/// do not count any more.
const NEW_ASSIGNMENT: [&str; 3] = [
    schema::RESPONSIBILITY_ID,
    schema::ASSIGNED,
    schema::STAND_IN,
];

impl TaskDocumentMapper {
    /// Writes only what differs, so that a change made elsewhere at the same
    /// time is kept. That also leaves a value alone that this app cannot read,
    /// unless it gets a new one.
    pub fn write(mut area: AreaDocument, task: &Task) -> AreaDocument {
        if task.origin.is_some() || task.gift_for.is_some() {
            return NextTaskDocumentMapper::write(area, task);
        }
        let document = &mut area.document;
        let field = schema::task_key(task.task_id);
        let entry = child(document, &ROOT, &field)
            .unwrap_or_else(|| create_entry(document, &field, task.created_at));
        if text(document, &entry, schema::TITLE).as_ref() != Some(&task.title) {
            put(document, &entry, schema::TITLE, task.title.as_str());
        }
        write_assignment(document, &entry, &Assignment::from(task));
        write_offers(document, &entry, schema::OFFER, &task.offers);
        if notes_in(document, &entry) != task.notes {
            update_long_text(document, &entry, schema::NOTES, &task.notes);
        }
        write_persons(document, &entry, &task.person_ids);
        write_due(document, &entry, task.due.as_ref());
        write_completions(document, &entry, &task.completions);
        write_next_steps(document, &entry, &task.next_steps);
        write_question(document, &entry, task.question.as_ref());
        if open_number_in(document, &entry) != task.open_number {
            match task.open_number {
                Some(number) => put(document, &entry, schema::NUMBER, number.to_string()),
                None => delete(document, &entry, schema::NUMBER),
            }
        }
        if trashed_at_in(document, &entry) != task.trashed_at {
            match task.trashed_at {
                Some(at) => put(document, &entry, schema::TRASHED_AT, at.unix_millis),
                None => delete(document, &entry, schema::TRASHED_AT),
            }
        }
        area
    }

    /// Whether there was ever an offer with this identifier, also if it is
    /// closed by now.
    pub fn knows_offer(area: &AreaDocument, task: &Task, offer_id: OfferId) -> bool {
        let key = schema::closed_offer_key(offer_id);
        let is_closed = matches!(area.document.get(ROOT, &key), Ok(Some(_)));
        is_closed || task.offers.iter().any(|offer| offer.offer_id == offer_id)
    }

    /// Every task with a readable title and whatever follows from those that
    /// were done, ordered by identifier.
    pub fn list(area: &AreaDocument, visibility: Visibility) -> Vec<TaskEntry> {
        let document = &area.document;
        let written = document.keys(ROOT).filter_map(|field| {
            let task_id = TaskId::parse(field.strip_prefix(schema::TASK)?)?;
            let entry = child(document, &ROOT, &field)?;
            task_in(document, &entry, task_id, visibility)
        });
        let mut entries = NextTaskDocumentMapper::add(area, visibility, written.collect());
        entries.sort_by_key(|entry| entry.task.task_id);
        entries
    }
}

/// The collections are there from the beginning: two devices creating one of
/// them at once would lose what the other put into it.
fn create_entry(document: &mut AutoCommit, field: &str, created_at: Timestamp) -> ObjId {
    let entry = new_map(document, &ROOT, field);
    put(document, &entry, schema::CREATED_AT, created_at.unix_millis);
    new_map(document, &entry, schema::PERSONS);
    new_long_text(document, &entry, schema::NOTES);
    new_map(document, &entry, schema::COMPLETIONS);
    entry
}

/// Older apps cannot take over the area any more once the new fields are
/// there: they would show the task as if nobody took care of it.
fn write_assignment(document: &mut AutoCommit, entry: &ObjId, assignment: &Assignment) {
    if assignment_in(document, entry) == *assignment {
        return;
    }
    let Assignment {
        responsibility_id,
        assignee,
        assignment_id,
        substitute,
    } = *assignment;
    if responsibility_id.is_none() && assignment_id.is_none() {
        for key in NEW_ASSIGNMENT {
            delete(document, entry, key);
        }
        let assignee = assignee.map(|assignee| assignee.to_string());
        put_or_delete(document, entry, schema::ASSIGNEE, assignee);
        write_substitute(document, entry, substitute);
        return;
    }
    SchemaVersionUpdate::raise(document);
    for key in [schema::ASSIGNEE, schema::SUBSTITUTE] {
        delete(document, entry, key);
    }
    let responsibility_id = responsibility_id.map(|id| id.to_string());
    let assigned = assignment_id.map(|id| TaskAssignmentCodec::encode_assignee(id, assignee));
    let stand_in = substitute.as_ref();
    let stand_in = stand_in.map(TaskAssignmentCodec::encode_substitute);
    let values = [responsibility_id, assigned, stand_in];
    for (key, value) in NEW_ASSIGNMENT.into_iter().zip(values) {
        put_or_delete(document, entry, key, value);
    }
}

/// One that goes is closed for good, wherever else it may still be written:
/// nobody must answer it any more. A refusal is kept in that place, too.
///
/// Older apps cannot take over the area any more, because they would assign the
/// task past the offer.
pub(crate) fn write_offers(
    document: &mut AutoCommit,
    entry: &ObjId,
    key: &str,
    offers: &[TaskOffer],
) {
    let stored = offers_in(document, entry, key);
    if stored == offers {
        return;
    }
    let list_ids = |offers: &[TaskOffer]| -> Vec<_> {
        let ids = offers.iter().map(|offer| offer.offer_id);
        ids.collect()
    };
    let (stored_ids, ids) = (list_ids(&stored), list_ids(offers));
    if stored_ids != ids {
        SchemaVersionUpdate::raise(document);
        let offer = offers.first().map(TaskOfferCodec::encode);
        put_or_delete(document, entry, key, offer);
    }
    for gone in stored_ids.iter().filter(|id| !ids.contains(id)) {
        let key = schema::closed_offer_key(*gone);
        put(document, &ROOT, &key, true);
    }
    for TaskOffer {
        offer_id, declined, ..
    } in offers
    {
        if let Some(refusal) = declined {
            let refusal = ResponsibilityCodec::encode_refusal(refusal);
            let key = schema::closed_offer_key(*offer_id);
            put(document, &ROOT, &key, refusal);
        }
    }
}

/// Replaces it as a whole, like the due date.
fn write_substitute(document: &mut AutoCommit, entry: &ObjId, substitute: Option<Substitute>) {
    if substitute_in(document, entry) == substitute {
        return;
    }
    match substitute {
        Some(Substitute {
            number, assignee, ..
        }) => {
            let map = new_map(document, entry, schema::SUBSTITUTE);
            put(document, &map, schema::NUMBER, number.to_string());
            if let Some(assignee) = assignee {
                put(document, &map, schema::ASSIGNEE, assignee.to_string());
            }
        }
        None => delete(document, entry, schema::SUBSTITUTE),
    }
}

fn write_persons(document: &mut AutoCommit, entry: &ObjId, person_ids: &BTreeSet<MemberId>) {
    let stored = persons_in(document, entry);
    if stored == *person_ids {
        return;
    }
    let persons = map_in(document, entry, schema::PERSONS);
    for removed in stored.difference(person_ids) {
        delete(document, &persons, &removed.to_string());
    }
    for added in person_ids.difference(&stored) {
        put(document, &persons, &added.to_string(), true);
    }
}

/// Each completion has a key of its own device, so that two devices never
/// overwrite each other. What this app cannot read stays.
fn write_completions(document: &mut AutoCommit, entry: &ObjId, completions: &[Completion]) {
    let stored = completions_in(document, entry);
    if stored == completions {
        return;
    }
    let by_key = |completions: &[Completion]| -> BTreeMap<String, Completion> {
        let completions = completions.iter();
        completions
            .map(|completion| (CompletionCodec::encode_key(completion), completion.clone()))
            .collect()
    };
    let (stored, wanted) = (by_key(&stored), by_key(completions));
    let map = map_in(document, entry, schema::COMPLETIONS);
    for key in stored.keys().filter(|key| !wanted.contains_key(*key)) {
        delete(document, &map, key);
    }
    for (key, completion) in &wanted {
        if stored.get(key) != Some(completion) {
            let done = new_map(document, &map, key);
            put(document, &done, schema::AT, completion.at.unix_millis);
            put(document, &done, schema::ON, completion.on.to_string());
            put(
                document,
                &done,
                schema::BY,
                completion.completed_by.to_string(),
            );
            if let Some(due) = completion.due {
                put(document, &done, schema::DUE, due.to_string());
            }
            if !completion.next_steps.is_empty() {
                let steps = NextStepCodec::encode(&completion.next_steps);
                put(document, &done, schema::NEXT_STEPS, steps);
            }
            if let Some(answer) = &completion.answer {
                let answer = QuestionCodec::encode_answer(answer);
                put(document, &done, schema::ANSWER, answer);
            }
        }
    }
}

/// Older apps cannot take over the area any more: they would do the task
/// without anything following.
fn write_next_steps(document: &mut AutoCommit, entry: &ObjId, steps: &[NextStep]) {
    if next_steps_in(document, entry) != steps {
        SchemaVersionUpdate::raise(document);
        let steps = (!steps.is_empty()).then(|| NextStepCodec::encode(steps));
        put_or_delete(document, entry, schema::NEXT_STEPS, steps);
    }
}

/// The same reason as for the steps. One that this app cannot read stays unless
/// it gets another one.
fn write_question(document: &mut AutoCommit, entry: &ObjId, question: Option<&Question>) {
    if question_in(document, entry).flatten().as_ref() != question {
        SchemaVersionUpdate::raise(document);
        let question = question.map(QuestionCodec::encode);
        put_or_delete(document, entry, schema::QUESTION, question);
    }
}

/// Replaces the due date as a whole: the date of one device and the time of
/// another must not come together.
fn write_due(document: &mut AutoCommit, entry: &ObjId, due: Option<&TaskDue>) {
    let stored = due_in(document, entry);
    match (due, stored) {
        (Some(due), StoredDue::Readable(stored)) if *due == stored => {}
        (Some(due), _) => {
            let map = new_map(document, entry, schema::DUE);
            for (key, value) in TaskDueCodec::encode(due) {
                put(document, &map, key, value);
            }
        }
        (None, StoredDue::Readable(_)) => delete(document, entry, schema::DUE),
        (None, StoredDue::Missing | StoredDue::Unreadable) => {}
    }
}

fn task_in(
    document: &AutoCommit,
    entry: &ObjId,
    task_id: TaskId,
    visibility: Visibility,
) -> Option<TaskEntry> {
    let due = due_in(document, entry);
    // A private task is always mine, whatever else its entry says.
    let assignment = match visibility {
        Visibility::Shared => assignment_in(document, entry),
        Visibility::Private => older_assignment_in(document, entry),
    };
    let question = question_in(document, entry);
    Some(TaskEntry {
        has_unreadable_question: question.is_none(),
        responsibility: None,
        is_ended: false,
        has_unreadable_due: due == StoredDue::Unreadable,
        task: Task {
            task_id,
            title: text(document, entry, schema::TITLE)?,
            responsibility_id: assignment.responsibility_id,
            assignee: assignment.assignee,
            assignment_id: assignment.assignment_id,
            substitute: assignment.substitute,
            // Nobody is asked about something private.
            offers: match visibility {
                Visibility::Shared => offers_in(document, entry, schema::OFFER),
                Visibility::Private => Vec::new(),
            },
            notes: notes_in(document, entry),
            person_ids: persons_in(document, entry),
            due: match due {
                StoredDue::Readable(due) => Some(due),
                StoredDue::Missing | StoredDue::Unreadable => None,
            },
            open_number: open_number_in(document, entry),
            completions: completions_in(document, entry),
            question: question.flatten(),
            next_steps: next_steps_in(document, entry),
            last_date: None,
            origin: None,
            gift_for: None,
            created_at: Timestamp {
                unix_millis: number(document, entry, schema::CREATED_AT).unwrap_or_default(),
            },
            trashed_at: trashed_at_in(document, entry),
        },
        visibility,
    })
}

/// What the new fields say that this app cannot read is nobody, not whoever
/// had the task before.
fn assignment_in(document: &AutoCommit, entry: &ObjId) -> Assignment {
    let is_there = |key: &str| matches!(document.get(entry, key), Ok(Some(_)));
    if !NEW_ASSIGNMENT.iter().any(|key| is_there(key)) {
        return older_assignment_in(document, entry);
    }
    let [responsibility_id, assigned, stand_in] =
        NEW_ASSIGNMENT.map(|key| text(document, entry, key));
    let responsibility_id = responsibility_id.and_then(|id| ResponsibilityId::parse(&id));
    let assigned = assigned.filter(|_| responsibility_id.is_none());
    let assigned = assigned.and_then(|text| TaskAssignmentCodec::decode_assignee(&text));
    Assignment {
        responsibility_id,
        assignment_id: assigned.map(|(assignment_id, _)| assignment_id),
        assignee: assigned.and_then(|(_, assignee)| assignee),
        substitute: stand_in.and_then(|text| TaskAssignmentCodec::decode_substitute(&text)),
    }
}

fn older_assignment_in(document: &AutoCommit, entry: &ObjId) -> Assignment {
    Assignment {
        assignee: assignee_in(document, entry),
        substitute: substitute_in(document, entry),
        ..Assignment::default()
    }
}

fn assignee_in(document: &AutoCommit, entry: &ObjId) -> Option<MemberId> {
    MemberId::parse(&text(document, entry, schema::ASSIGNEE)?)
}

/// `None` if it is broken: then the assignee of the task counts.
fn substitute_in(document: &AutoCommit, entry: &ObjId) -> Option<Substitute> {
    let map = child(document, entry, schema::SUBSTITUTE)?;
    let has_assignee = document.keys(&map).any(|key| key == schema::ASSIGNEE);
    let assignee = assignee_in(document, &map);
    (assignee.is_some() == has_assignee).then_some(Substitute {
        number: decode_number(&text(document, &map, schema::NUMBER)?)?,
        assignee,
        assignment_id: None,
    })
}

/// The one that counts comes first. Those that are closed are left out.
pub(crate) fn offers_in(document: &AutoCommit, entry: &ObjId, key: &str) -> Vec<TaskOffer> {
    let (counting, others) = read_all(document, entry, key, |text| {
        let offer = TaskOfferCodec::decode(text)?;
        let declined = match closing_in(document, &offer) {
            Closing::Open => None,
            Closing::Declined(refusal) => Some(refusal),
            Closing::Closed => return None,
        };
        Some(TaskOffer { declined, ..offer })
    });
    counting.into_iter().chain(others).collect()
}

/// What became of an offer.
enum Closing {
    Open,
    Declined(Refusal),
    Closed,
}

fn closing_in(document: &AutoCommit, offer: &TaskOffer) -> Closing {
    let key = schema::closed_offer_key(offer.offer_id);
    if !matches!(document.get(ROOT, &key), Ok(Some(_))) {
        return Closing::Open;
    }
    let refusal = text(document, &ROOT, &key);
    let refusal = refusal.and_then(|text| ResponsibilityCodec::decode_refusal(&text));
    refusal.map_or(Closing::Closed, Closing::Declined)
}

fn notes_in(document: &AutoCommit, entry: &ObjId) -> String {
    shorten(long_text(document, entry, schema::NOTES))
}

/// Those that cannot be read lead to nothing.
fn next_steps_in(document: &AutoCommit, entry: &ObjId) -> Vec<NextStep> {
    let steps = text(document, entry, schema::NEXT_STEPS);
    let steps = steps.and_then(|text| NextStepCodec::decode(&text));
    steps.unwrap_or_default()
}

/// `None` if it cannot be read, `Some(None)` if nothing is asked.
fn question_in(document: &AutoCommit, entry: &ObjId) -> Option<Option<Question>> {
    if !matches!(document.get(entry, schema::QUESTION), Ok(Some(_))) {
        return Some(None);
    }
    let text = text(document, entry, schema::QUESTION)?;
    QuestionCodec::decode(&text).map(Some)
}

fn open_number_in(document: &AutoCommit, entry: &ObjId) -> Option<u32> {
    decode_number(&text(document, entry, schema::NUMBER)?)
}

fn trashed_at_in(document: &AutoCommit, entry: &ObjId) -> Option<Timestamp> {
    let unix_millis = number(document, entry, schema::TRASHED_AT)?;
    Some(Timestamp { unix_millis })
}

fn persons_in(document: &AutoCommit, entry: &ObjId) -> BTreeSet<MemberId> {
    let Some(persons) = child(document, entry, schema::PERSONS) else {
        return BTreeSet::new();
    };
    document
        .keys(&persons)
        .filter(|key| scalar(document, &persons, key) == Some(true.into()))
        .filter_map(|person_id| MemberId::parse(&person_id))
        .collect()
}

fn due_in(document: &AutoCommit, entry: &ObjId) -> StoredDue {
    if !matches!(document.get(entry, schema::DUE), Ok(Some(_))) {
        return StoredDue::Missing;
    }
    child(document, entry, schema::DUE)
        .and_then(|map| {
            let keys = document.keys(&map);
            let fields = keys.map(|key| Some((key.clone(), text(document, &map, &key)?)));
            TaskDueCodec::decode(&fields.collect::<Option<_>>()?)
        })
        .map_or(StoredDue::Unreadable, StoredDue::Readable)
}

/// Occurrences are counted from 1.
fn decode_number(number: &str) -> Option<u32> {
    number.parse().ok().filter(|&number| number > 0)
}

fn completions_in(document: &AutoCommit, entry: &ObjId) -> Vec<Completion> {
    let Some(map) = child(document, entry, schema::COMPLETIONS) else {
        return Vec::new();
    };
    let mut completions: Vec<_> = document
        .keys(&map)
        .filter_map(|key| decode_completion(document, &map, &key))
        .collect();
    completions.sort_by_key(|completion| (completion.number, completion.device_id));
    completions
}

/// `None` if it is broken: then it does not count.
fn decode_completion(document: &AutoCommit, map: &ObjId, key: &str) -> Option<Completion> {
    let (occurrence, device_id) = CompletionCodec::decode_key(key)?;
    let done = child(document, map, key)?;
    let next_steps = text(document, &done, schema::NEXT_STEPS);
    let next_steps = next_steps.map(|text| NextStepCodec::decode(&text));
    let answer = text(document, &done, schema::ANSWER);
    let answer = answer.map(|text| QuestionCodec::decode_answer(&text));
    if next_steps == Some(None) || answer == Some(None) {
        return None;
    }
    Some(Completion {
        number: occurrence,
        device_id,
        at: Timestamp {
            unix_millis: number(document, &done, schema::AT)?,
        },
        on: text(document, &done, schema::ON)?.parse().ok()?,
        completed_by: MemberId::parse(&text(document, &done, schema::BY)?)?,
        due: text(document, &done, schema::DUE).and_then(|due| due.parse().ok()),
        answer: answer.flatten(),
        next_steps: next_steps.flatten().unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use jiff::civil::{Weekday, date, time};

    use super::*;
    use crate::{
        household::DeviceId,
        household_document_mapper::{HouseholdDocumentMapper, test_data::*},
        next_step::test_data::after_listing,
        question::{
            Answer,
            test_data::{new_size, shoes_fit},
        },
        task::{DueTime, Recurrence, Rhythm, test_data::completion},
        task_draft::test_data::task_entry,
        task_offer::test_data::task_offer,
    };

    type Mapper = TaskDocumentMapper;

    const ALEX: MemberId = MemberId::from_bytes([1; 16]);
    const ROBIN: MemberId = MemberId::from_bytes([2; 16]);

    fn family() -> AreaDocument {
        founding_documents().remove(0)
    }

    fn fork(area: &mut AreaDocument) -> AreaDocument {
        AreaDocument {
            area_id: area.area_id,
            document: area.document.fork(),
        }
    }

    fn fork_of(area: &AreaDocument) -> AreaDocument {
        fork(&mut area.clone())
    }

    fn task(number: u8) -> Task {
        task_entry(number, Visibility::Shared).task
    }

    fn tasks(area: &AreaDocument) -> Vec<Task> {
        let entries = Mapper::list(area, Visibility::Shared).into_iter();
        entries.map(|entry| entry.task).collect()
    }

    /// Merges in both directions, which must come to the same.
    fn tasks_after_merge(mut one: AreaDocument, mut other: AreaDocument) -> Vec<Task> {
        let mut turned = fork(&mut other);
        turned.document.merge(&mut one.document).unwrap();
        one.document.merge(&mut other.document).unwrap();
        assert_eq!(tasks(&turned), tasks(&one));
        tasks(&one)
    }

    fn entry_of(area: &AreaDocument, number: u8) -> ObjId {
        let field = schema::task_key(TaskId::from_bytes([number; 16]));
        child(&area.document, &ROOT, &field).unwrap()
    }

    fn berlin(hour: i8) -> Option<DueTime> {
        Some(DueTime {
            time: time(hour, 30, 0, 0),
            time_zone: "Europe/Berlin".into(),
        })
    }

    fn due(day: i8, time: Option<DueTime>, rhythm: Option<Rhythm>) -> Option<TaskDue> {
        Some(TaskDue {
            lead_days: 0,
            number: 3,
            date: date(2026, 12, day),
            rhythm_date: date(2026, 12, 22),
            time,
            recurrence: rhythm.map(|rhythm| Recurrence {
                start: date(2026, 12, 1),
                every: NonZeroU16::new(2).unwrap(),
                rhythm,
            }),
        })
    }

    fn done(number: u32) -> Completion {
        Completion {
            due: (number > 1).then_some(date(2026, 12, 20)),
            ..completion(number, date(2026, 12, 24))
        }
    }

    #[test]
    fn tasks_are_read_as_they_were_written() {
        let weeks = Rhythm::Weeks {
            weekdays: vec![Weekday::Thursday, Weekday::Monday, Weekday::Sunday],
        };
        let mut area = family();
        let mut expected = Vec::new();
        for (number, due) in (1..).zip([
            None,
            due(24, None, None),
            due(24, berlin(17), None),
            due(24, None, Some(Rhythm::Days)),
            due(24, berlin(8), Some(weeks)),
            due(24, None, Some(Rhythm::Months)),
            due(24, None, Some(Rhythm::Years)),
            due(24, None, Some(Rhythm::Years)).map(|due| TaskDue {
                lead_days: 14,
                ..due
            }),
        ]) {
            let task = Task {
                due,
                completions: (1..u32::from(number)).map(done).collect(),
                assignee: (number % 2 == 0).then_some(ALEX),
                open_number: (number > 5).then_some(number.into()),
                substitute: (number > 1).then(|| Substitute {
                    number: number.into(),
                    assignee: (number % 3 == 0).then_some(ALEX),
                    assignment_id: None,
                }),
                person_ids: (1..number)
                    .map(|id| MemberId::from_bytes([id; 16]))
                    .collect(),
                ..task(number)
            };
            area = Mapper::write(area, &task);
            expected.push(task);
        }
        let entries = Mapper::list(&area, Visibility::Private);
        assert!(
            entries.iter().all(|entry| {
                entry.visibility == Visibility::Private && !entry.has_unreadable_due
            })
        );
        assert_eq!(tasks(&area), expected);
        // The rest of the household is untouched.
        let before = HouseholdDocumentMapper::read_household(&[family()]);
        assert_eq!(HouseholdDocumentMapper::read_household(&[area]), before);
    }

    #[test]
    fn a_substitute_is_replaced_as_a_whole_and_ignored_if_broken() {
        let with = |number, assignee| Task {
            substitute: Some(Substitute {
                number,
                assignee,
                assignment_id: None,
            }),
            ..task(1)
        };
        let robin = MemberId::from_bytes([9; 16]);
        let mut area = Mapper::write(family(), &with(1, Some(ALEX)));
        let mut other = fork(&mut area);
        area = Mapper::write(area, &with(2, None));
        other = Mapper::write(other, &with(3, Some(robin)));
        let merged = tasks_after_merge(area, other).remove(0);
        assert!([with(2, None), with(3, Some(robin))].contains(&merged));

        for (key, value) in [(schema::NUMBER, "0"), (schema::ASSIGNEE, "somebody")] {
            let mut area = Mapper::write(family(), &with(1, Some(ALEX)));
            let entry = entry_of(&area, 1);
            let map = child(&area.document, &entry, schema::SUBSTITUTE).unwrap();
            put(&mut area.document, &map, key, value);
            assert_eq!(tasks(&area), [task(1)]);
            let area = Mapper::write(area, &with(2, None));
            assert_eq!(tasks(&area), [with(2, None)]);
            assert_eq!(tasks(&Mapper::write(area, &task(1))), [task(1)]);
        }
    }

    const DRAWN: AssignmentId = AssignmentId::from_bytes([3; 16]);

    /// Each way of saying who takes care of a task that older apps do not know.
    fn newer_tasks() -> [Task; 5] {
        let shoes = Some(ResponsibilityId::from_bytes([4; 16]));
        let substitute = |assignment_id| {
            Some(Substitute {
                number: 2,
                assignee: Some(ROBIN),
                assignment_id,
            })
        };
        let linked = Task {
            responsibility_id: shoes,
            ..task(1)
        };
        let assigned = Task {
            assignee: Some(ALEX),
            assignment_id: Some(DRAWN),
            ..task(1)
        };
        [
            linked.clone(),
            Task {
                substitute: substitute(None),
                ..linked
            },
            assigned.clone(),
            Task {
                substitute: substitute(Some(DRAWN)),
                ..assigned.clone()
            },
            Task {
                assignee: None,
                ..assigned
            },
        ]
    }

    fn older_task() -> Task {
        Task {
            assignee: Some(ALEX),
            substitute: Some(Substitute {
                number: 5,
                assignee: None,
                assignment_id: None,
            }),
            ..task(1)
        }
    }

    #[test]
    fn who_takes_care_can_be_said_in_both_ways() {
        let version = |area: &AreaDocument| number(&area.document, &ROOT, schema::SCHEMA);
        let mut area = Mapper::write(family(), &older_task());
        assert_eq!(version(&area), Some(0), "older apps can go on");
        for task in newer_tasks() {
            let new = Mapper::write(family(), &task);
            assert_eq!((tasks(&new), version(&new)), (vec![task.clone()], Some(1)));
            area = Mapper::write(area, &task);
            assert_eq!(tasks(&area), std::slice::from_ref(&task));
            let mut area = Mapper::write(area.clone(), &older_task());
            assert_eq!(tasks(&area), [older_task()]);
            area = Mapper::write(area, &task);
            let before = area.document.get_heads();
            let mut area = Mapper::write(area, &task);
            assert_eq!(area.document.get_heads(), before, "nothing new");
        }
    }

    #[test]
    fn what_an_older_app_writes_meanwhile_does_not_count() {
        let start = Mapper::write(family(), &task(1));
        for task in newer_tasks() {
            let new = Mapper::write(fork_of(&start), &task);
            let older = Mapper::write(fork_of(&start), &older_task());
            assert_eq!(tasks_after_merge(new, older), [task]);
        }
    }

    #[test]
    fn what_nobody_can_read_leaves_the_task_open() {
        for key in NEW_ASSIGNMENT {
            for value in ["?", "{}"] {
                let mut area = Mapper::write(family(), &older_task());
                let entry = entry_of(&area, 1);
                put(&mut area.document, &entry, key, value);
                assert_eq!(tasks(&area), [task(1)], "{key}");
                // And it stays so if something else is changed.
                let renamed = Task {
                    title: "Boots".into(),
                    ..task(1)
                };
                area = Mapper::write(area, &renamed);
                assert_eq!(tasks(&area), [renamed], "{key}");
            }
        }
    }

    fn refusal() -> Refusal {
        Refusal {
            at: Timestamp { unix_millis: 5 },
            note: "Not today".into(),
        }
    }

    fn offered(offers: Vec<TaskOffer>) -> Task {
        Task { offers, ..task(1) }
    }

    #[test]
    fn an_offer_is_kept_with_its_answer_and_closed_when_it_goes() {
        let declined = TaskOffer {
            declined: Some(refusal()),
            ..task_offer(1)
        };
        let mut area = Mapper::write(family(), &task(1));
        let version = |area: &AreaDocument| number(&area.document, &ROOT, schema::SCHEMA);
        assert_eq!(version(&area), Some(0));
        for offers in [
            vec![task_offer(1)],
            vec![declined],
            vec![task_offer(2)],
            vec![],
        ] {
            area = Mapper::write(area, &offered(offers.clone()));
            assert_eq!(tasks(&area), [offered(offers.clone())]);
            assert_eq!(version(&area), Some(1), "older apps cannot go on");
            let before = area.document.get_heads();
            area = Mapper::write(area, &offered(offers));
            assert_eq!(area.document.get_heads(), before, "nothing new");
        }
        // Whoever writes a closed one again, it does not count any more.
        for closed in [1, 2] {
            let entry = entry_of(&area, 1);
            let offer = TaskOfferCodec::encode(&task_offer(closed));
            put(&mut area.document, &entry, schema::OFFER, offer);
            assert_eq!(tasks(&area), [task(1)]);
        }
    }

    #[test]
    fn an_offer_is_known_for_good() {
        let area = Mapper::write(family(), &offered(vec![task_offer(1)]));
        let knows = |area: &AreaDocument, number| {
            let task = tasks(area).remove(0);
            Mapper::knows_offer(area, &task, task_offer(number).offer_id)
        };
        assert!(knows(&area, 1));
        assert!(!knows(&area, 2));
        let area = Mapper::write(area, &task(1));
        assert!(knows(&area, 1), "also if it was taken back");
    }

    #[test]
    fn offers_made_at_the_same_time_are_all_known() {
        let mut area = Mapper::write(family(), &task(1));
        let other = Mapper::write(fork(&mut area), &offered(vec![task_offer(2)]));
        let area = Mapper::write(area, &offered(vec![task_offer(1)]));
        let mut merged = fork_of(&area);
        merged.document.merge(&mut other.document.clone()).unwrap();
        let both = tasks_after_merge(area, other).remove(0);
        assert_eq!(both.offers.len(), 2);
        assert_ne!(both.offers[0], both.offers[1]);
        // One of them is declined, then both go.
        for at in [0, 1] {
            let mut answered = both.clone();
            answered.offers[at].declined = Some(refusal());
            let area = Mapper::write(fork_of(&merged), &answered);
            assert_eq!(tasks(&area), [answered]);
            assert_eq!(tasks(&Mapper::write(area, &task(1))), [task(1)]);
        }
    }

    #[test]
    fn an_answer_does_not_touch_a_newer_offer() {
        let mut area = Mapper::write(family(), &offered(vec![task_offer(1)]));
        let declined = TaskOffer {
            declined: Some(refusal()),
            ..task_offer(1)
        };
        let other = Mapper::write(fork(&mut area), &offered(vec![declined]));
        let area = Mapper::write(area, &offered(vec![task_offer(2)]));
        let merged = tasks_after_merge(area, other);
        assert_eq!(merged, [offered(vec![task_offer(2)])]);
    }

    #[test]
    fn nobody_is_asked_about_a_private_task() {
        let area = Mapper::write(family(), &offered(vec![task_offer(1)]));
        let listed = Mapper::list(&area, Visibility::Private);
        assert_eq!(listed[0].task.offers, []);
    }

    #[test]
    fn several_can_write_in_the_notes() {
        let with = |notes: &str| Task {
            notes: notes.into(),
            ..task(1)
        };
        let mut area = Mapper::write(family(), &with("Size 31"));
        let other = Mapper::write(fork(&mut area), &with("Size 31, blue"));
        let area = Mapper::write(area, &with("Boots, size 31"));
        assert_eq!(
            tasks_after_merge(area, other),
            [with("Boots, size 31, blue")]
        );
    }

    #[test]
    fn a_private_task_belongs_to_no_responsibility() {
        let mut area = Mapper::write(family(), &older_task());
        let entry = entry_of(&area, 1);
        let shoes = ResponsibilityId::from_bytes([4; 16]).to_string();
        put(&mut area.document, &entry, schema::RESPONSIBILITY_ID, shoes);
        let listed = Mapper::list(&area, Visibility::Private);
        assert_eq!(listed[0].task, older_task());
    }

    #[test]
    fn everything_but_the_creation_can_be_changed_and_taken_away() {
        let full = Task {
            title: "Buy boots".into(),
            assignee: Some(ROBIN),
            person_ids: BTreeSet::from([ALEX, ROBIN]),
            due: due(24, berlin(17), None),
            completions: vec![done(1), done(2)],
            ..task(1)
        };
        let fewer = Task {
            completions: vec![done(2)],
            person_ids: BTreeSet::from([ROBIN]),
            due: due(25, None, None),
            ..full.clone()
        };
        let mut area = family();
        for task in [task(1), full, fewer, task(1)] {
            area = Mapper::write(area, &task);
            assert_eq!(tasks(&area), [task]);
        }
    }

    #[test]
    fn writing_the_same_again_changes_nothing() {
        let task = Task {
            assignee: Some(ALEX),
            person_ids: BTreeSet::from([ROBIN]),
            due: due(24, berlin(17), Some(Rhythm::Days)),
            completions: vec![done(1)],
            ..task(1)
        };
        let mut area = Mapper::write(family(), &task);
        let before = area.document.get_heads();
        let mut area = Mapper::write(area, &task);
        assert_eq!(area.document.get_heads(), before);
    }

    #[test]
    fn first_tasks_created_on_two_devices_are_both_kept() {
        let mut area = family();
        let other = Mapper::write(fork(&mut area), &task(2));
        let area = Mapper::write(area, &task(1));
        assert_eq!(tasks_after_merge(area, other), [task(1), task(2)]);
    }

    #[test]
    fn different_changes_made_on_two_devices_are_both_kept() {
        let mut area = Mapper::write(family(), &task(1));
        let other = Task {
            title: "Buy boots".into(),
            person_ids: BTreeSet::from([ALEX]),
            ..task(1)
        };
        let other = Mapper::write(fork(&mut area), &other);
        let mine = Task {
            assignee: Some(ROBIN),
            person_ids: BTreeSet::from([ROBIN]),
            ..task(1)
        };
        let area = Mapper::write(area, &mine);
        let both = Task {
            title: "Buy boots".into(),
            assignee: Some(ROBIN),
            person_ids: BTreeSet::from([ALEX, ROBIN]),
            ..task(1)
        };
        assert_eq!(tasks_after_merge(area, other), [both]);
    }

    #[test]
    fn a_date_never_comes_together_with_the_time_of_another_device() {
        let with = |due| Task { due, ..task(1) };
        let before = with(due(20, berlin(8), None));
        let (mine, other) = (with(due(24, None, None)), with(due(20, berlin(17), None)));
        let mut area = Mapper::write(family(), &before);
        let changed = Mapper::write(fork(&mut area), &other);
        let area = Mapper::write(area, &mine);
        let merged = tasks_after_merge(area, changed);
        assert!(merged == [mine] || merged == [other], "{merged:?}");
    }

    #[test]
    fn a_task_in_the_trash_stays_there_whatever_another_device_changes() {
        let mut area = Mapper::write(family(), &task(1));
        let changed = Task {
            title: "Buy boots".into(),
            ..task(1)
        };
        let other = Mapper::write(fork(&mut area), &changed);
        let trashed = Task {
            trashed_at: Some(Timestamp { unix_millis: 9 }),
            ..task(1)
        };
        let mut area = Mapper::write(area, &trashed);
        let both = Task {
            trashed_at: trashed.trashed_at,
            ..changed.clone()
        };
        assert_eq!(tasks_after_merge(fork(&mut area), fork_of(&other)), [both]);
        // Brought back, it has the change.
        area.document.merge(&mut fork_of(&other).document).unwrap();
        assert_eq!(tasks(&Mapper::write(area, &changed)), [changed]);
    }

    #[test]
    fn broken_entries_of_another_device_do_not_hide_the_others() {
        let mut area = Mapper::write(family(), &task(1));
        let document = &mut area.document;
        put(document, &ROOT, "task:no id", "text");
        put(
            document,
            &ROOT,
            &schema::task_key(TaskId::from_bytes([2; 16])),
            1,
        );
        // Without a title there is nothing to show.
        new_map(
            document,
            &ROOT,
            &schema::task_key(TaskId::from_bytes([3; 16])),
        );
        let entry = entry_of(&area, 1);
        let document = &mut area.document;
        put(document, &entry, schema::ASSIGNEE, "nobody");
        put(document, &entry, schema::CREATED_AT, "early");
        let persons = child(document, &entry, schema::PERSONS).unwrap();
        put(document, &persons, "no id", true);
        // Only `true` means that the task is for somebody.
        put(document, &persons, &ALEX.to_string(), false);
        let expected = Task {
            created_at: Timestamp { unix_millis: 0 },
            ..task(1)
        };
        assert_eq!(tasks(&area), std::slice::from_ref(&expected));
        // Writing the task leaves what this app cannot read.
        let before = area.document.get_heads();
        let mut area = Mapper::write(area, &expected);
        assert_eq!(area.document.get_heads(), before);
    }

    #[test]
    fn a_due_date_this_app_cannot_read_is_reported_and_stays_until_there_is_a_new_one() {
        let weekly = [
            (schema::NUMBER, "1"),
            (schema::RHYTHM_DATE, "2026-12-24"),
            (schema::DATE, "2026-12-24"),
            (schema::START, "2026-12-01"),
            (schema::EVERY, "1"),
            (schema::RHYTHM, "weeks"),
            (schema::WEEKDAYS, "14"),
        ];
        let broken = [
            (schema::NUMBER, "0"),
            (schema::NUMBER, "first"),
            (schema::RHYTHM_DATE, "Christmas"),
            (schema::DATE, "Christmas"),
            (schema::START, "early"),
            (schema::EVERY, "0"),
            (schema::RHYTHM, "moons"),
            (schema::WEEKDAYS, "18"),
            (schema::WEEKDAYS, "x"),
            (schema::WEEKDAYS, ""),
            (schema::TIME, "17:30:00"),
            ("season", "winter"),
        ];
        let write = |extra: Option<(&str, &str)>| {
            let mut area = Mapper::write(family(), &task(1));
            let entry = entry_of(&area, 1);
            let map = new_map(&mut area.document, &entry, schema::DUE);
            for (key, value) in weekly.into_iter().chain(extra) {
                put(&mut area.document, &map, key, value);
            }
            area
        };
        let intact = Mapper::list(&write(None), Visibility::Shared);
        assert!(!intact[0].has_unreadable_due);
        assert!(intact[0].task.due.is_some());

        for (key, value) in broken {
            let mut area = write(Some((key, value)));
            let entries = Mapper::list(&area, Visibility::Shared);
            assert!(entries[0].has_unreadable_due, "{key}: {value}");
            assert_eq!(entries[0].task, task(1));

            let heads = area.document.get_heads();
            let mut area = Mapper::write(area, &task(1));
            assert_eq!(area.document.get_heads(), heads);

            let dated = Task {
                due: due(24, None, None),
                ..task(1)
            };
            let area = Mapper::write(area, &dated);
            let entries = Mapper::list(&area, Visibility::Shared);
            assert!(!entries[0].has_unreadable_due);
            assert_eq!(entries[0].task, dated);
        }
    }

    #[test]
    fn older_apps_leave_an_area_alone_in_which_something_follows() {
        let version = |area: &AreaDocument| number(&area.document, &ROOT, schema::SCHEMA);
        let area = Mapper::write(family(), &task(1));
        assert_eq!(version(&area), Some(0));
        let with_steps = Task {
            next_steps: after_listing(),
            ..task(1)
        };
        let area = Mapper::write(area, &with_steps);
        assert_eq!((tasks(&area), version(&area)), (vec![with_steps], Some(1)));
        let area = Mapper::write(area, &task(1));
        assert_eq!(tasks(&area), [task(1)]);
        let area = Mapper::write(family(), &task(1));
        let mut asking = Task {
            question: Some(shoes_fit()),
            ..task(1)
        };
        asking.completions = vec![Completion {
            answer: Some(new_size("31")),
            ..done(1)
        }];
        let area = Mapper::write(area, &asking);
        assert_eq!((tasks(&area), version(&area)), (vec![asking], Some(1)));
        let area = Mapper::write(area, &task(1));
        assert_eq!(tasks(&area), [task(1)]);
    }

    #[test]
    fn a_question_of_a_newer_app_is_kept_but_cannot_be_answered() {
        let mut area = Mapper::write(family(), &task(1));
        let entry = entry_of(&area, 1);
        put(&mut area.document, &entry, schema::QUESTION, "how much?");
        let found = Mapper::list(&area, Visibility::Shared).remove(0);
        assert!(found.has_unreadable_question);
        assert_eq!(found.task, task(1));
        let area = Mapper::write(area, &task(1));
        let kept = text(&area.document, &entry, schema::QUESTION);
        assert_eq!(kept.as_deref(), Some("how much?"));
        // The same for the answer.
        let mut area = Mapper::write(area, &with_answer(Answer::Yes));
        let map = child(&area.document, &entry, schema::COMPLETIONS).unwrap();
        let key = CompletionCodec::encode_key(&done(1));
        let stored = child(&area.document, &map, &key).unwrap();
        put(&mut area.document, &stored, schema::ANSWER, "perhaps");
        assert_eq!(tasks(&area)[0].completions, []);
    }

    fn with_answer(answer: Answer) -> Task {
        Task {
            completions: vec![Completion {
                answer: Some(answer),
                ..done(1)
            }],
            ..task(1)
        }
    }

    #[test]
    fn a_due_date_that_is_no_map_cannot_be_read_either() {
        let mut area = Mapper::write(family(), &task(1));
        let entry = entry_of(&area, 1);
        put(&mut area.document, &entry, schema::DUE, "tomorrow");
        assert!(Mapper::list(&area, Visibility::Shared)[0].has_unreadable_due);
    }

    #[test]
    fn completions_of_two_devices_are_both_kept_and_undone_one_by_one() {
        let mut area = Mapper::write(family(), &task(1));
        let mine = done(1);
        let theirs = Completion {
            device_id: DeviceId::from_bytes([6; 16]),
            ..mine.clone()
        };
        let with = |completions| Task {
            completions,
            ..task(1)
        };
        let mut other = Mapper::write(fork(&mut area), &with(vec![theirs.clone()]));
        let mut area = Mapper::write(area, &with(vec![mine.clone()]));
        let both = tasks_after_merge(fork(&mut area), fork(&mut other));
        assert_eq!(both, [with(vec![mine, theirs.clone()])]);
        // Undone here while the other device did the same: it stays done.
        let area = Mapper::write(area, &with(vec![]));
        assert_eq!(tasks_after_merge(area, other), [with(vec![theirs])]);
    }

    #[test]
    fn broken_completions_of_another_device_do_not_count() {
        let device = done(1).device_id;
        let write = |key: &str, fields: &[(&str, &str)]| {
            let mut area = Mapper::write(family(), &task(1));
            let entry = entry_of(&area, 1);
            let document = &mut area.document;
            let map = child(document, &entry, schema::COMPLETIONS).unwrap();
            let done = new_map(document, &map, key);
            put(document, &done, schema::AT, 5);
            for (key, value) in fields {
                put(document, &done, key, *value);
            }
            put(document, &map, "7", "text");
            tasks(&area).remove(0).completions
        };
        let by = done(1).completed_by.to_string();
        let intact = [(schema::ON, "2026-12-24"), (schema::BY, by.as_str())];
        assert_eq!(write(&format!("1:{device}"), &intact), [done(1)]);
        for number in ["0", "-1", "+1", "01", "4294967296", ""] {
            assert_eq!(write(&format!("{number}:{device}"), &intact), []);
        }
        assert_eq!(write("1:no id", &intact), []);
        for broken in [
            &intact[..1],
            &intact[1..],
            &[intact[0], (schema::BY, "nobody")],
            &[intact[1], (schema::ON, "Christmas")],
        ] {
            assert_eq!(write(&format!("1:{device}"), broken), []);
        }
    }
}
