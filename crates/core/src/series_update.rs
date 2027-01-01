//! Changing single days of a series, or all from a day on.

use std::collections::BTreeSet;

use jiff::civil::Date;

use crate::{
    event::{Event, SeriesLink, SeriesPlan},
    event_draft::{EventEntry, EventProblem, EventVisibility, SeriesChange, SeriesEntries},
    event_identifiers::EventIdentifiers,
    event_schedule_factory::EventScheduleFactory,
    event_update::EventUpdate,
    household::{BusyId, EventId, Timestamp},
    local_time::LocalTime,
    occurrence_times::OccurrenceTimes,
    series_schedule::SeriesSchedule,
};

/// Brings what is decided about one day, or from a day on, into a series. A day
/// that is different becomes an event of its own, and the series leaves it
/// out. What is different from a day on becomes another section of the series.
#[derive(Debug)]
pub struct SeriesUpdate;

impl SeriesUpdate {
    /// Which event takes the place of the day. Every device gets the same, so
    /// there is only one even if two change the day at the same time.
    pub fn find_replacement(event: &Event, day: Date) -> EventId {
        EventIdentifiers::from_series(link_to(event, day))
    }

    /// The event that takes the place of the day, still the same as the
    /// section. `None` if that does not take place on that day.
    pub fn copy_day(section: &EventEntry, day: Date, now: Timestamp) -> Option<EventEntry> {
        let EventEntry { event, visibility } = section;
        if event.excluded_days.contains(&day) {
            return None;
        }
        let link = link_to(event, day);
        let is_busy = *visibility == EventVisibility::BusyOnly;
        Some(EventEntry {
            event: Event {
                event_id: EventIdentifiers::from_series(link),
                time: OccurrenceTimes::find_on(event, day)?,
                recurrence: None,
                excluded_days: BTreeSet::new(),
                series: Some(link),
                continues: None,
                busy_id: is_busy.then(|| EventIdentifiers::block_from_series(link)),
                created_at: now,
                ..event.clone()
            },
            visibility: *visibility,
        })
    }

    /// Without the day.
    pub fn exclude(mut plan: SeriesPlan, day: Date) -> SeriesPlan {
        plan.excluded_days.insert(day);
        plan
    }

    /// With the day again.
    pub fn include(mut plan: SeriesPlan, day: Date) -> SeriesPlan {
        plan.excluded_days.remove(&day);
        plan
    }

    /// The section that goes on from the day on, still the same as this one,
    /// and the plan with it. Every device gets the same section for the same
    /// day. `None` if this one does not take place on that day.
    pub fn split(
        section: &EventEntry,
        mut plan: SeriesPlan,
        day: Date,
        now: Timestamp,
    ) -> Option<(EventEntry, SeriesPlan)> {
        let EventEntry { event, visibility } = section;
        let link = link_to(event, day);
        let is_busy = *visibility == EventVisibility::BusyOnly;
        let recurrence = event.recurrence.as_ref()?;
        let rest = Event {
            event_id: EventIdentifiers::from_rest(link),
            time: OccurrenceTimes::find_on(event, day)?,
            recurrence: Some(EventScheduleFactory::begin_on(recurrence, day)),
            excluded_days: BTreeSet::new(),
            series: None,
            continues: Some(link),
            busy_id: is_busy.then(|| EventIdentifiers::block_from_rest(link)),
            created_at: now,
            ..event.clone()
        };
        plan.split_days.insert(day);
        let visibility = *visibility;
        Some((
            EventEntry {
                event: rest,
                visibility,
            },
            plan,
        ))
    }

    /// Nothing goes on for this section from the day on. Days that were
    /// changed on their own go to the trash with it.
    pub fn end(entries: SeriesEntries, day: Date, local_time: &LocalTime) -> SeriesChange {
        let SeriesEntries {
            section,
            mut plan,
            changed_days,
            ..
        } = entries;
        let removed = changed_days.into_iter().filter(|entry| {
            let link = entry.event.series.filter(|link| link.day >= day);
            link.is_some_and(|link| SeriesSchedule::is_in_section(&section.event, &plan, link.day))
        });
        let mut entries: Vec<_> = removed
            .map(|entry| EventUpdate::trash(entry, local_time))
            .collect();
        plan.split_days.insert(day);
        entries.push(section);
        SeriesChange { entries, plan }
    }

    /// Takes that back, with the changed days that went to the trash at that
    /// moment. `None` if it did not end there, or something else goes on from
    /// that day on by now.
    pub fn resume(
        entries: SeriesEntries,
        day: Date,
        ended_at: Timestamp,
        draw_busy_id: impl FnMut() -> BusyId,
    ) -> Option<SeriesChange> {
        let SeriesEntries {
            section,
            mut plan,
            further_sections,
            changed_days,
        } = entries;
        let goes_on = further_sections
            .iter()
            .any(|later| goes_on_from(later, day));
        if goes_on || !plan.split_days.remove(&day) {
            return None;
        }
        let mut entries = restore_days(changed_days, ended_at, draw_busy_id);
        entries.push(section);
        Some(SeriesChange { entries, plan })
    }

    /// The section in the trash, with the days of it that were changed on
    /// their own. What goes on after it stays.
    pub fn trash(entries: SeriesEntries, local_time: &LocalTime) -> SeriesChange {
        let SeriesEntries {
            section,
            plan,
            changed_days,
            ..
        } = entries;
        let is_part = |entry: &EventEntry| {
            entry
                .event
                .series
                .is_some_and(|link| SeriesSchedule::is_in_section(&section.event, &plan, link.day))
        };
        let mut entries: Vec<_> = changed_days.into_iter().filter(is_part).collect();
        entries.push(section);
        let entries = entries.into_iter();
        let entries = entries.map(|entry| EventUpdate::trash(entry, local_time));
        SeriesChange {
            entries: entries.collect(),
            plan,
        }
    }

    /// Brings back what went to the trash together. The section before may
    /// have been prolonged meanwhile, and ends again where this one begins.
    pub fn restore(
        entries: SeriesEntries,
        mut draw_busy_id: impl FnMut() -> BusyId,
    ) -> SeriesChange {
        let SeriesEntries {
            section,
            mut plan,
            changed_days,
            ..
        } = entries;
        let mut entries = match section.event.trashed_at {
            Some(trashed_at) => restore_days(changed_days, trashed_at, &mut draw_busy_id),
            None => Vec::new(),
        };
        plan.split_days
            .extend(section.event.continues.map(|link| link.day));
        entries.push(EventUpdate::restore(section, draw_busy_id()));
        SeriesChange { entries, plan }
    }

    /// The plan that lets the section go on until the last date that was
    /// typed. Where it only ended before, it does not any more.
    pub fn prolong(
        section: &Event,
        mut plan: SeriesPlan,
        further_sections: &[EventEntry],
    ) -> Result<SeriesPlan, EventProblem> {
        let last_date = section.recurrence.as_ref().and_then(|it| it.last_date);
        let last_date = last_date.unwrap_or(Date::MAX);
        let start = section.continues.map(|link| link.day);
        let is_covered = |day: &Date| Some(*day) > start && *day <= last_date;
        let is_in_the_way = |later: &EventEntry| {
            let link = later.event.continues.filter(|link| is_covered(&link.day));
            link.is_some_and(|link| {
                later.event.trashed_at.is_none() && plan.split_days.contains(&link.day)
            })
        };
        if further_sections.iter().any(is_in_the_way) {
            return Err(EventProblem::SeriesGoesOn);
        }
        plan.split_days.retain(|day| !is_covered(day));
        Ok(plan)
    }
}

fn link_to(event: &Event, day: Date) -> SeriesLink {
    SeriesLink {
        event_id: SeriesSchedule::find_first(event),
        day,
    }
}

fn goes_on_from(section: &EventEntry, day: Date) -> bool {
    let event = &section.event;
    event.trashed_at.is_none() && event.continues.is_some_and(|link| link.day == day)
}

fn restore_days(
    changed_days: Vec<EventEntry>,
    trashed_at: Timestamp,
    mut draw_busy_id: impl FnMut() -> BusyId,
) -> Vec<EventEntry> {
    let trashed = changed_days.into_iter();
    let trashed = trashed.filter(|entry| entry.event.trashed_at == Some(trashed_at));
    trashed
        .map(|entry| EventUpdate::restore(entry, draw_busy_id()))
        .collect()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::{event::test_data::*, household::BusyId};

    use EventVisibility::{BusyOnly, Private, Shared};

    const NOW: Timestamp = Timestamp { unix_millis: 99 };
    const NEXT: Date = date(2027, 1, 19);

    fn series(visibility: EventVisibility) -> EventEntry {
        let event = Event {
            series: None,
            continues: None,
            ..full_event()
        };
        EventEntry { event, visibility }
    }

    #[test]
    fn a_copied_day_is_like_the_series_but_an_event_of_its_own() {
        for visibility in [Shared, BusyOnly, Private] {
            let series = series(visibility);
            let link = SeriesLink {
                event_id: series.event.event_id,
                day: NEXT,
            };
            let expected = EventEntry {
                event: Event {
                    event_id: SeriesUpdate::find_replacement(&series.event, NEXT),
                    time: afternoon(NEXT),
                    recurrence: None,
                    excluded_days: BTreeSet::new(),
                    series: Some(link),
                    continues: None,
                    busy_id: (visibility == BusyOnly)
                        .then(|| EventIdentifiers::block_from_series(link)),
                    created_at: NOW,
                    ..series.event.clone()
                },
                visibility,
            };
            assert_ne!(expected.event.busy_id, Some(BusyId::from_bytes([9; 16])));
            assert_ne!(expected.event.event_id, series.event.event_id);
            assert_eq!(SeriesUpdate::copy_day(&series, NEXT, NOW), Some(expected));
        }
    }

    #[test]
    fn a_day_the_series_does_not_have_is_not_copied() {
        let excluded = date(2027, 1, 12);
        let after_the_end = date(2027, 7, 6);
        for day in [excluded, date(2027, 1, 6), after_the_end] {
            assert_eq!(SeriesUpdate::copy_day(&series(Shared), day, NOW), None);
        }
        let single = EventEntry {
            event: plain_event(),
            visibility: Shared,
        };
        assert_eq!(SeriesUpdate::copy_day(&single, DAY, NOW), None);
    }

    #[test]
    fn a_day_that_comes_back_leaves_the_plan_as_it_was() {
        let excluded = date(2027, 1, 12);
        let plan = plan(&[], &[excluded]);
        let without = SeriesUpdate::exclude(plan.clone(), NEXT);
        assert_eq!(without.excluded_days, [excluded, NEXT].into());
        assert_eq!(SeriesUpdate::include(without, NEXT), plan);
    }

    fn plan(split_days: &[Date], excluded_days: &[Date]) -> SeriesPlan {
        SeriesPlan {
            event_id: EventId::from_bytes([1; 16]),
            split_days: split_days.iter().copied().collect(),
            excluded_days: excluded_days.iter().copied().collect(),
        }
    }

    #[test]
    fn a_rest_is_like_the_series_and_names_the_first_one() {
        const LATER: Date = date(2027, 2, 2);
        for visibility in [Shared, BusyOnly, Private] {
            let series = series(visibility);
            let split = |section: &EventEntry, plan, day| {
                SeriesUpdate::split(section, plan, day, NOW).unwrap()
            };
            let link = |day| SeriesLink {
                event_id: series.event.event_id,
                day,
            };
            let (rest, first_plan) = split(&series, plan(&[], &[]), NEXT);
            assert_eq!(first_plan, plan(&[NEXT], &[]));
            let mut recurrence = every_tuesday(Some(date(2027, 6, 29)));
            if let crate::event::EventRule::Rhythm(rhythm) = &mut recurrence.rule {
                rhythm.start = NEXT;
            }
            let expected = EventEntry {
                event: Event {
                    event_id: EventIdentifiers::from_rest(link(NEXT)),
                    time: afternoon(NEXT),
                    recurrence: Some(recurrence),
                    excluded_days: BTreeSet::new(),
                    series: None,
                    continues: Some(link(NEXT)),
                    busy_id: (visibility == BusyOnly)
                        .then(|| EventIdentifiers::block_from_rest(link(NEXT))),
                    created_at: NOW,
                    ..series.event.clone()
                },
                visibility,
            };
            assert_eq!(rest, expected);
            let day = SeriesUpdate::find_replacement(&series.event, NEXT);
            assert_ne!(rest.event.event_id, day);
            assert_eq!(SeriesUpdate::find_replacement(&rest.event, NEXT), day);
            let (later, both) = split(&rest, first_plan, LATER);
            assert_eq!(later.event.continues, Some(link(LATER)));
            assert_eq!(both, plan(&[NEXT, LATER], &[]));
        }
    }

    #[test]
    fn what_has_no_such_day_cannot_go_on_from_it() {
        let split = |entry: &EventEntry, day| SeriesUpdate::split(entry, plan(&[], &[]), day, NOW);
        assert_eq!(split(&series(Shared), date(2027, 1, 6)), None);
        let single = EventEntry {
            event: plain_event(),
            visibility: Shared,
        };
        assert_eq!(split(&single, DAY), None);
    }

    #[test]
    fn what_a_section_was_part_of_does_not_go_on() {
        let first = series(Shared);
        let (rest, _) = SeriesUpdate::split(&first, plan(&[], &[]), SPLIT, NOW).unwrap();
        let copy = SeriesUpdate::copy_day(&rest, LATER, NOW).unwrap();
        assert_eq!(copy.event.continues, None);
        // Only a hostile device can write a series that replaces a day.
        let mut odd = first;
        odd.event.series = Some(link_to(&odd.event, DAY));
        let (rest, _) = SeriesUpdate::split(&odd, plan(&[], &[]), SPLIT, NOW).unwrap();
        assert_eq!(rest.event.series, None);
    }

    const SPLIT: Date = date(2027, 2, 2);
    const LATER: Date = date(2027, 3, 2);
    const LAST: Date = date(2027, 4, 6);
    const EARLIER: Timestamp = Timestamp { unix_millis: 5 };
    const BLOCK: BusyId = BusyId::from_bytes([8; 16]);

    fn local_time() -> LocalTime {
        LocalTime {
            now: NOW,
            today: DAY,
            time_zone: "UTC".into(),
        }
    }

    fn section_from(day: Date) -> EventEntry {
        let first = series(Shared);
        let (rest, _) = SeriesUpdate::split(&first, plan(&[], &[]), day, NOW).unwrap();
        rest
    }

    fn trashed(mut entry: EventEntry, at: Timestamp) -> EventEntry {
        entry.event.trashed_at = Some(at);
        entry
    }

    /// Changed days before, in and after the section that begins at the split.
    fn entries(section: EventEntry, split_days: &[Date]) -> SeriesEntries {
        let first = series(Shared);
        let changed = |day| SeriesUpdate::copy_day(&first, day, NOW).unwrap();
        SeriesEntries {
            section,
            plan: plan(split_days, &[]),
            further_sections: Vec::new(),
            changed_days: [NEXT, SPLIT, date(2027, 2, 16), LATER, LAST]
                .map(changed)
                .into(),
        }
    }

    fn trashed_days(change: &SeriesChange) -> Vec<Date> {
        let trashed = change.entries.iter();
        let trashed = trashed.filter(|entry| entry.event.trashed_at == Some(NOW));
        trashed
            .filter_map(|entry| Some(entry.event.series?.day))
            .collect()
    }

    #[test]
    fn a_section_that_ends_takes_its_later_changed_days_along() {
        let entries = entries(series(Shared), &[LATER]);
        let section = entries.section.clone();
        let change = SeriesUpdate::end(entries, SPLIT, &local_time());
        assert_eq!(change.plan, plan(&[SPLIT, LATER], &[]));
        assert_eq!(trashed_days(&change), [SPLIT, date(2027, 2, 16)]);
        assert_eq!(change.entries.len(), 3);
        assert_eq!(change.entries.last(), Some(&section));
    }

    #[test]
    fn a_section_that_ended_goes_on_with_what_went_along() {
        let mut ended = entries(series(Shared), &[SPLIT, LATER]);
        // One was already in the trash, and one never was.
        ended.changed_days[0].event.trashed_at = Some(EARLIER);
        ended.changed_days[1].event.trashed_at = Some(NOW);
        let resume = |entries, day| SeriesUpdate::resume(entries, day, NOW, || BLOCK);
        let change = resume(ended.clone(), SPLIT).unwrap();
        assert_eq!(change.plan, plan(&[LATER], &[]));
        let mut back = ended.changed_days[1].clone();
        back.event.trashed_at = None;
        assert_eq!(change.entries, [back, ended.section.clone()]);
        // It did not end there.
        assert_eq!(resume(ended.clone(), date(2027, 2, 16)), None);
        // What goes on after another day, or lies in the trash, is no obstacle.
        let with = |later| SeriesEntries {
            further_sections: vec![later],
            ..ended.clone()
        };
        assert!(resume(with(section_from(LATER)), SPLIT).is_some());
        assert!(resume(with(trashed(section_from(SPLIT), EARLIER)), SPLIT).is_some());
        assert_eq!(resume(with(section_from(SPLIT)), SPLIT), None);
    }

    #[test]
    fn a_section_goes_to_the_trash_and_comes_back_with_its_changed_days() {
        let before = entries(section_from(SPLIT), &[SPLIT, LATER]);
        let change = SeriesUpdate::trash(before.clone(), &local_time());
        assert_eq!(change.plan, before.plan);
        assert_eq!(trashed_days(&change), [SPLIT, date(2027, 2, 16)]);
        assert_eq!(change.entries.len(), 3);
        let mut days = change.entries;
        let section = days.pop().unwrap();
        assert_eq!(section, trashed(before.section.clone(), NOW));

        // The one before was prolonged meanwhile, and one day went earlier.
        days.push(trashed(before.changed_days[0].clone(), EARLIER));
        let entries = SeriesEntries {
            section,
            plan: plan(&[LATER], &[]),
            further_sections: Vec::new(),
            changed_days: days,
        };
        let back = SeriesUpdate::restore(entries, || BLOCK);
        assert_eq!(back.plan, plan(&[SPLIT, LATER], &[]));
        let [first, second, section] = &back.entries[..] else {
            panic!("only what went together comes back");
        };
        assert_eq!(
            [first, second],
            [&before.changed_days[1], &before.changed_days[2]]
        );
        assert_eq!(section, &before.section);
    }

    #[test]
    fn what_is_not_in_the_trash_brings_nothing_back() {
        let mut entries = entries(series(Shared), &[]);
        entries.changed_days[0].event.trashed_at = Some(EARLIER);
        let section = entries.section.clone();
        let back = SeriesUpdate::restore(entries, || BLOCK);
        assert_eq!(back.entries, [section]);
        assert_eq!(back.plan, plan(&[], &[]));
    }

    #[test]
    fn a_later_last_date_takes_ends_out_of_the_way_but_no_sections() {
        let prolong = |section: &EventEntry, last_date, split_days: &[Date], later: &[_]| {
            let mut section = section.event.clone();
            section.recurrence.as_mut().unwrap().last_date = last_date;
            SeriesUpdate::prolong(&section, plan(split_days, &[]), later)
        };
        let first = series(Shared);
        let all = [NEXT, SPLIT, LATER];
        let kept = |days: &[Date]| Ok(plan(days, &[]));
        // Up to and with the last date, and without one all of them.
        assert_eq!(
            prolong(&first, Some(SPLIT), &all, &[]),
            kept(&[LATER]),
            "with the last date"
        );
        let day_before = date(2027, 2, 1);
        assert_eq!(
            prolong(&first, Some(day_before), &all, &[]),
            kept(&[SPLIT, LATER])
        );
        assert_eq!(prolong(&first, None, &all, &[]), kept(&[]));
        // Where the section itself begins stays, and what is before it.
        let middle = section_from(SPLIT);
        assert_eq!(prolong(&middle, None, &all, &[]), kept(&[NEXT, SPLIT]));

        let goes_on = Err(EventProblem::SeriesGoesOn);
        let later = [section_from(LATER)];
        assert_eq!(prolong(&first, None, &all, &later), goes_on);
        assert_eq!(prolong(&first, Some(LATER), &all, &later), goes_on);
        assert_eq!(prolong(&first, Some(SPLIT), &all, &later), kept(&[LATER]));
        // In the trash, or not in the plan any more, it is not in the way.
        let in_the_trash = [trashed(section_from(LATER), EARLIER)];
        assert_eq!(prolong(&first, None, &all, &in_the_trash), kept(&[]));
        assert_eq!(prolong(&first, None, &[SPLIT], &later), kept(&[]));
    }
}
