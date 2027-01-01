//! Translates between birthdays and the document of the family area.

use automerge::{AutoCommit, ScalarValue};
use jiff::civil::Date;

use crate::{
    area_schema as schema,
    birthday::{Birthday, BirthdaySource},
    day_marks::DayMarks,
    entry_fields::EntryFields,
    event::{Event, SeriesLink},
    event_document_mapper::EventDocumentMapper,
    event_identifiers::EventIdentifiers,
    event_time_codec::{from_json, to_json},
    household::{AreaDocument, EventId},
    series_plan_document_mapper::SeriesPlanDocumentMapper,
    visibility::Visibility,
};

/// Writes what a birthday begins with as one value into its event, so that
/// two devices that add the same one at the same time never mix their dates.
/// `EventDocumentMapper` fills in whatever nobody has changed.
#[derive(Debug)]
pub struct BirthdayDocumentMapper;

/// Says that the event is a birthday, outside of it: whoever looks for
/// birthdays need not read the whole calendar.
const IS_KNOWN: &str = "is_known";

impl BirthdayDocumentMapper {
    /// Adding it again brings back its name and date, also from the trash or
    /// after a day from which on it was deleted. Everything else stays.
    pub fn write(mut area: AreaDocument, birthday: &Birthday) -> AreaDocument {
        let Birthday {
            event_id,
            person_id,
            source,
            created_at,
        } = birthday;
        let document = &mut area.document;
        let prefix = schema::event_prefix(*event_id);
        let stored = EntryFields::read(document, &prefix);
        // A gift from before keeps its number of times.
        let added_on = source_in(document, *event_id).map(|before| before.added_on);
        let source = to_json(&BirthdaySource {
            added_on: added_on.unwrap_or(source.added_on),
            ..source.clone()
        });
        let mut changes: Vec<(String, Option<ScalarValue>)> =
            vec![(schema::SOURCE.into(), Some(source.into()))];
        if !stored.contains_key(schema::CREATED_AT) {
            let created_at = created_at.unix_millis.into();
            changes.push((schema::CREATED_AT.into(), Some(created_at)));
        }
        if let Some(person_id) = person_id {
            let field = format!("{}{person_id}", schema::PERSON);
            changes.push((field, Some(true.into())));
        }
        let edited = [schema::TITLE, schema::TIME, schema::TRASHED_AT];
        changes.extend(edited.map(|field| (field.to_owned(), None)));
        let split_days = SeriesPlanDocumentMapper::read(&area, *event_id).split_days;
        let mut kept = split_days.clone();
        kept.retain(|day| goes_on(&area, *event_id, *day));
        changes.extend(DayMarks::find_changes(schema::SPLIT, &split_days, &kept));
        let document = &mut area.document;
        EntryFields::write(document, &prefix, changes);
        let known = [(IS_KNOWN.to_owned(), Some(true.into()))];
        EntryFields::write(document, &schema::birthday_prefix(*event_id), known);
        area
    }

    /// Whether it was added, whatever somebody changed about it since.
    pub fn contains(area: &AreaDocument, birthday: &Birthday) -> bool {
        let stored = source_in(&area.document, birthday.event_id);
        stored.is_some_and(|stored| {
            let BirthdaySource {
                title,
                first_day,
                gift,
                added_on: _,
            } = &birthday.source;
            (&stored.title, &stored.first_day, &stored.gift) == (title, first_day, gift)
        })
    }

    /// The birthdays of the family that are not in the trash, as the events
    /// are by now. One that somebody took for themselves and gave back is an
    /// ordinary event. Deleted from a day on, it ends there. If it only goes on
    /// in another way, the gift does not change.
    pub(crate) fn list(area: &AreaDocument) -> Vec<(BirthdaySource, Event)> {
        let document = &area.document;
        let ids = EntryFields::list_ids(document, schema::BIRTHDAY);
        let birthdays = ids.iter().filter_map(|id| {
            let event_id = EventId::parse(id)?;
            let source = source_in(document, event_id)?;
            let entry = EventDocumentMapper::find(area, event_id, Visibility::Shared)?;
            let mut event = entry.event;
            let split_days = SeriesPlanDocumentMapper::read(area, event_id).split_days;
            let mut split_days = split_days.into_iter();
            let end = split_days.find(|day| !goes_on(area, event_id, *day));
            if let (Some(end), Some(recurrence)) = (end, &mut event.recurrence) {
                let last_day = end.yesterday().ok()?;
                recurrence.last_date = Some(recurrence.last_date.unwrap_or(last_day).min(last_day));
            }
            event.trashed_at.is_none().then_some((source, event))
        });
        birthdays.collect()
    }
}

/// Whether another event takes the place of this one from that day on.
fn goes_on(area: &AreaDocument, event_id: EventId, day: Date) -> bool {
    let rest = EventIdentifiers::from_rest(SeriesLink { event_id, day });
    let entry = EventDocumentMapper::find(area, rest, Visibility::Shared);
    entry.is_some_and(|entry| entry.event.trashed_at.is_none())
}

fn source_in(document: &AutoCommit, event_id: EventId) -> Option<BirthdaySource> {
    let fields = EntryFields::read(document, &schema::event_prefix(event_id));
    from_json(fields.get(schema::SOURCE)?.as_str()?)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{
        birthday::{BirthdayDraft, YearlyDate},
        birthday_factory::{BirthdayFactory, test_data::*},
        event::{EventTime, SeriesPlan},
        event_draft::EventVisibility,
        event_placement::EventPlacement,
        event_schedule_factory::start_of,
        household::{AreaId, MemberId, Timestamp},
        household_document_mapper::test_data::founding_documents,
        task::{Task, TaskDue, test_data::completion},
        task_document_mapper::TaskDocumentMapper,
        task_move::MovedAreas,
    };

    const MIA: MemberId = MemberId::from_bytes([3; 16]);

    fn draft_of_mia() -> BirthdayDraft {
        BirthdayDraft {
            person_id: Some(MIA),
            ..draft(1, 3, Some(2019))
        }
    }

    fn add(area: AreaDocument, draft: BirthdayDraft, today: Date) -> AreaDocument {
        let drawn = EventId::from_bytes([9; 16]);
        let birthday = BirthdayFactory::create(draft, drawn, &on(today));
        BirthdayDocumentMapper::write(area, &birthday)
    }

    fn with_mia() -> AreaDocument {
        add(founding_documents().remove(0), draft_of_mia(), TODAY)
    }

    fn fork(area: &mut AreaDocument) -> AreaDocument {
        AreaDocument {
            area_id: area.area_id,
            document: area.document.fork(),
        }
    }

    fn merge(mut one: AreaDocument, mut other: AreaDocument) -> AreaDocument {
        one.document.merge(&mut other.document).unwrap();
        one
    }

    fn events(area: &AreaDocument) -> Vec<Event> {
        let entries = EventDocumentMapper::list(area, Visibility::Shared).into_iter();
        entries.map(|entry| entry.event).collect()
    }

    fn change_event(area: AreaDocument, change: impl FnOnce(&mut Event)) -> AreaDocument {
        let mut entry = EventDocumentMapper::list(&area, Visibility::Shared).remove(0);
        change(&mut entry.event);
        EventDocumentMapper::write(area, &entry)
    }

    fn gifts(area: &AreaDocument, visibility: Visibility) -> Vec<Task> {
        let entries = TaskDocumentMapper::list(area, visibility).into_iter();
        entries.map(|entry| entry.task).collect()
    }

    fn gift(area: &AreaDocument) -> Task {
        let [gift] = gifts(area, Visibility::Shared).try_into().unwrap();
        gift
    }

    fn due(area: &AreaDocument) -> Date {
        gift(area).due.unwrap().date
    }

    #[test]
    fn it_is_an_event_every_year_and_a_task_ahead_of_it() {
        let area = with_mia();
        let [event] = events(&area).try_into().unwrap();
        assert_eq!(event.title, "Birthday of Mia");
        let day = date(2019, 3, 1);
        let (first_day, last_day) = (day, day);
        assert_eq!(
            event.time,
            EventTime::AllDay {
                first_day,
                last_day
            }
        );
        assert!(event.recurrence.is_some());
        assert_eq!(event.person_ids, [MIA].into());
        assert_eq!(event.created_at, Timestamp { unix_millis: 7 });
        let task = gift(&area);
        assert_eq!(task.title, "Gift for Mia");
        assert_eq!(due(&area), date(2027, 2, 15));
        assert_eq!(gifts(&area, Visibility::Private), []);
    }

    #[test]
    fn what_nobody_changed_is_not_written() {
        let mut area = with_mia();
        let heads = area.document.get_heads();
        area = change_event(area, |_| ());
        assert_eq!(area.document.get_heads(), heads);
    }

    #[test]
    fn it_is_known_what_was_added() {
        let mut area = founding_documents().remove(0);
        let create =
            |draft, today| BirthdayFactory::create(draft, EventId::from_bytes([9; 16]), &on(today));
        let birthday = create(draft_of_mia(), TODAY);
        assert!(!BirthdayDocumentMapper::contains(&area, &birthday));
        area = BirthdayDocumentMapper::write(area, &birthday);
        assert!(BirthdayDocumentMapper::contains(&area, &birthday));
        let tomorrow = create(draft_of_mia(), date(2026, 12, 30));
        assert!(BirthdayDocumentMapper::contains(&area, &tomorrow));
        let without_gift = BirthdayDraft {
            gift: None,
            ..draft_of_mia()
        };
        let other = create(without_gift, TODAY);
        assert!(!BirthdayDocumentMapper::contains(&area, &other));
    }

    #[test]
    fn the_gift_ends_with_a_birthday_that_was_deleted_from_a_day_on() {
        let area = with_mia();
        let event_id = events(&area)[0].event_id;
        let day = date(2029, 3, 1);
        let plan = SeriesPlan {
            event_id,
            split_days: [day].into(),
            excluded_days: [date(2028, 3, 1)].into(),
        };
        let mut area = SeriesPlanDocumentMapper::write(area, &plan);
        assert_eq!(gift(&area).last_date, Some(date(2029, 2, 14)));
        // It goes on with a party, or that one is in the trash.
        let with_rest = |area: &mut AreaDocument, trashed_at| {
            let mut entry = EventDocumentMapper::list(area, Visibility::Shared).remove(0);
            let link = SeriesLink { event_id, day };
            entry.event.event_id = EventIdentifiers::from_rest(link);
            entry.event.title = "Party".into();
            entry.event.continues = Some(link);
            entry.event.trashed_at = trashed_at;
            EventDocumentMapper::write(fork(area), &entry)
        };
        let moved = with_rest(&mut area, None);
        assert_eq!(gift(&moved).last_date, None);
        let trashed = with_rest(&mut area, Some(Timestamp { unix_millis: 9 }));
        assert_eq!(gift(&trashed).last_date, Some(date(2029, 2, 14)));
        // Added again, it comes back for good, but not twice.
        let split_days = |area: AreaDocument| {
            let area = add(area, draft_of_mia(), TODAY);
            SeriesPlanDocumentMapper::read(&area, event_id)
        };
        assert_eq!(split_days(moved), plan);
        let whole = SeriesPlan {
            split_days: [].into(),
            ..plan
        };
        assert_eq!(split_days(area), whole);
    }

    #[test]
    fn two_typed_by_hand_stay_two() {
        let mut area = founding_documents().remove(0);
        for (number, day) in [(1, 4), (2, 5)] {
            let drawn = EventId::from_bytes([number; 16]);
            let birthday = BirthdayFactory::create(draft(day, 6, None), drawn, &on(TODAY));
            area = BirthdayDocumentMapper::write(area, &birthday);
        }
        assert_eq!(events(&area).len(), 2);
        assert_eq!(gifts(&area, Visibility::Shared).len(), 2);
    }

    #[test]
    fn added_on_two_devices_it_is_there_once_with_what_was_changed() {
        let mut one = founding_documents().remove(0);
        let other = fork(&mut one);
        one = change_event(add(one, draft_of_mia(), TODAY), |event| {
            event.title = "Mia turns eight".into();
        });
        let mut task = gift(&one);
        task.completions = vec![completion(1, TODAY)];
        one = TaskDocumentMapper::write(one, &task);
        let mut other = add(other, draft_of_mia(), date(2026, 12, 30));
        let (former, latter) = (fork(&mut other), fork(&mut one));
        for area in [merge(one, other), merge(former, latter)] {
            let [event] = events(&area).try_into().unwrap();
            assert_eq!(event.title, "Mia turns eight");
            assert_eq!(gift(&area).completions, task.completions);
        }
    }

    #[test]
    fn adding_it_again_brings_back_name_and_date_only() {
        let other = MemberId::from_bytes([4; 16]);
        let area = change_event(with_mia(), |event| {
            event.title = "Party".into();
            event.place = Some("Garden".into());
            event.time = EventTime::AllDay {
                first_day: date(2020, 1, 1),
                last_day: date(2020, 1, 1),
            };
            event.person_ids.insert(other);
            event.trashed_at = Some(Timestamp { unix_millis: 9 });
        });
        assert_eq!(
            gifts(&area, Visibility::Shared),
            [],
            "it goes with the event"
        );
        let again = BirthdayDraft {
            birthday: YearlyDate {
                day: 2,
                month: 3,
                year: Some(2019),
            },
            ..draft_of_mia()
        };
        let area = add(area, again, date(2027, 2, 20));
        let [event] = events(&area).try_into().unwrap();
        assert_eq!(event.title, "Birthday of Mia");
        assert_eq!(start_of(&event.time), date(2019, 3, 2));
        assert_eq!(event.place.as_deref(), Some("Garden"));
        assert_eq!(event.person_ids, [MIA, other].into());
        assert_eq!(event.trashed_at, None);
        assert_eq!(event.created_at, Timestamp { unix_millis: 7 });
        // Counted from the first time it was added.
        assert_eq!(due(&area), date(2027, 2, 16));
    }

    #[test]
    fn a_gift_that_was_put_off_follows_a_birthday_that_is_moved() {
        let area = with_mia();
        let mut task = gift(&area);
        let later = date(2027, 2, 20);
        task.due = task.due.map(|due| TaskDue { date: later, ..due });
        let area = TaskDocumentMapper::write(area, &task);
        assert_eq!(due(&area), later);
        // Another title does not matter.
        let area = change_event(area, |event| event.title = "Mia".into());
        assert_eq!(due(&area), later);
        let again = BirthdayDraft {
            birthday: YearlyDate {
                day: 2,
                month: 6,
                year: Some(2019),
            },
            ..draft_of_mia()
        };
        let mut fewer_days = draft_of_mia();
        fewer_days.gift.as_mut().unwrap().days_before = 7;
        let mut area = area;
        let moved = add(fork(&mut area), again, TODAY);
        assert_eq!(due(&moved), date(2027, 5, 19));
        assert_eq!(
            due(&add(fork(&mut area), fewer_days, TODAY)),
            date(2027, 2, 22)
        );
        // A date of its own no longer has anything to do with the birthday.
        let mut task = gift(&area);
        task.due = task.due.map(|due| TaskDue {
            recurrence: None,
            lead_days: 0,
            ..due
        });
        let area = TaskDocumentMapper::write(area, &task);
        assert_eq!(due(&area), later);
        let area = change_event(area, |event| {
            event.trashed_at = Some(Timestamp { unix_millis: 9 });
        });
        assert_eq!(gifts(&area, Visibility::Shared), []);
    }

    #[test]
    fn one_that_somebody_takes_for_themselves_has_no_gift_any_more() {
        let family = with_mia();
        let private = AreaDocument {
            area_id: AreaId::from_bytes([77; 16]),
            document: AutoCommit::new(),
        };
        let after = |steps: Vec<AreaDocument>| {
            let find = |is_private: bool| {
                let mut steps = steps.iter().rev();
                let step = steps.find(|area| (area.area_id == private.area_id) == is_private);
                step.unwrap().clone()
            };
            MovedAreas {
                family: find(false),
                private: find(true),
            }
        };
        let mut entry = EventDocumentMapper::list(&family, Visibility::Shared).remove(0);
        entry.visibility = EventVisibility::Private;
        let private = private.clone();
        let areas = after(EventPlacement::to_private(
            &MovedAreas { family, private },
            &entry,
            None,
        ));
        let mine = EventDocumentMapper::list(&areas.private, Visibility::Private);
        assert_eq!(mine, [entry.clone()]);
        assert_eq!(gifts(&areas.private, Visibility::Private), []);
        assert_eq!(gifts(&areas.family, Visibility::Shared), []);
        entry.visibility = EventVisibility::Shared;
        let areas = after(EventPlacement::to_family(&areas, &entry));
        let shared = EventDocumentMapper::list(&areas.family, Visibility::Shared);
        assert_eq!(shared, [entry]);
        assert_eq!(gifts(&areas.family, Visibility::Shared), []);
    }

    #[test]
    fn what_another_device_broke_is_no_birthday() {
        for broken in ["", "{}", "1"] {
            let mut area = with_mia();
            let event_id = events(&area)[0].event_id;
            let field = [(schema::SOURCE.to_owned(), Some(broken.into()))];
            let prefix = schema::event_prefix(event_id);
            EntryFields::write(&mut area.document, &prefix, field);
            assert_eq!(events(&area), []);
            assert_eq!(gifts(&area, Visibility::Shared), []);
        }
    }

    #[test]
    fn far_too_many_days_ahead_are_no_task() {
        let mut area = with_mia();
        let event_id = events(&area)[0].event_id;
        let source = BirthdaySource {
            title: "Mia".into(),
            first_day: Date::MIN,
            gift: Some(crate::birthday::GiftPlan {
                title: "Gift".into(),
                days_before: u16::MAX,
            }),
            added_on: Date::MIN,
        };
        let field = [(schema::SOURCE.to_owned(), Some(to_json(&source).into()))];
        EntryFields::write(&mut area.document, &schema::event_prefix(event_id), field);
        assert_eq!(gifts(&area, Visibility::Shared), []);
        assert_eq!(events(&area).len(), 1);
    }
}
