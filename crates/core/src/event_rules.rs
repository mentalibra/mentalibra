//! Rules for events.

use jiff::civil::{Date, Time};

use crate::{
    event::{CalendarEntry, CalendarSubject, EventRule, EventSource, EventTime},
    event_draft::{
        EventDraft, EventEdit, EventEditProblem, EventEntry, EventProblem, EventRhythmDraft,
        EventVisibility,
    },
    event_schedule_factory::{EventScheduleFactory, start_of},
    occurrence_times::OccurrenceTimes,
    task::Rhythm,
    task_draft::EditStep,
    task_rules::MAX_EVERY,
};

/// Most characters of a title or a place.
pub(crate) const MAX_TEXT_CHARS: usize = 200;

/// Most days an event that comes back can last. So a calendar never has to
/// look far into the past.
const MAX_REPEATED_DAYS: i32 = 31;

/// Decides what may be saved as an event.
#[derive(Debug)]
pub struct EventRules;

impl EventRules {
    /// What is wrong with the draft, if anything is.
    pub fn check(draft: &EventDraft) -> Result<(), EventProblem> {
        if draft.title.trim().is_empty() {
            return Err(EventProblem::TitleMissing);
        }
        if draft.title.chars().count() > MAX_TEXT_CHARS {
            return Err(EventProblem::TitleTooLong);
        }
        let place = draft.place.as_deref().unwrap_or_default();
        if place.chars().count() > MAX_TEXT_CHARS {
            return Err(EventProblem::PlaceTooLong);
        }
        if !ends_after_start(&draft.time) {
            return Err(EventProblem::EndBeforeStart);
        }
        let rhythm = draft.rhythm.as_ref();
        rhythm.map_or(Ok(()), |rhythm| check_rhythm(rhythm, &draft.time))
    }

    /// What is left to do about an edit, or what is in the way. `current` is
    /// what the form would show now.
    ///
    /// Like with a task, whoever changes the time or what others see must have
    /// seen what it is by now.
    pub fn check_edit(
        entry: &EventEntry,
        edit: &EventEdit,
        current: &EventDraft,
    ) -> Result<EditStep, EventEditProblem> {
        let EventEdit { before, after } = edit;
        Self::check(after).map_err(EventEditProblem::Invalid)?;
        let outdated = Err(EventEditProblem::OutOfDate);
        if entry.event.trashed_at.is_some() || !Self::can_edit(entry) {
            return outdated;
        }
        // A rhythm may begin later than it was typed.
        let wanted =
            EventScheduleFactory::change(&entry.event, edit).map_err(EventEditProblem::Invalid)?;
        let shown = |draft: &EventDraft| (draft.visibility, draft.busy_reason);
        let is_moved = shown(before) != shown(after);
        if is_moved && shown(current) == shown(after) {
            // The first try got that far. Whatever changed since then counts.
            let wanted = EventDraft {
                time: wanted.0,
                ..after.clone()
            };
            return if *current == wanted {
                Ok(EditStep::AlreadyDone)
            } else {
                outdated
            };
        }
        let is_expected = if is_moved && after.visibility != EventVisibility::Private {
            current == before
        } else {
            shown(current) == shown(before)
        };
        let is_same_time = (&current.time, &current.rhythm) == (&before.time, &before.rhythm);
        let has_new_time = (&before.time, &before.rhythm) != (&after.time, &after.rhythm);
        let is_there_already =
            (&entry.event.time, &entry.event.recurrence) == (&wanted.0, &wanted.1);
        if is_expected && (!has_new_time || is_same_time || is_there_already) {
            Ok(EditStep::Apply)
        } else {
            outdated
        }
    }

    /// Whether it belongs to Mentalibra. Whatever comes from another calendar
    /// is changed only there.
    pub fn is_own(entry: &EventEntry) -> bool {
        entry.event.source == EventSource::Mentalibra
    }

    /// Whether a single day of it can be changed: it comes back, and this day
    /// is one of its own, even if it is excluded by now.
    pub fn has_day(entry: &EventEntry, day: Date) -> bool {
        entry.event.trashed_at.is_none()
            && Self::can_edit(entry)
            && OccurrenceTimes::find_on(&entry.event, day).is_some()
    }

    /// Whether something else can go on from this day on: it takes place then,
    /// and also before. From the first day on, that would be all of it.
    pub fn has_rest(entry: &EventEntry, day: Date) -> bool {
        Self::has_day(entry, day)
            && !entry.event.excluded_days.contains(&day)
            && start_of(&entry.event.time) < day
    }

    /// Whether it lasts whole days and comes from a feed, like holidays. That
    /// is good to know, but nothing to do.
    pub fn is_notice(entry: &CalendarEntry) -> bool {
        let CalendarSubject::Event(occurrence) = &entry.subject else {
            return false;
        };
        let source = occurrence.entry.event.source;
        entry.hours.is_none() && matches!(source, EventSource::Feed(_))
    }

    /// Whether this app may change it and knows when it takes place. It could
    /// only guess at the rule of another calendar.
    pub fn can_edit(entry: &EventEntry) -> bool {
        let recurrence = entry.event.recurrence.as_ref();
        Self::is_own(entry)
            && !recurrence
                .is_some_and(|recurrence| matches!(recurrence.rule, EventRule::Imported(_)))
    }
}

/// How many days it touches, at least one if it ends after it starts. At
/// midnight the day that begins is not touched any more.
pub(crate) fn count_days(time: &EventTime) -> i32 {
    match time {
        EventTime::AllDay {
            first_day,
            last_day,
        } => (*last_day - *first_day).get_days() + 1,
        EventTime::Timed {
            start,
            end,
            end_time,
            ..
        } => {
            let ends_at_midnight = *end_time == Time::midnight() && end > start;
            (*end - *start).get_days() + i32::from(!ends_at_midnight)
        }
    }
}

pub(crate) fn ends_after_start(time: &EventTime) -> bool {
    match time {
        EventTime::AllDay {
            first_day,
            last_day,
        } => first_day <= last_day,
        EventTime::Timed {
            start,
            start_time,
            end,
            end_time,
            ..
        } => (start, start_time) <= (end, end_time),
    }
}

/// Whether something that comes back does not last too long for it.
pub(crate) fn can_repeat(time: &EventTime) -> bool {
    count_days(time) <= MAX_REPEATED_DAYS
}

fn check_rhythm(draft: &EventRhythmDraft, time: &EventTime) -> Result<(), EventProblem> {
    if !(1..=MAX_EVERY).contains(&draft.rhythm.every) {
        return Err(EventProblem::EveryOutOfRange);
    }
    match &draft.rhythm.rhythm {
        Rhythm::Weeks { weekdays } if weekdays.is_empty() => Err(EventProblem::NoWeekday),
        _ if !can_repeat(time) => Err(EventProblem::TooLongToRepeat),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use jiff::civil::{Weekday, date, time};

    use super::*;
    use crate::{
        event::{BusyCategory, BusyReason, Event, EventRecurrence, test_data::*},
        feed::test_data::FEED_ID,
        household::Timestamp,
        task_draft::RhythmDraft,
    };

    const SHARED: EventVisibility = EventVisibility::Shared;
    const BUSY: EventVisibility = EventVisibility::BusyOnly;
    const PRIVATE: EventVisibility = EventVisibility::Private;

    fn draft(visibility: EventVisibility) -> EventDraft {
        EventDraft {
            title: "Gymnastics".into(),
            place: None,
            time: afternoon(DAY),
            rhythm: None,
            person_ids: BTreeSet::new(),
            visibility,
            busy_reason: BusyReason::BusyOnly,
        }
    }

    fn weekly(every: u16, weekdays: Vec<Weekday>) -> Option<EventRhythmDraft> {
        Some(EventRhythmDraft {
            rhythm: RhythmDraft {
                every,
                rhythm: Rhythm::Weeks { weekdays },
            },
            last_date: None,
        })
    }

    #[test]
    fn a_title_and_a_place_have_at_most_200_characters() {
        let check = |title: &str, place: &str| {
            EventRules::check(&EventDraft {
                title: title.into(),
                place: Some(place.into()),
                ..draft(SHARED)
            })
        };
        let long = "ü".repeat(200);
        assert_eq!(check(&long, &long), Ok(()));
        for title in ["", " \t"] {
            assert_eq!(check(title, ""), Err(EventProblem::TitleMissing));
        }
        let too_long = format!("{long}ü");
        assert_eq!(check(&too_long, ""), Err(EventProblem::TitleTooLong));
        assert_eq!(check("x", &too_long), Err(EventProblem::PlaceTooLong));
    }

    #[test]
    fn an_event_does_not_end_before_it_starts() {
        let check = |time| {
            EventRules::check(&EventDraft {
                time,
                ..draft(SHARED)
            })
        };
        let timed = |start_hour, end, end_hour| EventTime::Timed {
            start: DAY,
            start_time: time(start_hour, 0, 0, 0),
            end,
            end_time: time(end_hour, 0, 0, 0),
            time_zone: "Europe/Berlin".into(),
        };
        let (before, after) = (DAY.yesterday().unwrap(), DAY.tomorrow().unwrap());
        let backwards = Err(EventProblem::EndBeforeStart);
        for (time, expected) in [
            (timed(15, DAY, 16), Ok(())),
            (timed(15, DAY, 15), Ok(())),
            (timed(15, DAY, 14), backwards),
            (timed(23, after, 1), Ok(())),
            (timed(1, before, 23), backwards),
            (whole_days(DAY, DAY), Ok(())),
            (whole_days(DAY, before), backwards),
            // Long, but only once.
            (whole_days(DAY, date(2028, 1, 5)), Ok(())),
        ] {
            assert_eq!(check(time.clone()), expected, "{time:?}");
        }
    }

    #[test]
    fn a_rhythm_needs_a_weekday_and_a_sensible_pace_and_length() {
        let check = |rhythm, time| {
            EventRules::check(&EventDraft {
                time,
                rhythm,
                ..draft(SHARED)
            })
        };
        let tuesday = vec![Weekday::Tuesday];
        for (every, expected) in [
            (0, Err(EventProblem::EveryOutOfRange)),
            (1, Ok(())),
            (999, Ok(())),
            (1000, Err(EventProblem::EveryOutOfRange)),
        ] {
            assert_eq!(
                check(weekly(every, tuesday.clone()), afternoon(DAY)),
                expected
            );
        }
        let none = check(weekly(1, Vec::new()), afternoon(DAY));
        assert_eq!(none, Err(EventProblem::NoWeekday));
        let month = whole_days(DAY, date(2027, 2, 4));
        assert_eq!(check(weekly(1, tuesday.clone()), month), Ok(()));
        let longer = whole_days(DAY, date(2027, 2, 5));
        let too_long = Err(EventProblem::TooLongToRepeat);
        assert_eq!(check(weekly(1, tuesday), longer), too_long);
    }

    fn entry(visibility: EventVisibility) -> EventEntry {
        EventEntry {
            event: plain_event(),
            visibility,
        }
    }

    const APPLY: Result<EditStep, EventEditProblem> = Ok(EditStep::Apply);
    const DONE: Result<EditStep, EventEditProblem> = Ok(EditStep::AlreadyDone);
    const OUTDATED: Result<EditStep, EventEditProblem> = Err(EventEditProblem::OutOfDate);

    /// The page showed `before`, and now it would show it with `current`
    /// title in `is_in`.
    fn check_edit(
        [before, after]: [EventVisibility; 2],
        is_in: EventVisibility,
        current_title: &str,
    ) -> Result<EditStep, EventEditProblem> {
        let edit = EventEdit {
            before: draft(before),
            after: draft(after),
        };
        let current = EventDraft {
            title: current_title.into(),
            ..draft(is_in)
        };
        EventRules::check_edit(&entry(is_in), &edit, &current)
    }

    #[test]
    fn another_reason_counts_only_if_the_form_showed_everything() {
        const NONE: BusyReason = BusyReason::BusyOnly;
        const DOCTOR: BusyReason = BusyReason::Category(BusyCategory::Doctor);
        const TITLE: BusyReason = BusyReason::Title;
        let with = |busy_reason, title: &str| EventDraft {
            title: title.into(),
            busy_reason,
            ..draft(BUSY)
        };
        let check = |before, after, current, title| {
            let edit = EventEdit {
                before: with(before, "Gymnastics"),
                after: with(after, "Gymnastics"),
            };
            EventRules::check_edit(&entry(BUSY), &edit, &with(current, title))
        };
        for (before, after) in [(NONE, TITLE), (DOCTOR, TITLE), (TITLE, NONE)] {
            assert_eq!(check(before, after, before, "Gymnastics"), APPLY);
            assert_eq!(check(before, after, before, "Doctor"), OUTDATED);
            assert_eq!(check(before, after, after, "Gymnastics"), DONE);
            assert_eq!(check(before, after, after, "Doctor"), OUTDATED);
        }
        // Whoever types a new title believes that nobody sees it.
        assert_eq!(check(NONE, NONE, TITLE, "Gymnastics"), OUTDATED);
        assert_eq!(check(NONE, NONE, NONE, "Doctor"), APPLY);
    }

    #[test]
    fn others_see_more_only_if_the_form_showed_what() {
        let (same, changed) = ("Gymnastics", "Doctor");
        for (before, after, unseen) in [
            (SHARED, SHARED, APPLY),
            (SHARED, BUSY, OUTDATED),
            (SHARED, PRIVATE, APPLY),
            (BUSY, SHARED, OUTDATED),
            (BUSY, PRIVATE, APPLY),
            (PRIVATE, SHARED, OUTDATED),
            (PRIVATE, BUSY, OUTDATED),
        ] {
            let check = |is_in, title| check_edit([before, after], is_in, title);
            assert_eq!(check(before, same), APPLY);
            assert_eq!(check(before, changed), unseen, "{before:?} {after:?}");
            if before != after {
                assert_eq!(check(after, same), DONE);
                assert_eq!(check(after, changed), OUTDATED);
            }
        }
        assert_eq!(check_edit([SHARED, SHARED], PRIVATE, same), OUTDATED);
        assert_eq!(check_edit([SHARED, PRIVATE], BUSY, same), OUTDATED);
    }

    #[test]
    fn a_new_time_does_not_undo_the_one_of_somebody_else() {
        let thursday = date(2027, 1, 7);
        let typed = EventDraft {
            rhythm: weekly(1, vec![Weekday::Thursday]),
            ..draft(SHARED)
        };
        let (time, recurrence) =
            EventScheduleFactory::create(&typed.time, typed.rhythm.as_ref()).unwrap();
        assert_eq!(time, afternoon(thursday));
        let check = |after: &EventDraft, time: &EventTime, recurrence: Option<EventRecurrence>| {
            let edit = EventEdit {
                before: draft(SHARED),
                after: after.clone(),
            };
            let current = EventDraft {
                time: time.clone(),
                rhythm: recurrence.as_ref().and(typed.rhythm.clone()),
                ..draft(SHARED)
            };
            let mut entry = entry(SHARED);
            entry.event.time = time.clone();
            entry.event.recurrence = recurrence;
            EventRules::check_edit(&entry, &edit, &current)
        };
        let elsewhere = afternoon(date(2027, 1, 6));
        assert_eq!(check(&typed, &afternoon(DAY), None), APPLY);
        assert_eq!(check(&typed, &elsewhere, None), OUTDATED);
        // Somebody else had the same idea.
        assert_eq!(check(&typed, &time, recurrence.clone()), APPLY);
        assert_eq!(check(&typed, &time, None), OUTDATED);
        // Whoever left the time alone changes nothing about it.
        assert_eq!(check(&draft(SHARED), &elsewhere, None), APPLY);
    }

    #[test]
    fn trying_again_knows_a_rhythm_that_began_later() {
        let edit = EventEdit {
            before: draft(SHARED),
            after: EventDraft {
                rhythm: weekly(1, vec![Weekday::Thursday]),
                ..draft(PRIVATE)
            },
        };
        let current = EventDraft {
            time: afternoon(date(2027, 1, 7)),
            ..edit.after.clone()
        };
        let check = |current| EventRules::check_edit(&entry(PRIVATE), &edit, current);
        assert_eq!(check(&current), DONE);
        assert_eq!(check(&edit.after), OUTDATED);
    }

    #[test]
    fn what_is_invalid_deleted_or_not_understood_is_not_edited() {
        let edit = |title: &str, last_date| EventEdit {
            before: draft(SHARED),
            after: EventDraft {
                title: title.into(),
                rhythm: weekly(1, vec![Weekday::Tuesday]).map(|rhythm| EventRhythmDraft {
                    last_date,
                    ..rhythm
                }),
                ..draft(SHARED)
            },
        };
        let check = |event: Event, edit: &EventEdit| {
            let entry = EventEntry {
                event,
                visibility: SHARED,
            };
            EventRules::check_edit(&entry, edit, &edit.before)
        };
        let invalid = |problem| Err(EventEditProblem::Invalid(problem));
        let missing = check(plain_event(), &edit("", None));
        assert_eq!(missing, invalid(EventProblem::TitleMissing));
        let too_early = check(plain_event(), &edit("Judo", Some(date(2027, 1, 4))));
        assert_eq!(too_early, invalid(EventProblem::LastDateBeforeStart));
        assert_eq!(check(plain_event(), &edit("Judo", None)), APPLY);
        let trashed = Event {
            trashed_at: Some(Timestamp { unix_millis: 1 }),
            ..plain_event()
        };
        assert_eq!(check(trashed, &edit("Judo", None)), OUTDATED);
        let imported = Event {
            recurrence: Some(EventRecurrence {
                rule: EventRule::Imported("FREQ=HOURLY".into()),
                last_date: None,
            }),
            ..plain_event()
        };
        assert_eq!(check(imported, &edit("Judo", None)), OUTDATED);
        for source in [EventSource::Feed(FEED_ID), EventSource::Unknown] {
            let foreign = Event {
                source,
                ..plain_event()
            };
            assert_eq!(check(foreign, &edit("Judo", None)), OUTDATED);
        }
    }

    #[test]
    fn midnight_ends_the_day_before_unless_it_is_all_there_is() {
        let until = |end| EventTime::Timed {
            start: DAY,
            start_time: Time::midnight(),
            end,
            end_time: Time::midnight(),
            time_zone: "Europe/Berlin".into(),
        };
        assert_eq!(count_days(&until(DAY)), 1);
        assert_eq!(count_days(&until(DAY.tomorrow().unwrap())), 1);
        assert_eq!(count_days(&whole_days(DAY, DAY)), 1);
    }

    #[test]
    fn only_a_day_of_a_series_that_can_be_changed_is_one() {
        let has_day = |event, day| {
            let visibility = EventVisibility::Shared;
            EventRules::has_day(&EventEntry { event, visibility }, day)
        };
        let excluded = date(2027, 1, 12);
        assert!(has_day(full_event(), DAY));
        assert!(has_day(full_event(), excluded));
        assert!(!has_day(full_event(), date(2027, 1, 6)));
        assert!(!has_day(plain_event(), DAY));
        let trashed = Event {
            trashed_at: Some(Timestamp { unix_millis: 1 }),
            ..full_event()
        };
        assert!(!has_day(trashed, DAY));
        let foreign = Event {
            source: EventSource::Feed(FEED_ID),
            ..full_event()
        };
        assert!(!has_day(foreign, DAY));
    }

    #[test]
    fn a_series_can_go_on_in_another_way_from_any_day_but_the_first() {
        let has_rest = |event, day| {
            let visibility = EventVisibility::Shared;
            EventRules::has_rest(&EventEntry { event, visibility }, day)
        };
        let next = date(2027, 1, 19);
        assert!(has_rest(full_event(), next));
        assert!(!has_rest(full_event(), DAY));
        let excluded = date(2027, 1, 12);
        assert!(!has_rest(full_event(), excluded));
        assert!(!has_rest(full_event(), date(2027, 1, 20)));
    }
}
