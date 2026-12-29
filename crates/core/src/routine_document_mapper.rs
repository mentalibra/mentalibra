//! Translates between routines and the family document.

use std::collections::BTreeSet;

use automerge::{AutoCommit, ObjId, ROOT, ReadDoc, ScalarValue};
use jiff::civil::{Time, Weekday};

use crate::{
    area_schema as schema,
    document_fields::{child, delete, map_in, new_map, number, put, scalar, text, values},
    household::{AreaDocument, MemberId, RoutineId, Timestamp},
    plan_symbol_rules::PlanSymbolRules,
    routine::{Routine, RoutineStep},
    routine_steps_codec::RoutineStepsCodec,
    week_plan::PlanSymbol,
};

/// How long before the first step the reminder comes, unless it can be read.
const USUAL_LEAD_MINUTES: u16 = 15;

/// Writes and reads routines. Each has an entry of its own at the root, for
/// the same reason as in `PersonDocumentMapper`.
#[derive(Debug)]
pub struct RoutineDocumentMapper;

impl RoutineDocumentMapper {
    /// Writes only what differs from what this app reads, so that a change
    /// made elsewhere at the same time is kept, and so is what it cannot read.
    /// The time zone never changes.
    pub fn write(mut area: AreaDocument, routine: &Routine) -> AreaDocument {
        let document = &mut area.document;
        let field = schema::routine_key(routine.routine_id);
        let entry = child(document, &ROOT, &field)
            .unwrap_or_else(|| create_entry(document, &field, routine));
        let stored = routine_in(document, &entry, routine.routine_id);
        let stored = stored.as_ref();
        if stored.map(|stored| &stored.title) != Some(&routine.title) {
            put(document, &entry, schema::TITLE, routine.title.as_str());
        }
        if stored.map(|stored| stored.goal_time) != Some(routine.goal_time) {
            let goal_time = routine.goal_time.to_string();
            put(document, &entry, schema::GOAL_TIME, goal_time);
        }
        if stored.map(|stored| &stored.weekdays) != Some(&routine.weekdays) {
            let weekdays = encode_weekdays(&routine.weekdays);
            put(document, &entry, schema::WEEKDAYS, weekdays);
        }
        // Writing the same steps again settles which of two versions counts.
        let steps_of = |routine: &Routine| (routine.steps.clone(), routine.other_steps.clone());
        if stored.map(steps_of) != Some(steps_of(routine)) {
            let steps = RoutineStepsCodec::encode(&routine.steps);
            put(document, &entry, schema::STEPS, steps);
        }
        write_ids(document, &entry, schema::MEMBERS, &routine.member_ids);
        write_ids(document, &entry, schema::PERSONS, &routine.person_ids);
        if stored.map(|stored| stored.lead_minutes) != Some(routine.lead_minutes) {
            let lead_minutes = i64::from(routine.lead_minutes);
            put(document, &entry, schema::LEAD_MINUTES, lead_minutes);
        }
        if stored.map(|stored| stored.holds_back) != Some(routine.holds_back) {
            put(document, &entry, schema::HOLDS_BACK, routine.holds_back);
        }
        if stored.and_then(|stored| stored.paused_until) != routine.paused_until {
            let last_day = routine.paused_until.map(|day| day.to_string());
            put_or_delete(document, &entry, schema::PAUSED_UNTIL, last_day);
        }
        if stored.and_then(|stored| stored.symbol.as_ref()) != routine.symbol.as_ref() {
            let symbol = routine.symbol.as_ref();
            let symbol = symbol.map(|symbol| symbol.0.as_str());
            put_or_delete(document, &entry, schema::SYMBOL, symbol);
        }
        if stored.and_then(|stored| stored.trashed_at) != routine.trashed_at {
            let trashed_at = routine.trashed_at.map(|at| at.unix_millis);
            put_or_delete(document, &entry, schema::TRASHED_AT, trashed_at);
        }
        area
    }

    /// Every routine with a readable title, ordered by identifier. One without
    /// readable steps or weekdays has none.
    pub fn list(area: &AreaDocument) -> Vec<Routine> {
        let document = &area.document;
        document
            .keys(ROOT)
            .filter_map(|field| {
                let routine_id = RoutineId::parse(field.strip_prefix(schema::ROUTINE)?)?;
                let entry = child(document, &ROOT, &field)?;
                routine_in(document, &entry, routine_id)
            })
            .collect()
    }
}

/// The collections are there from the beginning: two devices creating one of
/// them at once would lose what the other put into it.
fn create_entry(document: &mut AutoCommit, field: &str, routine: &Routine) -> ObjId {
    let entry = new_map(document, &ROOT, field);
    let created_at = routine.created_at.unix_millis;
    put(document, &entry, schema::CREATED_AT, created_at);
    let time_zone = routine.time_zone.as_str();
    put(document, &entry, schema::TIME_ZONE, time_zone);
    new_map(document, &entry, schema::MEMBERS);
    new_map(document, &entry, schema::PERSONS);
    entry
}

fn write_ids(document: &mut AutoCommit, entry: &ObjId, key: &str, ids: &BTreeSet<MemberId>) {
    let stored = ids_in(document, entry, key);
    if stored == *ids {
        return;
    }
    let map = map_in(document, entry, key);
    for removed in stored.difference(ids) {
        delete(document, &map, &removed.to_string());
    }
    for added in ids.difference(&stored) {
        put(document, &map, &added.to_string(), true);
    }
}

fn put_or_delete(
    document: &mut AutoCommit,
    entry: &ObjId,
    key: &str,
    value: Option<impl Into<ScalarValue>>,
) {
    match value {
        Some(value) => put(document, entry, key, value),
        None => delete(document, entry, key),
    }
}

fn routine_in(document: &AutoCommit, entry: &ObjId, routine_id: RoutineId) -> Option<Routine> {
    let time_in = |key| {
        let unix_millis = number(document, entry, key)?;
        Some(Timestamp { unix_millis })
    };
    let goal_time = text(document, entry, schema::GOAL_TIME);
    let goal_time: Option<Time> = goal_time.and_then(|time| time.parse().ok());
    let (steps, other_steps) = steps_in(document, entry);
    let lead_minutes = number(document, entry, schema::LEAD_MINUTES);
    let paused_until = text(document, entry, schema::PAUSED_UNTIL);
    Some(Routine {
        routine_id,
        title: text(document, entry, schema::TITLE)?,
        goal_time: goal_time.unwrap_or_default(),
        time_zone: text(document, entry, schema::TIME_ZONE).unwrap_or_default(),
        weekdays: text(document, entry, schema::WEEKDAYS)
            .filter(|_| goal_time.is_some())
            .and_then(|weekdays| decode_weekdays(&weekdays))
            .unwrap_or_default(),
        steps,
        other_steps,
        member_ids: ids_in(document, entry, schema::MEMBERS),
        person_ids: ids_in(document, entry, schema::PERSONS),
        lead_minutes: lead_minutes
            .and_then(|minutes| u16::try_from(minutes).ok())
            .unwrap_or(USUAL_LEAD_MINUTES),
        holds_back: scalar(document, entry, schema::HOLDS_BACK) == Some(true.into()),
        paused_until: paused_until.and_then(|day| day.parse().ok()),
        symbol: text(document, entry, schema::SYMBOL)
            .filter(|name| PlanSymbolRules::is_possible(name))
            .map(PlanSymbol),
        created_at: time_in(schema::CREATED_AT).unwrap_or(Timestamp { unix_millis: 0 }),
        trashed_at: time_in(schema::TRASHED_AT),
    })
}

/// The steps that count, and others that were written at the same time.
fn steps_in(document: &AutoCommit, entry: &ObjId) -> (Vec<RoutineStep>, Vec<RoutineStep>) {
    let counting = text(document, entry, schema::STEPS);
    let counting = counting.and_then(|text| RoutineStepsCodec::decode(&text));
    let counting = counting.unwrap_or_default();
    let mut written = values(document, entry, schema::STEPS)
        .filter_map(|(value, _)| RoutineStepsCodec::decode(value.as_str()?));
    let other = written.find(|steps| *steps != counting);
    (counting, other.unwrap_or_default())
}

fn ids_in(document: &AutoCommit, entry: &ObjId, key: &str) -> BTreeSet<MemberId> {
    let Some(map) = child(document, entry, key) else {
        return BTreeSet::new();
    };
    document
        .keys(&map)
        .filter(|id| scalar(document, &map, id) == Some(true.into()))
        .filter_map(|id| MemberId::parse(&id))
        .collect()
}

/// As numbers in a row, 1 for Monday.
fn encode_weekdays(weekdays: &[Weekday]) -> String {
    let numbers = weekdays.iter().map(|day| day.to_monday_one_offset());
    numbers.map(|day| day.to_string()).collect()
}

/// In the order of the week, once each.
fn decode_weekdays(text: &str) -> Option<Vec<Weekday>> {
    let numbers: Option<BTreeSet<_>> = text.chars().map(|day| day.to_digit(10)).collect();
    let weekdays = numbers?.into_iter().map(|day| {
        let day = i8::try_from(day).ok()?;
        Weekday::from_monday_one_offset(day).ok()
    });
    weekdays.collect()
}

#[cfg(test)]
mod tests {
    use jiff::civil::{date, time};

    use super::*;
    use crate::{
        household_document_mapper::{HouseholdDocumentMapper, test_data::*},
        routine::test_data::{evening, step},
    };

    type Mapper = RoutineDocumentMapper;

    const AT: Timestamp = Timestamp { unix_millis: 9 };

    fn family() -> AreaDocument {
        founding_documents().remove(0)
    }

    fn fork(area: &mut AreaDocument) -> AreaDocument {
        AreaDocument {
            area_id: area.area_id,
            document: area.document.fork(),
        }
    }

    fn numbered(number: u8) -> Routine {
        Routine {
            routine_id: RoutineId::from_bytes([number; 16]),
            title: format!("Routine {number}"),
            ..evening()
        }
    }

    fn full() -> Routine {
        Routine {
            title: "Bed".into(),
            symbol: Some(PlanSymbol("bed".into())),
            goal_time: time(19, 30, 0, 0),
            weekdays: vec![Weekday::Monday, Weekday::Sunday],
            steps: vec![step(6, "Read", 20)],
            member_ids: [1, 2].map(|id| MemberId::from_bytes([id; 16])).into(),
            person_ids: BTreeSet::new(),
            lead_minutes: 0,
            holds_back: false,
            paused_until: Some(date(2027, 1, 3)),
            trashed_at: Some(AT),
            ..evening()
        }
    }

    /// Merges in both directions, which must come to the same.
    fn merge(mut one: AreaDocument, mut other: AreaDocument) -> AreaDocument {
        let mut turned = fork(&mut other);
        turned.document.merge(&mut one.document).unwrap();
        one.document.merge(&mut other.document).unwrap();
        assert_eq!(Mapper::list(&turned), Mapper::list(&one));
        one
    }

    #[test]
    fn routines_are_read_as_they_were_written() {
        let area = Mapper::write(Mapper::write(family(), &numbered(41)), &full());
        assert_eq!(Mapper::list(&area), [full(), numbered(41)]);
        // The rest of the household is untouched.
        let before = HouseholdDocumentMapper::read_household(&[family()]);
        assert_eq!(HouseholdDocumentMapper::read_household(&[area]), before);
    }

    #[test]
    fn everything_but_the_time_zone_can_be_changed_and_taken_back() {
        let mut area = Mapper::write(family(), &evening());
        for routine in [full(), evening(), full()] {
            area = Mapper::write(area, &routine);
            assert_eq!(Mapper::list(&area), [routine]);
        }
        let moved = Routine {
            time_zone: "UTC".into(),
            ..full()
        };
        area = Mapper::write(area, &moved);
        assert_eq!(Mapper::list(&area), [full()]);
    }

    #[test]
    fn writing_the_same_again_changes_nothing() {
        let mut area = Mapper::write(family(), &full());
        let before = area.document.get_heads();
        let mut area = Mapper::write(area, &full());
        assert_eq!(area.document.get_heads(), before);
    }

    #[test]
    fn steps_and_goal_changed_on_two_devices_are_both_kept() {
        let mut area = Mapper::write(family(), &evening());
        let longer = Routine {
            steps: vec![step(1, "Cook", 45)],
            ..evening()
        };
        let later = Routine {
            goal_time: time(20, 30, 0, 0),
            person_ids: BTreeSet::new(),
            ..evening()
        };
        let other = Mapper::write(fork(&mut area), &later);
        let merged = merge(Mapper::write(area, &longer), other);
        let expected = Routine {
            steps: longer.steps,
            ..later
        };
        assert_eq!(Mapper::list(&merged), [expected]);
    }

    #[test]
    fn of_steps_changed_twice_one_version_counts_and_the_other_is_offered() {
        let mut area = Mapper::write(family(), &evening());
        let versions = [step(1, "Cook", 45), step(1, "Cook", 20)].map(|step| vec![step]);
        let write = |area, steps: &Vec<RoutineStep>| {
            let steps = steps.clone();
            Mapper::write(area, &Routine { steps, ..evening() })
        };
        let other = write(fork(&mut area), &versions[1]);
        let merged = merge(write(area, &versions[0]), other);
        let routine = Mapper::list(&merged).remove(0);
        let mut found = [routine.steps.clone(), routine.other_steps.clone()];
        found.sort_by_key(|steps| std::cmp::Reverse(steps[0].minutes));
        assert_eq!(found, versions);

        // Nobody has looked at it by moving it to the trash.
        let trashed = Routine {
            trashed_at: Some(AT),
            ..routine.clone()
        };
        let merged = Mapper::write(merged, &trashed);
        assert_eq!(Mapper::list(&merged), [trashed]);

        // Saving the same steps settles it.
        let settled = Routine {
            other_steps: Vec::new(),
            ..routine
        };
        let merged = Mapper::write(merged, &settled);
        assert_eq!(Mapper::list(&merged), [settled]);
    }

    #[test]
    fn the_same_steps_from_two_devices_are_no_question() {
        let mut area = Mapper::write(family(), &evening());
        let changed = Routine {
            steps: vec![step(1, "Cook", 45)],
            ..evening()
        };
        let other = Mapper::write(fork(&mut area), &changed);
        let merged = merge(Mapper::write(area, &changed), other);
        assert_eq!(Mapper::list(&merged), [changed]);
    }

    /// The entry of the evening, to break it.
    fn entry(area: &AreaDocument) -> ObjId {
        let field = schema::routine_key(evening().routine_id);
        child(&area.document, &ROOT, &field).unwrap()
    }

    #[test]
    fn what_another_device_broke_leaves_the_rest_usable() {
        let mut area = Mapper::write(family(), &evening());
        area = Mapper::write(area, &numbered(41));
        let broken = entry(&area);
        let document = &mut area.document;
        for (key, value) in [
            (schema::GOAL_TIME, "late"),
            (schema::STEPS, "[1]"),
            (schema::MEMBERS, "everybody"),
            (schema::PAUSED_UNTIL, "soon"),
            (schema::LEAD_MINUTES, "a few"),
            (schema::HOLDS_BACK, "true"),
            (schema::TRASHED_AT, "now"),
        ] {
            put(document, &broken, key, value);
        }
        for key in [schema::CREATED_AT, schema::TIME_ZONE, schema::PERSONS] {
            delete(document, &broken, key);
        }
        put(document, &ROOT, "routine:x", 1);
        put(
            document,
            &ROOT,
            &schema::routine_key(numbered(42).routine_id),
            1,
        );
        new_map(
            document,
            &ROOT,
            &schema::routine_key(numbered(43).routine_id),
        );
        let expected = Routine {
            goal_time: Time::midnight(),
            time_zone: String::new(),
            weekdays: Vec::new(),
            steps: Vec::new(),
            member_ids: BTreeSet::new(),
            person_ids: BTreeSet::new(),
            holds_back: false,
            created_at: Timestamp { unix_millis: 0 },
            ..evening()
        };
        assert_eq!(Mapper::list(&area), [expected, numbered(41)]);
    }

    #[test]
    fn what_cannot_be_read_survives_the_trash() {
        let mut area = Mapper::write(family(), &evening());
        let broken = entry(&area);
        put(
            &mut area.document,
            &broken,
            schema::STEPS,
            "from a newer app",
        );
        put(&mut area.document, &broken, schema::GOAL_TIME, "8 pm");
        put(&mut area.document, &broken, schema::LEAD_MINUTES, 100_000);
        let mut routine = Mapper::list(&area).remove(0);
        assert_eq!((routine.steps.len(), routine.lead_minutes), (0, 15));
        routine.trashed_at = Some(AT);
        let area = Mapper::write(area, &routine);
        let stored = |key| text(&area.document, &broken, key);
        assert_eq!(stored(schema::STEPS).as_deref(), Some("from a newer app"));
        assert_eq!(stored(schema::GOAL_TIME).as_deref(), Some("8 pm"));
        let lead_minutes = number(&area.document, &broken, schema::LEAD_MINUTES);
        assert_eq!(lead_minutes, Some(100_000));
        assert_eq!(Mapper::list(&area), [routine]);
    }

    #[test]
    fn weekdays_come_in_order_and_once() {
        let days = [Weekday::Monday, Weekday::Sunday];
        assert_eq!(decode_weekdays("7117"), Some(days.into()));
        for broken in ["18", "10", "1x"] {
            assert_eq!(decode_weekdays(broken), None);
        }
    }
}
