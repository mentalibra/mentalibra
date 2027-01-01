//! When to remind of what.

use std::collections::BTreeSet;

use jiff::{
    ToSpan,
    civil::{Date, Time},
};

use crate::{
    event::{CalendarEntry, CalendarSubject, EventSource},
    event_draft::EventVisibility,
    follow_up::{FollowUp, FollowUpKind},
    household::{MemberId, Timestamp},
    local_time::LocalTime,
    offer_wait::OfferWait,
    reminder::{
        OpenOffer, PrivateTime, ReminderItemKind, ReminderKey, ReminderSources, ReminderSubject,
    },
    routine::PlannedRoutine,
    run::{RoutineDay, RunState, RunStep, RunStepState},
    task::DueTime,
    task_occurrence::TaskOccurrence,
    time_zone_conversion::TimeZoneConversion,
    visibility::Visibility,
};

/// A single reminder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlannedReminder {
    pub key: ReminderKey,
    /// When it comes.
    pub at: Timestamp,
    pub kind: ReminderItemKind,
    /// Missing for a private entry.
    pub title: Option<String>,
    /// Missing for a task: it can still be done later.
    pub ends: Option<Timestamp>,
    /// Since when a routine holds it back, if one has moved it.
    pub held_since: Option<Timestamp>,
}

/// Finds out who is reminded of what, and when they want to be.
#[derive(Debug)]
pub(crate) struct PlannedReminders;

impl PlannedReminders {
    /// Every reminder for this member, also past ones, in no order.
    pub fn list(sources: &ReminderSources, local_time: &LocalTime) -> Vec<PlannedReminder> {
        if !sources.preferences.is_push_on {
            return Vec::new();
        }
        let clock = Clock {
            sources,
            time_zone: &local_time.time_zone,
        };
        let tasks = sources.occurrences.iter();
        let tasks = tasks.filter(|occurrence| occurrence.assignee == Some(sources.me));
        let events = sources.entries.iter();
        let private_times = sources.device.private_times.iter();
        tasks
            .filter_map(|occurrence| clock.plan_task(occurrence))
            .chain(events.filter_map(|entry| clock.plan_event(entry)))
            .chain(private_times.filter_map(|time| clock.plan_private(time)))
            .chain(list_urgent_offers(sources))
            .chain(sources.follow_ups.iter().filter_map(plan_follow_up))
            .chain(clock.plan_unanswered())
            .collect()
    }

    /// When to begin with my routines and to go on after a break. The quiet
    /// hours do not move that: the household chose the time itself.
    pub fn list_nudges(sources: &ReminderSources) -> Vec<PlannedReminder> {
        if !sources.preferences.is_push_on {
            return Vec::new();
        }
        let routines = sources.routines.iter();
        routines.filter_map(plan_nudge).collect()
    }
}

/// Something in the calendar counts at least this long, even if it ends when
/// it begins: an alarm may ring late.
const SHORTEST_MILLIS: i64 = 15 * 60_000;

/// After a step should have begun, it soon is too late for a reminder.
const LATEST_NUDGE: i64 = 15 * 60_000;

/// After this long, an offer is no news any more.
const LONGEST_NEWS: i64 = 48 * 60 * 60_000;

/// Counted from when the offer got here, whatever the clock of the other
/// device said. The rest waits for the morning.
fn list_urgent_offers(sources: &ReminderSources) -> impl Iterator<Item = PlannedReminder> {
    let offers = sources.offers.iter().filter(|offer| offer.is_urgent);
    offers.filter_map(|offer| {
        let offer_id = offer.offer_id.to_bytes();
        let mut seen = sources.device.seen_offers.iter();
        let seen_at = seen.find(|seen| seen.offer_id == offer_id)?.seen_at;
        Some(PlannedReminder {
            key: ReminderKey {
                begins: Timestamp { unix_millis: 0 },
                subject: ReminderSubject::Offer(offer_id),
            },
            at: seen_at,
            kind: choose_offer_kind(offer),
            title: Some(offer.title.clone()),
            ends: Some(add(seen_at, LONGEST_NEWS)),
            held_since: None,
        })
    })
}

/// The one who is asked to relieve me hears of it by the offer.
fn plan_follow_up(follow_up: &FollowUp) -> Option<PlannedReminder> {
    let task_id = follow_up.task_id.to_bytes();
    let (subject, kind) = match follow_up.kind {
        FollowUpKind::RemindAgain => (ReminderSubject::StillOpen(task_id), ReminderItemKind::Task),
        FollowUpKind::OfferRelief => (
            ReminderSubject::OfferRelief(task_id),
            ReminderItemKind::OfferRelief,
        ),
        FollowUpKind::AskRelief(_) => return None,
    };
    Some(create_question(
        subject,
        kind,
        &follow_up.title,
        follow_up.at,
    ))
}

/// Something that is asked at this time and stays open after that.
fn create_question(
    subject: ReminderSubject,
    kind: ReminderItemKind,
    title: &str,
    at: Timestamp,
) -> PlannedReminder {
    PlannedReminder {
        key: ReminderKey {
            begins: at,
            subject,
        },
        at,
        kind,
        title: Some(title.to_owned()),
        ends: None,
        held_since: None,
    }
}

pub(crate) const fn choose_offer_kind(offer: &OpenOffer) -> ReminderItemKind {
    match offer.is_request {
        true => ReminderItemKind::Request,
        false => ReminderItemKind::Offer,
    }
}

/// Whoever has begun or does not want to today needs no first one.
fn plan_nudge(day: &RoutineDay) -> Option<PlannedReminder> {
    let routine_id = day.planned.routine.routine_id.to_bytes();
    match day.progress.state {
        RunState::Planned => plan_routine_start(&day.planned),
        RunState::Running => plan_break_end(&day.progress.steps, routine_id),
        RunState::Finished | RunState::Skipped => None,
    }
}

fn plan_break_end(steps: &[RunStep], routine_id: [u8; 16]) -> Option<PlannedReminder> {
    let is_current = |step: &RunStep| step.state == RunStepState::Current;
    let current = steps.iter().position(is_current)?;
    let next = steps.get(current + 1)?;
    let ends = steps[current].ends;
    steps[current].step.is_break.then(|| PlannedReminder {
        key: ReminderKey {
            begins: ends,
            subject: ReminderSubject::BreakEnd(routine_id),
        },
        at: ends,
        kind: ReminderItemKind::BreakEnd,
        title: Some(next.step.title.clone()),
        ends: Some(add(ends, LATEST_NUDGE)),
        held_since: None,
    })
}

fn plan_routine_start(planned: &PlannedRoutine) -> Option<PlannedReminder> {
    let PlannedRoutine { routine, steps, .. } = planned;
    let first = steps.first()?;
    let lead = i64::from(routine.lead_minutes) * 60_000;
    Some(PlannedReminder {
        key: ReminderKey {
            begins: first.begins,
            subject: ReminderSubject::RoutineStart(routine.routine_id.to_bytes()),
        },
        at: add(first.begins, -lead),
        kind: ReminderItemKind::RoutineStart,
        title: Some(first.step.title.clone()),
        ends: Some(add(first.begins, LATEST_NUDGE)),
        held_since: None,
    })
}

fn add(at: Timestamp, millis: i64) -> Timestamp {
    Timestamp {
        unix_millis: at.unix_millis.saturating_add(millis),
    }
}

/// Whether the family still has to do this at a certain time. Private tasks
/// are known by their times only.
pub(crate) fn is_open(occurrence: &TaskOccurrence) -> bool {
    let is_shared = occurrence.entry.visibility == Visibility::Shared;
    is_shared && !occurrence.is_done && occurrence.entry.task.trashed_at.is_none()
}

/// When it is that time on the clock of this device. `None` only beyond the
/// year 9999.
pub(crate) fn to_timestamp(date: Date, time: Time, time_zone: &str) -> Option<Timestamp> {
    let due = DueTime {
        time,
        time_zone: time_zone.to_owned(),
    };
    TimeZoneConversion::to_timestamp(date, &due).ok()
}

/// Until when an entry of the calendar counts. An event until midnight has
/// its end on the day before.
pub(crate) fn find_end(entry: &CalendarEntry, time_zone: &str) -> Option<Timestamp> {
    let Some(hours) = entry.hours else {
        return find_midnight_after(entry.last_day, time_zone);
    };
    let begins = to_timestamp(entry.first_day, hours.start, time_zone)?;
    let ends = match hours.end == Time::midnight() {
        true => find_midnight_after(entry.last_day, time_zone)?,
        false => to_timestamp(entry.last_day, hours.end, time_zone)?,
    };
    Some(ends.max(find_shortest_end(begins)))
}

/// How long something counts that is over at once.
fn find_shortest_end(begins: Timestamp) -> Timestamp {
    Timestamp {
        unix_millis: begins.unix_millis.saturating_add(SHORTEST_MILLIS),
    }
}

fn find_midnight_after(day: Date, time_zone: &str) -> Option<Timestamp> {
    to_timestamp(day.checked_add(1.day()).ok()?, Time::midnight(), time_zone)
}

/// Turns the wall clock into points in time.
struct Clock<'a> {
    sources: &'a ReminderSources,
    time_zone: &'a str,
}

impl Clock<'_> {
    /// Once for each, counted from when it got here.
    fn plan_unanswered(&self) -> impl Iterator<Item = PlannedReminder> {
        self.sources.offers.iter().filter_map(|offer| {
            let offer_id = offer.offer_id.to_bytes();
            let mut seen = self.sources.device.seen_offers.iter();
            let seen_at = seen.find(|seen| seen.offer_id == offer_id)?.seen_at;
            let days = offer.follow_up_days;
            Some(create_question(
                ReminderSubject::Unanswered(offer_id),
                ReminderItemKind::Unanswered,
                &offer.title,
                OfferWait::find_end(seen_at, offer.due, days, self.time_zone),
            ))
        })
    }

    fn plan_task(&self, occurrence: &TaskOccurrence) -> Option<PlannedReminder> {
        let due = occurrence.due.filter(|_| is_open(occurrence))?;
        let begins = to_timestamp(due.date, due.time?, self.time_zone)?;
        Some(PlannedReminder {
            key: ReminderKey {
                begins,
                subject: ReminderSubject::Entry(occurrence.entry.task.task_id.to_bytes()),
            },
            at: begins,
            kind: ReminderItemKind::Task,
            title: Some(occurrence.entry.task.title.clone()),
            ends: None,
            held_since: None,
        })
    }

    fn plan_event(&self, entry: &CalendarEntry) -> Option<PlannedReminder> {
        let CalendarSubject::Event(occurrence) = &entry.subject else {
            return None;
        };
        let event = &occurrence.entry.event;
        let is_shared = occurrence.entry.visibility == EventVisibility::Shared;
        let is_wanted = match event.source {
            EventSource::Feed(feed_id) => self.sources.reminding_feeds.contains(&feed_id),
            EventSource::Mentalibra | EventSource::Unknown => true,
        };
        if !is_shared || !is_wanted || !self.concerns_me(&event.person_ids) {
            return None;
        }
        let begins = to_timestamp(entry.first_day, entry.hours?.start, self.time_zone)?;
        Some(PlannedReminder {
            key: ReminderKey {
                begins,
                subject: ReminderSubject::Entry(event.event_id.to_bytes()),
            },
            at: self.find_event_time(begins),
            kind: ReminderItemKind::Event,
            title: Some(event.title.clone()),
            ends: Some(find_end(entry, self.time_zone)?),
            held_since: None,
        })
    }

    fn plan_private(&self, private: &PrivateTime) -> Option<PlannedReminder> {
        let begins = private.at?;
        Some(PlannedReminder {
            key: ReminderKey {
                begins,
                subject: match private.is_event {
                    true => ReminderSubject::PrivateEvent,
                    false => ReminderSubject::PrivateTask,
                },
            },
            at: match private.is_event {
                true => self.find_event_time(begins),
                false => begins,
            },
            kind: match private.is_event {
                true => ReminderItemKind::Event,
                false => ReminderItemKind::Task,
            },
            title: None,
            ends: private.ends.map(|ends| ends.max(find_shortest_end(begins))),
            held_since: None,
        })
    }

    /// If none of them is a member, all members take care of it: nobody would
    /// hear of the appointment of a child otherwise.
    fn concerns_me(&self, person_ids: &BTreeSet<MemberId>) -> bool {
        let has_member = !person_ids.is_disjoint(&self.sources.member_ids);
        !has_member || person_ids.contains(&self.sources.me)
    }

    /// Counts back in real time: on the wall clock, the reminder could fall
    /// into an hour that is skipped and come after the event.
    const fn find_event_time(&self, begins: Timestamp) -> Timestamp {
        let lead = self.sources.preferences.event_lead_minutes as i64 * 60_000;
        Timestamp {
            unix_millis: begins.unix_millis.saturating_sub(lead),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{household::FeedId, reminder::test_data::*};

    fn list(sources: &ReminderSources) -> Vec<PlannedReminder> {
        PlannedReminders::list(sources, &local(TODAY, 6, 0))
    }

    fn list_moments(sources: &ReminderSources) -> Vec<Timestamp> {
        list(sources).iter().map(|planned| planned.at).collect()
    }

    #[test]
    fn a_task_reminds_at_its_time_and_an_event_before() {
        let mut sources = nothing();
        sources.occurrences = vec![
            task("Laundry", TODAY, Some(clock(15, 0))),
            task("Paper", TODAY, None),
        ];
        sources.entries = vec![
            event("Doctor", TODAY, Some((clock(16, 0), clock(17, 0)))),
            event("Holiday", TODAY, None),
        ];
        let planned = list(&sources);
        let expected = [
            PlannedReminder {
                key: ReminderKey {
                    begins: moment(TODAY, 15, 0),
                    subject: ReminderSubject::Entry(
                        sources.occurrences[0].entry.task.task_id.to_bytes(),
                    ),
                },
                at: moment(TODAY, 15, 0),
                kind: ReminderItemKind::Task,
                title: Some("Laundry".into()),
                ends: None,
                held_since: None,
            },
            PlannedReminder {
                key: ReminderKey {
                    begins: moment(TODAY, 16, 0),
                    subject: ReminderSubject::Entry([6; 16]),
                },
                at: moment(TODAY, 15, 30),
                kind: ReminderItemKind::Event,
                title: Some("Doctor".into()),
                ends: Some(moment(TODAY, 17, 0)),
                held_since: None,
            },
        ];
        assert_eq!(planned, expected);
        sources.preferences.is_push_on = false;
        assert_eq!(list(&sources), []);
    }

    #[test]
    fn only_whoever_takes_care_of_an_open_task_is_reminded() {
        let time = Some(clock(15, 0));
        let mut theirs = task("Theirs", TODAY, time);
        theirs.assignee = Some(PARTNER);
        let mut nobodys = task("Nobodys", TODAY, time);
        nobodys.assignee = None;
        let mut done = task("Done", TODAY, time);
        done.is_done = true;
        let mut deleted = task("Deleted", TODAY, time);
        deleted.entry.task.trashed_at = Some(Timestamp { unix_millis: 1 });
        // Known by its time only.
        let mut private = task("Private", TODAY, time);
        private.entry.visibility = Visibility::Private;
        // Somebody else usually does it.
        let mut substituted = task("Substituted", TODAY, time);
        substituted.entry.task.assignee = Some(PARTNER);
        let sources = ReminderSources {
            occurrences: vec![theirs, nobodys, done, deleted, private, substituted],
            ..nothing()
        };
        let planned = list(&sources);
        let titles: Vec<_> = planned
            .iter()
            .filter_map(|planned| planned.title.as_deref())
            .collect();
        assert_eq!(titles, ["Substituted"]);
    }

    #[test]
    fn an_event_reminds_its_members_or_everybody() {
        for (person_ids, is_reminded) in [
            (vec![], true),
            (vec![CHILD], true),
            (vec![ME, CHILD], true),
            (vec![PARTNER, ME], true),
            (vec![PARTNER, CHILD], false),
        ] {
            let entry = event("Doctor", TODAY, Some((clock(16, 0), clock(17, 0))));
            let entry = with_event(entry, |entry| {
                entry.event.person_ids = person_ids.into_iter().collect();
            });
            let sources = ReminderSources {
                entries: vec![entry],
                ..nothing()
            };
            assert_eq!(!list(&sources).is_empty(), is_reminded);
        }
    }

    #[test]
    fn a_feed_reminds_only_if_somebody_wants_it() {
        let feed_id = FeedId::from_bytes([5; 16]);
        let entry = event("Match", TODAY, Some((clock(16, 0), clock(17, 0))));
        let entry = with_event(entry, |entry| {
            entry.event.source = EventSource::Feed(feed_id);
        });
        let mut sources = ReminderSources {
            entries: vec![entry],
            reminding_feeds: BTreeSet::from([FeedId::from_bytes([6; 16])]),
            ..nothing()
        };
        assert_eq!(list(&sources), []);
        sources.reminding_feeds.insert(feed_id);
        assert_eq!(list(&sources).len(), 1);
    }

    #[test]
    fn a_private_event_and_a_block_say_nothing() {
        let hours = Some((clock(16, 0), clock(17, 0)));
        let mut busy = event("Busy", TODAY, hours);
        busy.subject = CalendarSubject::Busy {
            member_id: PARTNER,
            label: None,
        };
        let private = with_event(event("Private", TODAY, hours), |entry| {
            entry.visibility = EventVisibility::BusyOnly;
        });
        let sources = ReminderSources {
            entries: vec![busy, private],
            ..nothing()
        };
        assert_eq!(list(&sources), []);
    }

    #[test]
    fn something_private_reminds_without_a_title() {
        let mut sources = nothing();
        let begins = moment(TODAY, 15, 0);
        sources.device.private_times = vec![
            private_time(TODAY, Some(begins), true),
            private_time(TODAY, Some(begins), false),
            private_time(TODAY, None, true),
        ];
        let planned = list(&sources);
        let expect = |at, subject, kind, ends| PlannedReminder {
            key: ReminderKey { begins, subject },
            at,
            kind,
            title: None,
            ends,
            held_since: None,
        };
        let expected = [
            expect(
                moment(TODAY, 14, 30),
                ReminderSubject::PrivateEvent,
                ReminderItemKind::Event,
                Some(moment(TODAY, 16, 0)),
            ),
            expect(
                begins,
                ReminderSubject::PrivateTask,
                ReminderItemKind::Task,
                None,
            ),
        ];
        assert_eq!(planned, expected);
    }

    #[test]
    fn neither_quiet_hours_nor_routines_move_anything_here() {
        let sources = ReminderSources {
            occurrences: vec![task("Late", TODAY, Some(clock(22, 0)))],
            entries: vec![event("Early", TOMORROW, Some((clock(6, 0), clock(8, 0))))],
            ..usual()
        };
        let expected = [moment(TODAY, 22, 0), moment(TOMORROW, 5, 30)];
        assert_eq!(list_moments(&sources), expected);
    }

    #[test]
    fn an_entry_ends_at_midnight_or_a_quarter_hour_after_it_began() {
        let find = |entry: &CalendarEntry| find_end(entry, ZONE).unwrap();
        let mut long = event("Trip", TODAY, Some((clock(9, 0), clock(8, 0))));
        long.last_day = TOMORROW;
        assert_eq!(find(&long), moment(TOMORROW, 8, 0));
        let evening = event("Party", TODAY, Some((clock(20, 0), clock(0, 0))));
        assert_eq!(find(&evening), moment(TOMORROW, 0, 0));
        assert_eq!(find(&event("Day", TODAY, None)), moment(TOMORROW, 0, 0));
        let point = event("Call", TODAY, Some((clock(9, 0), clock(9, 0))));
        assert_eq!(find(&point), moment(TODAY, 9, 15));
    }
}
