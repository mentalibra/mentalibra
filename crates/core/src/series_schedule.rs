//! On which days each section of a series takes place.

use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Bound,
};

use jiff::civil::Date;

use crate::{
    event::{Event, EventSource, SeriesPlan},
    event_draft::EventEntry,
    event_schedule_factory::start_of,
    household::EventId,
};

/// Brings the plan of a series into its sections: the first event and those
/// that go on for it. Afterwards each is like any other event that comes back.
/// That one is only for showing, and never saved.
#[derive(Debug)]
pub struct SeriesSchedule;

impl SeriesSchedule {
    /// The event that keeps the plan. Never more than one step away: whoever
    /// splits a later section also names the first one.
    pub fn find_first(event: &Event) -> EventId {
        event.continues.map_or(event.event_id, |link| link.event_id)
    }

    /// The day on which the next section begins.
    pub fn find_end(event: &Event, plan: &SeriesPlan) -> Option<Date> {
        let start = event.continues.map(|link| link.day);
        let start = start.map_or(Bound::Unbounded, Bound::Excluded);
        plan.split_days
            .range((start, Bound::Unbounded))
            .next()
            .copied()
    }

    /// Whether the day of the series belongs to this section.
    pub fn is_in_section(event: &Event, plan: &SeriesPlan, day: Date) -> bool {
        event.continues.is_none_or(|link| link.day <= day)
            && Self::find_end(event, plan).is_none_or(|end| day < end)
    }

    /// Without those that have no day left. One in the trash stays.
    pub fn resolve_all(
        mut entries: Vec<EventEntry>,
        plans: &BTreeMap<EventId, SeriesPlan>,
    ) -> Vec<EventEntry> {
        entries.retain_mut(|entry| {
            let Some(plan) = plans.get(&Self::find_first(&entry.event)) else {
                return true;
            };
            match Self::resolve(entry, plan) {
                Some(resolved) => *entry = resolved,
                None => return entry.event.trashed_at.is_some(),
            }
            true
        });
        entries
    }

    /// The entry with the days that the plan leaves it. `None` if the next
    /// section begins before it does: another device moved it there meanwhile.
    pub fn resolve(entry: &EventEntry, plan: &SeriesPlan) -> Option<EventEntry> {
        let mut entry = entry.clone();
        let event = &mut entry.event;
        if event.source != EventSource::Mentalibra || event.recurrence.is_none() {
            return Some(entry);
        }
        let end = Self::find_end(event, plan);
        event.excluded_days = list_excluded(event, plan, end);
        if let (Some(end), Some(recurrence)) = (end, &mut event.recurrence) {
            if start_of(&event.time) >= end {
                return None;
            }
            let last_day = end.yesterday().ok()?;
            recurrence.last_date = Some(recurrence.last_date.unwrap_or(last_day).min(last_day));
        }
        Some(entry)
    }

    /// The entry with a schedule of its own, for when it leaves the others.
    /// One without any day left goes to the trash.
    pub fn detach(entry: &EventEntry, plan: &SeriesPlan) -> EventEntry {
        let is_empty = Self::resolve(entry, plan).is_none();
        let mut detached = Self::resolve(entry, plan).unwrap_or_else(|| entry.clone());
        let event = &mut detached.event;
        event.continues = None;
        if is_empty {
            event.trashed_at = event.trashed_at.or(Some(event.created_at));
        }
        detached
    }
}

/// Only those of this section: others are none of its business.
fn list_excluded(event: &Event, plan: &SeriesPlan, end: Option<Date>) -> BTreeSet<Date> {
    let start = event.continues.map(|link| link.day);
    let days = (
        start.map_or(Bound::Unbounded, Bound::Included),
        end.map_or(Bound::Unbounded, Bound::Excluded),
    );
    plan.excluded_days.range(days).copied().collect()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{
        event::{SeriesLink, test_data::*},
        event_draft::EventVisibility,
        household::{FeedId, Timestamp},
    };

    const FIRST: EventId = EventId::from_bytes([1; 16]);
    const SPLIT: Date = date(2027, 2, 2);
    const LATER: Date = date(2027, 3, 2);

    fn plan(split_days: &[Date], excluded_days: &[Date]) -> SeriesPlan {
        SeriesPlan {
            event_id: FIRST,
            split_days: split_days.iter().copied().collect(),
            excluded_days: excluded_days.iter().copied().collect(),
        }
    }

    fn section(start: Date, last_date: Option<Date>) -> EventEntry {
        let event = Event {
            series: None,
            excluded_days: BTreeSet::new(),
            time: afternoon(start),
            recurrence: Some(every_tuesday(last_date)),
            ..full_event()
        };
        let visibility = EventVisibility::Private;
        EventEntry { event, visibility }
    }

    fn rest(day: Date, last_date: Option<Date>) -> EventEntry {
        let mut rest = section(day, last_date);
        rest.event.event_id = EventId::from_bytes([2; 16]);
        rest.event.continues = Some(SeriesLink {
            event_id: FIRST,
            day,
        });
        rest
    }

    fn last_date(entry: &EventEntry) -> Option<Date> {
        entry.event.recurrence.as_ref().unwrap().last_date
    }

    #[test]
    fn each_section_ends_the_day_before_the_next_one() {
        let plan = plan(&[SPLIT, LATER], &[]);
        let end = |entry: &EventEntry| last_date(&SeriesSchedule::resolve(entry, &plan).unwrap());
        assert_eq!(end(&section(DAY, None)), Some(date(2027, 2, 1)));
        assert_eq!(end(&rest(SPLIT, None)), Some(date(2027, 3, 1)));
        assert_eq!(end(&rest(LATER, None)), None);
        // What was typed counts if it is earlier.
        let january = Some(date(2027, 1, 20));
        assert_eq!(end(&section(DAY, january)), january);
        assert_eq!(end(&section(DAY, Some(LATER))), Some(date(2027, 2, 1)));
    }

    #[test]
    fn each_section_leaves_out_only_its_own_days() {
        let days = [NEXT, SPLIT, date(2027, 2, 9), LATER];
        let plan = plan(&[SPLIT, LATER], &days);
        let excluded = |entry: &EventEntry| {
            let resolved = SeriesSchedule::resolve(entry, &plan).unwrap();
            resolved.event.excluded_days.into_iter().collect::<Vec<_>>()
        };
        assert_eq!(excluded(&section(DAY, None)), days[..1]);
        assert_eq!(excluded(&rest(SPLIT, None)), days[1..3]);
        assert_eq!(excluded(&rest(LATER, None)), days[3..]);
    }

    const NEXT: Date = date(2027, 1, 19);

    #[test]
    fn a_day_belongs_to_one_section() {
        let plan = plan(&[SPLIT, LATER], &[]);
        for (entry, days) in [
            (section(DAY, None), [true, true, false, false, false]),
            (rest(SPLIT, None), [false, false, true, true, false]),
            (rest(LATER, None), [false, false, false, false, true]),
        ] {
            let of = [date(2026, 1, 1), NEXT, SPLIT, date(2027, 3, 1), LATER];
            let is_in = |day| SeriesSchedule::is_in_section(&entry.event, &plan, day);
            assert_eq!(of.map(is_in), days);
        }
    }

    #[test]
    fn a_section_that_begins_after_its_end_is_not_there() {
        let plan = plan(&[SPLIT, LATER], &[]);
        for start in [SPLIT, LATER] {
            assert_eq!(SeriesSchedule::resolve(&section(start, None), &plan), None);
        }
        let mut late = rest(SPLIT, None);
        late.event.time = afternoon(LATER);
        assert_eq!(SeriesSchedule::resolve(&late, &plan), None);
        let mut trashed = late.clone();
        trashed.event.trashed_at = Some(Timestamp { unix_millis: 1 });
        let plans = BTreeMap::from([(FIRST, plan.clone())]);
        let left = SeriesSchedule::resolve_all(vec![late.clone(), trashed.clone()], &plans);
        assert_eq!(left, [trashed]);
        let detached = SeriesSchedule::detach(&late, &plan).event;
        assert_eq!(detached.trashed_at, Some(late.event.created_at));
        assert_eq!(detached.continues, None);
    }

    #[test]
    fn a_section_that_leaves_the_others_keeps_its_days() {
        let plan = plan(&[SPLIT, LATER], &[NEXT, date(2027, 2, 9)]);
        let detached = SeriesSchedule::detach(&rest(SPLIT, None), &plan);
        assert_eq!(detached.event.continues, None);
        assert_eq!(detached.event.trashed_at, None);
        assert_eq!(detached.event.excluded_days, [date(2027, 2, 9)].into());
        assert_eq!(last_date(&detached), Some(date(2027, 3, 1)));
    }

    #[test]
    fn a_plan_is_only_for_what_comes_back_here() {
        let plan = plan(&[SPLIT], &[NEXT]);
        let mut single = section(LATER, None);
        single.event.recurrence = None;
        let mut fetched = section(DAY, None);
        fetched.event.source = EventSource::Feed(FeedId::from_bytes([3; 16]));
        for entry in [single, fetched] {
            assert_eq!(SeriesSchedule::resolve(&entry, &plan), Some(entry));
        }
        let entries = vec![section(DAY, None)];
        let unplanned = SeriesSchedule::resolve_all(entries.clone(), &BTreeMap::new());
        assert_eq!(unplanned, entries);
    }
}
