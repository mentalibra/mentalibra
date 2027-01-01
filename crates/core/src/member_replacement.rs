//! Lets a household go on with a person under a new identifier.

use automerge::{AutoCommit, ObjId, ROOT, ReadDoc};

use crate::{
    area_schema as schema,
    completion_codec::CompletionCodec,
    document_fields::{child, delete, new_map, put, scalar, text, values},
    follow_up_document_mapper::FollowUpDocumentMapper,
    household::{AreaDocument, Member, MemberId},
    next_step_codec::NextStepCodec,
    next_task_codec::NextTaskCodec,
    question_codec::QuestionCodec,
    responsibility_codec::ResponsibilityCodec,
    task_assignment_codec::TaskAssignmentCodec,
    task_offer_codec::TaskOfferCodec,
};

/// Writes another identifier wherever an area names a member.
///
/// It goes through a fixed list of places instead of looking for the text, so
/// that no title can change by accident. The device in the key of a completion
/// stays: with another one, two completions could become one.
#[derive(Debug)]
pub struct MemberReplacement;

impl MemberReplacement {
    /// `member` takes the place of the former one, with everything assigned to
    /// them. Where devices disagree, the value counts that the app shows. If
    /// they are in the household already, their name and settings stay.
    pub fn replace(mut area: AreaDocument, former: MemberId, member: &Member) -> AreaDocument {
        let mut renaming = Renaming {
            former,
            new: member.member_id,
            document: &mut area.document,
        };
        renaming.replace_member(&member.name);
        renaming.replace_value(&ROOT, schema::MEMBER_ID);
        renaming.replace_in_areas();
        renaming.replace_key(&ROOT, schema::REMINDERS);
        for key in renaming.keys(&ROOT) {
            renaming.replace_in_entry(&key);
        }
        area
    }
}

struct Renaming<'a> {
    former: MemberId,
    new: MemberId,
    document: &'a mut AutoCommit,
}

impl Renaming<'_> {
    fn keys(&self, map: &ObjId) -> Vec<String> {
        self.document.keys(map).collect()
    }

    /// A child that became a member has an entry as a cared-for person, too.
    /// That one goes, or the person would be there twice.
    fn replace_member(&mut self, name: &str) {
        delete(
            self.document,
            &ROOT,
            &format!("{}{}", schema::PERSON, self.former),
        );
        let Some(members) = child(self.document, &ROOT, schema::MEMBERS) else {
            return;
        };
        let (former, new) = (self.former.to_string(), self.new.to_string());
        if child(self.document, &members, &former).is_some() {
            delete(self.document, &members, &former);
            if child(self.document, &members, &new).is_none() {
                let entry = new_map(self.document, &members, &new);
                put(self.document, &entry, schema::NAME, name);
            }
        }
    }

    fn replace_in_areas(&mut self) {
        let Some(areas) = child(self.document, &ROOT, schema::AREAS) else {
            return;
        };
        for area_id in self.keys(&areas) {
            self.replace_in_child(&areas, &area_id, schema::MEMBER_ID);
        }
    }

    /// What stands at the root under `key`, if it is an entry that can name a
    /// member.
    fn replace_in_entry(&mut self, key: &str) {
        if key.starts_with(schema::BUSY) && key.ends_with(&format!(":{}", schema::MEMBER_ID)) {
            self.replace_value(&ROOT, key);
        } else if key.starts_with(schema::EVENT) || key.starts_with(schema::FEED) {
            let person = format!(":{}{}", schema::PERSON, self.former);
            if let Some(entry) = key.strip_suffix(&person) {
                self.replace_key(&ROOT, &format!("{entry}:{}", schema::PERSON));
            }
        } else if key.starts_with(schema::NEXT_TASK) {
            self.replace_in_next_task(key);
        } else if key.starts_with(schema::TASK) {
            self.replace_in_task(key);
        } else if key.starts_with(schema::SIZE) {
            self.replace_in_child(&ROOT, key, schema::MEMBER_ID);
        } else if key.starts_with(schema::ROUTINE) {
            self.replace_in_routine(key);
        } else if key.starts_with(schema::RESPONSIBILITY) {
            self.replace_in_responsibility(key);
        } else if key.starts_with(schema::RELIEF) {
            let (former, new) = (self.former, self.new);
            self.replace_texts(&ROOT, key, |text| {
                FollowUpDocumentMapper::replace_relief(text, former, new)
            });
        } else if key.starts_with(schema::LIST_ITEM)
            && let Some(item) = child(self.document, &ROOT, key)
        {
            self.replace_in_child(&item, schema::DONE, schema::BY);
        }
    }

    fn replace_in_task(&mut self, key: &str) {
        let Some(task) = child(self.document, &ROOT, key) else {
            return;
        };
        self.replace_value(&task, schema::ASSIGNEE);
        self.replace_in_child(&task, schema::SUBSTITUTE, schema::ASSIGNEE);
        let (former, new) = (self.former, self.new);
        for key in [schema::ASSIGNED, schema::STAND_IN] {
            self.replace_texts(&task, key, |text| {
                TaskAssignmentCodec::replace_member(text, former, new)
            });
        }
        self.replace_texts(&task, schema::OFFER, |text| {
            TaskOfferCodec::replace_member(text, former, new)
        });
        self.replace_questions(&task);
        if let Some(persons) = child(self.document, &task, schema::PERSONS) {
            self.replace_key(&persons, "");
        }
        if let Some(completions) = child(self.document, &task, schema::COMPLETIONS) {
            for completion in self.keys(&completions) {
                self.replace_in_child(&completions, &completion, schema::BY);
                if let Some(completion) = child(self.document, &completions, &completion) {
                    self.replace_questions(&completion);
                    self.replace_texts(&completion, schema::ANSWER, |text| {
                        QuestionCodec::replace_answer_member(text, former, new)
                    });
                }
            }
        }
    }

    /// Whoever is asked about, now or in something that follows.
    fn replace_questions(&mut self, map: &ObjId) {
        let (former, new) = (self.former, self.new);
        self.replace_texts(map, schema::QUESTION, |text| {
            QuestionCodec::replace_member(text, former, new)
        });
        self.replace_texts(map, schema::NEXT_STEPS, |text| {
            NextStepCodec::replace_member(text, former, new)
        });
    }

    /// Each part is a text of its own at the root.
    fn replace_in_next_task(&mut self, key: &str) {
        let (former, new) = (self.former, self.new);
        let field = key.strip_prefix(schema::NEXT_TASK);
        let Some((_, field)) = field.and_then(|key| key.split_once(':')) else {
            return;
        };
        if let Some(completion_key) = field.strip_prefix(schema::COMPLETION) {
            self.replace_texts(&ROOT, key, |text| {
                CompletionCodec::replace_member(completion_key, text, former, new)
            });
        } else if field == schema::OFFER {
            self.replace_texts(&ROOT, key, |text| {
                TaskOfferCodec::replace_member(text, former, new)
            });
        } else if field == schema::QUESTION {
            self.replace_texts(&ROOT, key, |text| {
                QuestionCodec::replace_member(text, former, new)
            });
        } else if field == schema::NEXT_STEPS {
            self.replace_texts(&ROOT, key, |text| {
                NextStepCodec::replace_member(text, former, new)
            });
        } else if [schema::PERSONS, schema::ASSIGNMENT, schema::DETACHED].contains(&field) {
            self.replace_texts(&ROOT, key, |text| {
                NextTaskCodec::replace_member(text, former, new)
            });
        }
    }

    fn replace_in_routine(&mut self, key: &str) {
        let Some(routine) = child(self.document, &ROOT, key) else {
            return;
        };
        for persons in [schema::MEMBERS, schema::PERSONS] {
            if let Some(persons) = child(self.document, &routine, persons) {
                self.replace_key(&persons, "");
            }
        }
    }

    /// Whoever owns a part or an offer is named inside a text there.
    fn replace_in_responsibility(&mut self, key: &str) {
        let Some(entry) = child(self.document, &ROOT, key) else {
            return;
        };
        if let Some(persons) = child(self.document, &entry, schema::PERSONS) {
            self.replace_key(&persons, "");
        }
        let (former, new) = (self.former, self.new);
        self.replace_texts(&entry, schema::OWNERS, |text| {
            ResponsibilityCodec::replace_owner(text, former, new)
        });
        self.replace_texts(&entry, schema::OFFER, |text| {
            ResponsibilityCodec::replace_offer_member(text, former, new)
        });
    }

    /// Changes every text under `key`, also those that lost. If there were
    /// several, somebody still has to choose, so there are as many afterwards,
    /// and the same one counts.
    fn replace_texts(&mut self, map: &ObjId, key: &str, replace: impl Fn(&str) -> Option<String>) {
        let before: Vec<String> = values(self.document, map, key)
            .filter_map(|(value, _)| value.as_str().map(Into::into))
            .collect();
        let after = before.iter().map(|text| replace(text));
        let after = after
            .zip(&before)
            .map(|(new, text)| new.unwrap_or_else(|| text.clone()));
        let after: Vec<_> = after.collect();
        if after == before {
            return;
        }
        let mut start = self.document.fork();
        for (position, text) in after.into_iter().enumerate() {
            let mut version = start.fork();
            // Of values written at the same time, the one after the most
            // changes counts.
            for step in 0..=position {
                put(&mut version, map, key, step.to_string());
            }
            put(&mut version, map, key, text);
            self.document
                .merge(&mut version)
                .expect("a copy always merges");
        }
    }

    fn replace_in_child(&mut self, parent: &ObjId, entry: &str, key: &str) {
        if let Some(entry) = child(self.document, parent, entry) {
            self.replace_value(&entry, key);
        }
    }

    fn replace_value(&mut self, map: &ObjId, key: &str) {
        if text(self.document, map, key) == Some(self.former.to_string()) {
            put(self.document, map, key, self.new.to_string());
        }
    }

    /// Moves the value under the key that begins with `prefix` and ends with
    /// the identifier. What the new member has there already counts more.
    fn replace_key(&mut self, map: &ObjId, prefix: &str) {
        let former = format!("{prefix}{}", self.former);
        if let Some(value) = scalar(self.document, map, &former) {
            delete(self.document, map, &former);
            let new = format!("{prefix}{}", self.new);
            if scalar(self.document, map, &new).is_none() {
                put(self.document, map, &new, value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use automerge::transaction::Transactable;
    use jiff::civil::date;

    use super::*;
    use crate::{
        busy_block_document_mapper::BusyBlockDocumentMapper,
        document_fields::map_in,
        event::{BusyBlock, BusyTime, Event, test_data as events},
        event_document_mapper::EventDocumentMapper,
        event_draft::{EventEntry, EventVisibility},
        feed::{Feed, test_data::feed},
        feed_document_mapper::FeedDocumentMapper,
        follow_up::ReliefAgreement,
        household::{AreaId, AssignmentId, BusyId, DoingId, ResponsibilityId, TaskId, Timestamp},
        household_document_mapper::{HouseholdDocumentMapper, test_data as households},
        list::{ItemDone, ListItem},
        list_document_mapper::ListDocumentMapper,
        list_draft::test_data as lists,
        next_step::{NextStep, TaskTemplate, test_data::template},
        next_task_document_mapper::NextTaskDocumentMapper,
        person::CaredForPerson,
        person_document_mapper::PersonDocumentMapper,
        question::{Answer, Question},
        reminder::{ReminderPreferences, USUAL_PREFERENCES},
        reminder_document_mapper::ReminderDocumentMapper,
        responsibility::{
            PartOwner, Responsibility, ResponsibilityOffer,
            test_data::{offer, owners, shoes},
        },
        responsibility_document_mapper::ResponsibilityDocumentMapper,
        routine::{
            Routine,
            test_data::{evening, step},
        },
        routine_document_mapper::RoutineDocumentMapper,
        size::{SizeEntry, SizeKind, test_data as sizes},
        size_document_mapper::SizeDocumentMapper,
        task::{Substitute, Task, test_data::completion},
        task_document_mapper::TaskDocumentMapper,
        task_draft::test_data::task_entry,
        task_offer::{TaskOffer, test_data::task_offer},
        visibility::Visibility,
    };

    const PARTNER: MemberId = MemberId::from_bytes([0xbb; 16]);
    const NEW: MemberId = MemberId::from_bytes([0xcc; 16]);

    fn former() -> MemberId {
        households::ids().member_id
    }

    fn new_member() -> Member {
        Member {
            member_id: NEW,
            name: "Alex".into(),
        }
    }

    fn task(by: MemberId) -> Task {
        Task {
            title: format!("Remember {}", former()),
            assignee: Some(by),
            person_ids: BTreeSet::from([by, PARTNER]),
            substitute: Some(Substitute {
                number: 2,
                assignee: Some(by),
                assignment_id: None,
            }),
            offers: vec![TaskOffer {
                from: Some(PARTNER),
                to: by,
                proposed_by: by,
                note: format!("\"{}\"", former()),
                ..task_offer(6)
            }],
            completions: vec![crate::task::Completion {
                completed_by: by,
                ..completion(1, date(2027, 1, 5))
            }],
            ..task_entry(21, Visibility::Shared).task
        }
    }

    fn item(by: MemberId) -> ListItem {
        ListItem {
            done: Some(ItemDone {
                at: Timestamp { unix_millis: 9 },
                by,
            }),
            ..lists::item(1, 22)
        }
    }

    fn event(by: MemberId) -> EventEntry {
        EventEntry {
            event: Event {
                person_ids: BTreeSet::from([by, PARTNER]),
                busy_id: None,
                ..events::full_event()
            },
            visibility: EventVisibility::Shared,
        }
    }

    fn calendar(by: MemberId) -> Feed {
        Feed {
            person_ids: BTreeSet::from([by, PARTNER]),
            ..feed()
        }
    }

    /// Something follows from it, and that was changed and done, too. It is
    /// there on its own as well, as if the first one had moved away.
    fn done_with_next(area: AreaDocument, by: MemberId) -> AreaDocument {
        let first = Task {
            task_id: TaskId::from_bytes([22; 16]),
            offers: Vec::new(),
            ..answered(by)
        };
        let area = TaskDocumentMapper::write(area, &first);
        let next = tasks_after(&area, "Buy shoes in 31");
        let changed = Task {
            task_id: next.task_id,
            person_ids: BTreeSet::from([by]),
            origin: next.origin,
            ..answered(by)
        };
        let area = TaskDocumentMapper::write(area, &changed);
        NextTaskDocumentMapper::detach(area, first.task_id)
    }

    /// Asks about the size of somebody, now and later, and was answered.
    fn answered(by: MemberId) -> Task {
        let ask = |on_new| Question::Size {
            person_id: by,
            kind: SizeKind::Shoes,
            on_new,
        };
        let buy = |number, question| {
            NextStep::CreateTask(TaskTemplate {
                question,
                ..template(number, "Buy shoes in {value}", 3)
            })
        };
        let steps = vec![buy(1, Some(ask(Vec::new()))), buy(2, None)];
        Task {
            question: Some(ask(steps.clone())),
            next_steps: steps.clone(),
            completions: vec![crate::task::Completion {
                answer: Some(Answer::NewSize {
                    person_id: by,
                    kind: SizeKind::Shoes,
                    value: "31".into(),
                }),
                next_steps: steps,
                ..task(by).completions.remove(0)
            }],
            ..task(by)
        }
    }

    fn tasks_after(area: &AreaDocument, title: &str) -> Task {
        let entries = TaskDocumentMapper::list(area, Visibility::Shared);
        let mut tasks = entries.into_iter().map(|entry| entry.task);
        tasks.find(|task| task.title == title).unwrap()
    }

    fn size(by: MemberId) -> SizeEntry {
        SizeEntry {
            person_id: by,
            ..sizes::entry(1)
        }
    }

    fn routine(by: MemberId) -> Routine {
        Routine {
            member_ids: BTreeSet::from([by, PARTNER]),
            person_ids: BTreeSet::from([by]),
            // Their identifiers would look like those of a member.
            steps: vec![step(0x55, "Read", 20)],
            ..evening()
        }
    }

    fn responsibility(by: MemberId) -> Responsibility {
        Responsibility {
            title: format!("Remember {}", former()),
            person_ids: BTreeSet::from([by, PARTNER]),
            owners: owners(9, PartOwner::Member(by), PartOwner::Member(PARTNER)),
            offer: Some(ResponsibilityOffer {
                from: Some(PARTNER),
                to: by,
                proposed_by: by,
                note: format!("\"{}\"", former()),
                ..offer(5)
            }),
            ..shoes()
        }
    }

    fn block(number: u8, by: MemberId) -> BusyBlock {
        BusyBlock {
            busy_id: BusyId::from_bytes([number; 16]),
            member_id: by,
            time: BusyTime::Days {
                first_day: events::DAY,
                last_day: events::DAY,
            },
            label: None,
        }
    }

    /// Every kind of entry that can name a person.
    fn full_family(by: MemberId, name: &str) -> AreaDocument {
        let area = households::founding_documents().remove(0);
        let partner = Member {
            member_id: PARTNER,
            name: "Robin".into(),
        };
        let area = HouseholdDocumentMapper::write_member(area, &partner);
        let child = CaredForPerson {
            person_id: by,
            name: name.into(),
            birth_date: None,
        };
        let area = PersonDocumentMapper::write(area, &child);
        let area = ReminderDocumentMapper::write(area, by, &USUAL_PREFERENCES);
        let area = TaskDocumentMapper::write(area, &task(by));
        let area = ListDocumentMapper::write(area, &lists::list(1));
        let area = ListDocumentMapper::write_item(area, &item(by));
        let area = EventDocumentMapper::write(area, &event(by));
        let area = FeedDocumentMapper::write(area, &calendar(by));
        let area = RoutineDocumentMapper::write(area, &routine(by));
        let area = ResponsibilityDocumentMapper::write(area, &responsibility(by));
        let area = SizeDocumentMapper::write(area, &size(by));
        let area = done_with_next(area, by);
        let area = BusyBlockDocumentMapper::write(area, &block(31, by));
        BusyBlockDocumentMapper::write(area, &block(32, PARTNER))
    }

    fn replaced(area: AreaDocument) -> AreaDocument {
        MemberReplacement::replace(area, former(), &new_member())
    }

    #[test]
    fn whoever_is_here_already_keeps_their_name_and_settings() {
        let area = full_family(former(), "Alex");
        let present = Member {
            member_id: NEW,
            name: "Alex Sample".into(),
        };
        let area = HouseholdDocumentMapper::write_member(area, &present);
        let own = ReminderPreferences {
            morning_summary_at: None,
            ..USUAL_PREFERENCES
        };
        let area = replaced(ReminderDocumentMapper::write(area, NEW, &own));
        let household = HouseholdDocumentMapper::read_household(std::slice::from_ref(&area));
        assert_eq!(household.members.len(), 2);
        assert!(household.members.contains(&present));
        assert_eq!(ReminderDocumentMapper::find(&area, NEW), Some(own));
        assert_eq!(ReminderDocumentMapper::find(&area, former()), None);
        let tasks = TaskDocumentMapper::list(&area, Visibility::Shared);
        assert_eq!(tasks[0].task, task(NEW));
    }

    #[test]
    fn everything_of_the_former_member_belongs_to_the_new_one() {
        let area = replaced(full_family(former(), "Alex"));
        let household = HouseholdDocumentMapper::read_household(std::slice::from_ref(&area));
        let names = household.members.iter();
        let names: Vec<_> = names
            .map(|one| (one.member_id, one.name.as_str()))
            .collect();
        assert_eq!(names, [(PARTNER, "Robin"), (NEW, "Alex")]);
        assert_eq!(household.areas[0].member_id, NEW);
        assert_eq!(PersonDocumentMapper::list_cared_for_persons(&area), []);
        let preferences = ReminderDocumentMapper::find(&area, NEW);
        assert_eq!(preferences, Some(USUAL_PREFERENCES));
        let tasks = TaskDocumentMapper::list(&area, Visibility::Shared);
        assert_eq!(tasks[0].task, task(NEW));
        let lists = ListDocumentMapper::list(&area, Visibility::Shared);
        assert_eq!(lists[0].items, [item(NEW)]);
        assert_eq!(
            EventDocumentMapper::list(&area, Visibility::Shared),
            [event(NEW)]
        );
        assert_eq!(
            FeedDocumentMapper::list(&area, crate::visibility::Visibility::Shared),
            [calendar(NEW)]
        );
        assert_eq!(RoutineDocumentMapper::list(&area), [routine(NEW)]);
        assert_eq!(
            ResponsibilityDocumentMapper::list(&area),
            [responsibility(NEW)]
        );
        assert_eq!(SizeDocumentMapper::list(&area), [size(NEW)]);
        assert_eq!(
            BusyBlockDocumentMapper::list(&area),
            [block(31, NEW), block(32, PARTNER)]
        );
    }

    /// Turns red once a new field names a person and is missing here.
    #[test]
    fn the_former_identifier_is_left_only_in_what_somebody_typed() {
        let mut area = full_family(former(), "Alex");
        let content = |area: &AreaDocument| {
            let content = area.document.hydrate(&ROOT, None).unwrap();
            format!("{content:?}")
        };
        let former = former().to_string();
        assert!(content(&area).matches(&former).count() > 9);
        area = replaced(area);
        // Four titles and three notes.
        assert_eq!(content(&area).matches(&former).count(), 7);
        assert!(content(&area).contains(&format!("Remember {former}")));
    }

    #[test]
    fn what_follows_from_a_task_goes_to_the_new_member_too() {
        let start = || households::founding_documents().remove(0);
        let list = |area: &AreaDocument| TaskDocumentMapper::list(area, Visibility::Shared);
        let area = replaced(done_with_next(start(), former()));
        let expected = done_with_next(start(), NEW);
        // What was done brings two more, twice.
        assert_eq!(list(&area).len(), 5);
        assert_eq!(list(&area), list(&expected));
        // Even without the task before.
        let without_first = |mut area: AreaDocument| {
            let first = schema::task_key(TaskId::from_bytes([22; 16]));
            delete(&mut area.document, &ROOT, &first);
            list(&area)
        };
        let next = without_first(area);
        assert_eq!(next.len(), 4);
        assert_eq!(next, without_first(expected));
    }

    #[test]
    fn whoever_has_a_task_by_a_newer_choice_is_replaced_too() {
        let drawn = Some(AssignmentId::from_bytes([3; 16]));
        let newer = |by| {
            let mut task = task(by);
            task.assignment_id = drawn;
            task.substitute.as_mut().unwrap().assignment_id = drawn;
            task
        };
        let area = households::founding_documents().remove(0);
        let area = replaced(TaskDocumentMapper::write(area, &newer(former())));
        let tasks = TaskDocumentMapper::list(&area, Visibility::Shared);
        assert_eq!(tasks[0].task, newer(NEW));
    }

    #[test]
    fn who_had_to_choose_still_has_to() {
        let versions = |by: MemberId| {
            [(3, by), (4, PARTNER), (5, by)].map(|(number, owner)| Responsibility {
                owners: owners(number, PartOwner::Member(owner), PartOwner::Member(by)),
                offer: Some(ResponsibilityOffer {
                    to: by,
                    ..offer(number)
                }),
                ..shoes()
            })
        };
        let start = households::founding_documents().remove(0);
        let mut start = ResponsibilityDocumentMapper::write(start, &shoes());
        let mut area = start.clone();
        for version in versions(former()) {
            let mut other = start.clone();
            other.document = start.document.fork();
            let mut other = ResponsibilityDocumentMapper::write(other, &version);
            area.document.merge(&mut other.document).unwrap();
        }
        let read = |area: &AreaDocument| ResponsibilityDocumentMapper::list(area).remove(0);
        let before = read(&area);
        let after = read(&replaced(area));
        assert!(before.has_conflict && after.has_conflict);
        let find = |offer: &Option<ResponsibilityOffer>, by| {
            let mut all = versions(by).into_iter();
            all.position(|version| version.offer == *offer).unwrap()
        };
        assert_eq!(find(&before.offer, former()), find(&after.offer, NEW));
        let renamed = |offer: &ResponsibilityOffer| ResponsibilityOffer {
            to: NEW,
            ..offer.clone()
        };
        let expected: Vec<_> = before.other_offers.iter().map(renamed).collect();
        assert_eq!(after.other_offers, expected);
        let same = |number: &AssignmentId| {
            let mut all = versions(NEW).into_iter();
            all.find(|version| version.owners.assignment_id == *number)
        };
        let expected = same(&before.owners.assignment_id).unwrap();
        assert_eq!(after.owners, expected.owners);
    }

    /// After somebody came back, every device does this on its own.
    #[test]
    fn two_devices_at_once_leave_nothing_more_to_choose() {
        let version = |number| Responsibility {
            owners: owners(number, PartOwner::Member(former()), PartOwner::Nobody),
            offer: Some(ResponsibilityOffer {
                to: former(),
                ..offer(number)
            }),
            ..shoes()
        };
        let fork = |area: &mut AreaDocument| AreaDocument {
            area_id: area.area_id,
            document: area.document.fork(),
        };
        let start = households::founding_documents().remove(0);
        let mut agreed = ResponsibilityDocumentMapper::write(start, &version(3));
        let mut other = ResponsibilityDocumentMapper::write(fork(&mut agreed), &version(4));
        let mut torn = ResponsibilityDocumentMapper::write(fork(&mut agreed), &version(5));
        torn.document.merge(&mut other.document).unwrap();
        for mut area in [agreed, torn] {
            let mut two = replaced(fork(&mut area));
            let one = replaced(area);
            let expected = ResponsibilityDocumentMapper::list(&one);
            let mut both = one;
            both.document.merge(&mut two.document).unwrap();
            assert_eq!(ResponsibilityDocumentMapper::list(&both), expected);
            let before = both.document.get_heads();
            assert_eq!(replaced(both).document.get_heads(), before);
        }
    }

    #[test]
    fn a_private_area_gets_its_new_owner() {
        let area = households::founding_documents().remove(1);
        let area = TaskDocumentMapper::write(area, &task(former()));
        let area = replaced(area);
        let owner = text(&area.document, &ROOT, schema::MEMBER_ID);
        assert_eq!(owner, Some(NEW.to_string()));
        let tasks = TaskDocumentMapper::list(&area, Visibility::Private);
        let expected = Task {
            offers: Vec::new(),
            ..task(NEW)
        };
        assert_eq!(tasks[0].task, expected);
    }

    /// It is in the background area, and only the own devices know of it.
    #[test]
    fn whoever_may_be_asked_for_relief_still_may() {
        let agreements = |member_id| {
            [(3, member_id), (4, PARTNER)].map(|(number, relief)| ReliefAgreement {
                responsibility_id: ResponsibilityId::from_bytes([number; 16]),
                doing_id: DoingId::from_bytes([number; 16]),
                relief_member_id: Some(relief),
            })
        };
        let area = AreaDocument {
            area_id: AreaId::from_bytes([5; 16]),
            document: AutoCommit::new(),
        };
        let area = agreements(former())
            .iter()
            .fold(area, FollowUpDocumentMapper::write_agreement);
        let mut area = replaced(area);
        put(&mut area.document, &ROOT, "relief:1", "?");
        let area = replaced(area);
        let stored = FollowUpDocumentMapper::list(&area).agreements;
        assert_eq!(stored, agreements(NEW));
        assert_eq!(text(&area.document, &ROOT, "relief:1"), Some("?".into()));
    }

    #[test]
    fn somebody_who_is_not_there_changes_nothing() {
        let mut area = full_family(former(), "Alex");
        area.document.commit();
        let before = area.document.get_heads();
        let nobody = MemberId::from_bytes([0xee; 16]);
        let mut area = MemberReplacement::replace(area, nobody, &new_member());
        assert_eq!(area.document.get_heads(), before);
    }

    /// The other areas a hostile device could have damaged.
    #[test]
    fn broken_entries_are_left_alone() {
        let mut area = AreaDocument {
            area_id: households::ids().family_area_id,
            document: AutoCommit::new(),
        };
        let document = &mut area.document;
        for key in [
            "task:1",
            "list_item:1",
            "event:1",
            "feed:1",
            "busy:1",
            "routine:1",
            "members",
        ] {
            document.put(ROOT, key, 5).unwrap();
        }
        let entry = map_in(document, &ROOT, "task:2");
        put(document, &entry, schema::PERSONS, "none");
        put(document, &entry, schema::COMPLETIONS, 1);
        let entry = map_in(document, &ROOT, "routine:2");
        put(document, &entry, schema::MEMBERS, "none");
        // Looks like a block and is none: only the known fields count.
        put(document, &ROOT, "other:1:member_id", former().to_string());
        put(document, &ROOT, "busy:1:time", former().to_string());
        let before = document.hydrate(&ROOT, None).unwrap();
        let area = replaced(area);
        assert_eq!(area.document.hydrate(&ROOT, None).unwrap(), before);
    }
}
