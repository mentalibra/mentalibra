//! Translates between the plan of a series and the document of its area.

use std::collections::BTreeMap;

use crate::{
    area_schema as schema,
    day_marks::DayMarks,
    entry_fields::EntryFields,
    event::SeriesPlan,
    household::{AreaDocument, EventId},
};

/// Writes and reads the plan at the first event of a series, each day on its
/// own.
#[derive(Debug)]
pub struct SeriesPlanDocumentMapper;

impl SeriesPlanDocumentMapper {
    /// Writes only what differs.
    pub fn write(mut area: AreaDocument, plan: &SeriesPlan) -> AreaDocument {
        let stored = Self::read(&area, plan.event_id);
        let mut changes =
            DayMarks::find_changes(schema::SPLIT, &stored.split_days, &plan.split_days);
        changes.extend(DayMarks::find_changes(
            schema::EXCLUDED,
            &stored.excluded_days,
            &plan.excluded_days,
        ));
        let prefix = schema::event_prefix(plan.event_id);
        EntryFields::write(&mut area.document, &prefix, changes);
        area
    }

    /// Without any days if there is none, also if there is no such event.
    pub fn read(area: &AreaDocument, event_id: EventId) -> SeriesPlan {
        SeriesPlan {
            event_id,
            split_days: DayMarks::read(area, event_id, schema::SPLIT),
            excluded_days: DayMarks::read(area, event_id, schema::EXCLUDED),
        }
    }

    /// The plans of these series, once each.
    pub fn read_all(
        area: &AreaDocument,
        event_ids: impl IntoIterator<Item = EventId>,
    ) -> BTreeMap<EventId, SeriesPlan> {
        let mut plans = BTreeMap::new();
        for event_id in event_ids {
            plans
                .entry(event_id)
                .or_insert_with(|| Self::read(area, event_id));
        }
        plans
    }
}

#[cfg(test)]
mod tests {
    use automerge::{AutoCommit, transaction::Transactable};
    use jiff::{ToSpan, civil::Date, civil::date};

    use super::*;
    use crate::{
        event::{DateRange, Event, EventRule, SeriesLink, test_data::*},
        event_document_mapper::EventDocumentMapper,
        event_draft::{EventEntry, EventVisibility},
        household::AreaId,
        occurrence_times::OccurrenceTimes,
        series_schedule::SeriesSchedule,
        visibility::Visibility,
    };

    const FIRST: EventId = EventId::from_bytes([1; 16]);
    const SPLIT: Date = date(2027, 2, 2);
    const LATER: Date = date(2027, 3, 2);

    fn empty() -> AreaDocument {
        AreaDocument {
            area_id: AreaId::from_bytes([1; 16]),
            document: AutoCommit::new(),
        }
    }

    fn plan(split_days: &[Date], excluded_days: &[Date]) -> SeriesPlan {
        SeriesPlan {
            event_id: FIRST,
            split_days: split_days.iter().copied().collect(),
            excluded_days: excluded_days.iter().copied().collect(),
        }
    }

    #[test]
    fn a_plan_is_read_as_it_was_written() {
        assert_eq!(
            SeriesPlanDocumentMapper::read(&empty(), FIRST),
            plan(&[], &[])
        );
        let mut area = empty();
        for wanted in [
            plan(&[SPLIT, LATER], &[DAY]),
            plan(&[LATER], &[]),
            plan(&[], &[SPLIT]),
        ] {
            area = SeriesPlanDocumentMapper::write(area, &wanted);
            let other = EventId::from_bytes([2; 16]);
            let plans = SeriesPlanDocumentMapper::read_all(&area, [FIRST, other, FIRST]);
            assert_eq!(plans.len(), 2);
            assert_eq!(plans[&FIRST], wanted);
            assert_eq!(plans[&other].split_days.len(), 0);
        }
    }

    #[test]
    fn nothing_is_written_that_is_there_already() {
        let mut area = SeriesPlanDocumentMapper::write(empty(), &plan(&[SPLIT], &[DAY]));
        area.document.commit();
        let area = SeriesPlanDocumentMapper::write(area, &plan(&[SPLIT], &[DAY]));
        assert_eq!(area.document.pending_ops(), 0);
    }

    #[test]
    fn a_split_stays_if_another_device_takes_it_back_at_the_same_time() {
        let mut one = SeriesPlanDocumentMapper::write(empty(), &plan(&[SPLIT], &[]));
        one.document.commit();
        let mut other = AreaDocument {
            area_id: one.area_id,
            document: one.document.fork(),
        };
        one = SeriesPlanDocumentMapper::write(one, &plan(&[], &[]));
        // The other one takes it back too, and then splits there once more.
        other = SeriesPlanDocumentMapper::write(other, &plan(&[], &[]));
        other = SeriesPlanDocumentMapper::write(other, &plan(&[SPLIT, LATER], &[]));
        one.document.commit();
        other.document.commit();
        one.document.merge(&mut other.document).unwrap();
        let merged = SeriesPlanDocumentMapper::read(&one, FIRST);
        assert_eq!(merged, plan(&[SPLIT, LATER], &[]));
    }

    fn daily(event_id: EventId, continues: Option<SeriesLink>) -> EventEntry {
        let mut recurrence = every_tuesday(None);
        if let EventRule::Rhythm(rhythm) = &mut recurrence.rule {
            rhythm.rhythm = crate::task::Rhythm::Days;
        }
        EventEntry {
            event: Event {
                event_id,
                continues,
                series: None,
                busy_id: None,
                recurrence: Some(recurrence),
                excluded_days: [].into(),
                ..full_event()
            },
            visibility: EventVisibility::Shared,
        }
    }

    fn list_week(area: &AreaDocument) -> usize {
        let entries = EventDocumentMapper::list(area, Visibility::Shared);
        let series = entries.iter().map(|entry| &entry.event);
        let series = series.map(SeriesSchedule::find_first);
        let plans = SeriesPlanDocumentMapper::read_all(area, series);
        let entries = SeriesSchedule::resolve_all(entries, &plans);
        let days = DateRange {
            first_day: DAY,
            last_day: DAY.saturating_add(6.days()),
        };
        OccurrenceTimes::list_events(entries, days).len()
    }

    /// Another member can write any link into the family area.
    #[test]
    fn a_link_that_leads_nowhere_or_back_changes_nothing() {
        let [other, unknown] = [2, 3].map(|number| EventId::from_bytes([number; 16]));
        let day = DAY;
        let link = |event_id| Some(SeriesLink { event_id, day });
        for (first, second) in [
            (link(FIRST), None),
            (link(other), link(FIRST)),
            (link(unknown), link(unknown)),
        ] {
            let area = EventDocumentMapper::write(empty(), &daily(FIRST, first));
            let area = EventDocumentMapper::write(area, &daily(other, second));
            assert_eq!(list_week(&area), 14);
        }
    }

    #[test]
    fn a_plan_with_very_many_days_is_read_fast() {
        let day = |number: i32| date(2030, 1, 1).saturating_add(number.days());
        let days: Vec<_> = (0..20_000).map(day).collect();
        let mut area = SeriesPlanDocumentMapper::write(empty(), &plan(&days, &days));
        area = EventDocumentMapper::write(area, &{
            let mut first = daily(FIRST, None);
            first.event.excluded_days = days.iter().copied().collect();
            first
        });
        for number in 0..50 {
            let link = SeriesLink {
                event_id: FIRST,
                day: day(i32::from(number)),
            };
            let entry = daily(EventId::from_bytes([number + 100; 16]), Some(link));
            area = EventDocumentMapper::write(area, &entry);
        }
        let begin = std::time::Instant::now();
        list_week(&area);
        assert!(begin.elapsed() < std::time::Duration::from_secs(5));
    }
}
