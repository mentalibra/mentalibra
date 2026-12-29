//! Data types of reminders: plain data without behaviour.

use std::collections::BTreeSet;

use jiff::civil::{Date, Time};
use serde::{Deserialize, Serialize};

use crate::{
    event::CalendarEntry,
    follow_up::FollowUp,
    household::{FeedId, MemberId, OfferId, TaskId, Timestamp},
    run::RoutineDay,
    task_occurrence::{LocalDue, TaskOccurrence},
};

/// How a member wants to be reminded, on all devices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReminderPreferences {
    pub is_push_on: bool,
    /// Missing if there is to be no morning summary.
    pub morning_summary_at: Option<Time>,
    /// The quiet hours, which may last past midnight. There are none if both
    /// are the same.
    pub quiet_from: Time,
    pub quiet_until: Time,
    /// How long before an event the reminder comes.
    pub event_lead_minutes: u16,
}

/// What counts until somebody chooses something else.
pub const USUAL_PREFERENCES: ReminderPreferences = ReminderPreferences {
    is_push_on: true,
    morning_summary_at: Some(Time::constant(7, 0, 0, 0)),
    quiet_from: Time::constant(21, 0, 0, 0),
    quiet_until: Time::constant(7, 0, 0, 0),
    event_lead_minutes: 30,
};

/// Why preferences cannot be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ReminderProblem {
    MorningSummaryInQuietHours,
    LeadTimeOutOfRange,
}

/// What only this device knows about reminders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceReminders {
    /// Another device reminds instead.
    pub is_silent: bool,
    /// Whatever was planned for a time before is not shown any more.
    pub starts_at: Timestamp,
    /// When everything that was due was shown last.
    pub last_check_at: Timestamp,
    /// What was shown during the last days.
    pub shown: Vec<ReminderKey>,
    /// As of the last time the private area was open.
    pub private_times: Vec<PrivateTime>,
    /// What waits for the end of a routine or of the quiet hours. It comes
    /// however long ago it was planned for, if that turns out to be over.
    /// New fields only ever come last: the order is stored.
    pub held: Vec<HeldReminder>,
    /// Every offer that waits for me, for as long as it does.
    pub seen_offers: Vec<SeenOffer>,
}

/// When an offer got here. The clock of whoever made it may be wrong, and it
/// may have taken days.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeenOffer {
    pub offer_id: [u8; 16],
    pub seen_at: Timestamp,
    /// It was named in a notification.
    pub is_shown: bool,
    /// It was named once more because I did not answer.
    pub is_shown_again: bool,
}

/// An offer that waits for my answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenOffer {
    pub offer_id: OfferId,
    /// Missing if it is about a responsibility.
    pub task_id: Option<TaskId>,
    pub title: String,
    /// Somebody would like to have what is mine.
    pub is_request: bool,
    /// I am to hear of it at once.
    pub is_urgent: bool,
    /// Of the task.
    pub due: Option<LocalDue>,
    /// After this long I am asked once more.
    pub follow_up_days: u16,
}

/// A reminder that waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldReminder {
    pub key: ReminderKey,
    /// Since when a routine holds it back. Whatever happens to the routines
    /// after that, it does not wait longer than from then on.
    pub since: Option<Timestamp>,
    /// When it was to come, as far as was known last.
    pub until: Timestamp,
}

/// From one point in time until just before another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TimeSpan {
    pub begins: Timestamp,
    pub ends: Timestamp,
}

/// Tells one reminder from another, no matter when it comes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ReminderKey {
    /// For a morning summary its day, no matter in which time zone.
    pub begins: Timestamp,
    pub subject: ReminderSubject,
}

/// What a reminder is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ReminderSubject {
    Entry([u8; 16]),
    /// Of something private, which one it is is not kept.
    PrivateEvent,
    PrivateTask,
    MorningSummary,
    /// The first step of a routine. New ones only ever come last: the numbers
    /// are stored.
    RoutineStart([u8; 16]),
    /// The end of a break in a routine.
    BreakEnd([u8; 16]),
    /// A question to me. It begins at zero: when it got here is told by
    /// `seen_offers`.
    Offer([u8; 16]),
    /// A task is still open. It begins when it is said.
    StillOpen([u8; 16]),
    /// The same, and whether somebody should relieve me.
    OfferRelief([u8; 16]),
    /// I did not answer a question.
    Unanswered([u8; 16]),
}

/// When something private takes place, and nothing about what it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivateTime {
    pub date: Date,
    /// Missing if it takes all day.
    pub at: Option<Timestamp>,
    /// Missing for a task, or without a time.
    pub ends: Option<Timestamp>,
    pub is_event: bool,
}

/// Everything reminders are made of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReminderSources {
    /// Whoever uses this device.
    pub me: MemberId,
    /// Everybody who can be reminded.
    pub member_ids: BTreeSet<MemberId>,
    pub occurrences: Vec<TaskOccurrence>,
    pub entries: Vec<CalendarEntry>,
    /// Those I carry out.
    pub routines: Vec<RoutineDay>,
    /// What others ask me.
    pub offers: Vec<OpenOffer>,
    pub follow_ups: Vec<FollowUp>,
    /// The feeds that remind like events of our own.
    pub reminding_feeds: BTreeSet<FeedId>,
    pub preferences: ReminderPreferences,
    pub device: DeviceReminders,
}

/// What comes in one notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReminderBundle {
    /// When it was planned. The same reminders always have the same time.
    pub at: Timestamp,
    pub channel: NotificationChannel,
    /// The summary of a day without entries has none. It is not shown.
    pub items: Vec<ReminderItem>,
    /// Everything it takes care of.
    pub keys: Vec<ReminderKey>,
}

/// One line of a notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReminderItem {
    pub kind: ReminderItemKind,
    /// Missing for a private entry.
    pub title: Option<String>,
    /// Missing for what takes all day or should have been done before.
    pub time: Option<Time>,
    pub is_tomorrow: bool,
    /// How long until it begins. Only for a routine.
    pub minutes_left: Option<i64>,
}

/// What a line is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReminderItemKind {
    Event,
    Task,
    /// A task nobody has taken on.
    UnassignedTask,
    /// The first step of a routine, always on its own.
    RoutineStart,
    /// The step after a break, always on its own.
    BreakEnd,
    /// Whether I take something over.
    Offer,
    /// Whether somebody else may have what is mine.
    Request,
    /// Whether somebody should relieve me.
    OfferRelief,
    /// A question I did not answer.
    Unanswered,
}

/// People can set these apart in the settings of their phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum NotificationChannel {
    Reminders,
    MorningSummary,
    /// Vibrates without a sound.
    Routines,
    /// About the app itself.
    Updates,
}

/// A notification, ready to be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationContent {
    /// A second one with the same tag replaces the first.
    pub tag: String,
    pub channel: NotificationChannel,
    pub channel_name: &'static str,
    /// All that a locked screen shows.
    pub lock_screen_text: &'static str,
    pub title: String,
    pub lines: Vec<String>,
}

/// Whether this device lets the app remind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum NotificationAccess {
    Allowed,
    /// It does, but not at the exact minute.
    Inexact,
    NotAllowed,
}

/// Which alarm rings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlarmKind {
    NextReminder,
    Test,
}

#[cfg(test)]
pub(crate) mod test_data {
    use jiff::civil::date;

    use super::*;
    use crate::{
        event::{CalendarHours, CalendarSubject, EventOccurrence, test_data as events},
        event_draft::{EventEntry, EventVisibility},
        household::{EventId, TaskId},
        local_time::LocalTime,
        task::{DueTime, Task},
        task_draft::TaskEntry,
        task_occurrence::LocalDue,
        time_zone_conversion::TimeZoneConversion,
        visibility::Visibility,
    };

    pub const ME: MemberId = MemberId::from_bytes([1; 16]);
    pub const PARTNER: MemberId = MemberId::from_bytes([2; 16]);
    pub const CHILD: MemberId = MemberId::from_bytes([3; 16]);

    /// A Tuesday.
    pub const TODAY: Date = date(2027, 1, 5);
    pub const TOMORROW: Date = date(2027, 1, 6);
    pub const ZONE: &str = "Europe/Berlin";

    pub fn clock(hour: i8, minute: i8) -> Time {
        Time::constant(hour, minute, 0, 0)
    }

    pub fn moment(date: Date, hour: i8, minute: i8) -> Timestamp {
        let due = DueTime {
            time: clock(hour, minute),
            time_zone: ZONE.into(),
        };
        TimeZoneConversion::to_timestamp(date, &due).unwrap()
    }

    pub fn local(today: Date, hour: i8, minute: i8) -> LocalTime {
        LocalTime {
            now: moment(today, hour, minute),
            today,
            time_zone: ZONE.into(),
        }
    }

    /// Nothing planned, and last looked at six in the morning. No morning
    /// summary, no quiet hours.
    pub fn nothing() -> ReminderSources {
        ReminderSources {
            offers: Vec::new(),
            follow_ups: Vec::new(),
            me: ME,
            member_ids: BTreeSet::from([ME, PARTNER]),
            occurrences: Vec::new(),
            entries: Vec::new(),
            routines: Vec::new(),
            reminding_feeds: BTreeSet::new(),
            preferences: ReminderPreferences {
                morning_summary_at: None,
                quiet_from: clock(0, 0),
                quiet_until: clock(0, 0),
                ..USUAL_PREFERENCES
            },
            device: DeviceReminders {
                seen_offers: Vec::new(),
                is_silent: false,
                starts_at: moment(TODAY, 6, 0),
                last_check_at: moment(TODAY, 6, 0),
                shown: Vec::new(),
                held: Vec::new(),
                private_times: Vec::new(),
            },
        }
    }

    /// With the morning summary at seven and the usual quiet hours.
    pub fn usual() -> ReminderSources {
        ReminderSources {
            preferences: USUAL_PREFERENCES,
            ..nothing()
        }
    }

    pub fn task(title: &str, date: Date, time: Option<Time>) -> TaskOccurrence {
        let mut id = [0; 16];
        id[..title.len().min(16)].copy_from_slice(&title.as_bytes()[..title.len().min(16)]);
        TaskOccurrence {
            disputed: Vec::new(),
            entry: TaskEntry {
                has_unreadable_question: false,
                is_ended: false,
                task: Task {
                    gift_for: None,
                    question: None,
                    last_date: None,
                    next_steps: Vec::new(),
                    origin: None,
                    notes: String::new(),
                    offers: Vec::new(),
                    task_id: TaskId::from_bytes(id),
                    title: title.into(),
                    assignee: Some(ME),
                    substitute: None,
                    person_ids: BTreeSet::new(),
                    due: None,
                    open_number: None,
                    responsibility_id: None,
                    assignment_id: None,
                    completions: Vec::new(),
                    created_at: Timestamp { unix_millis: 0 },
                    trashed_at: None,
                },
                visibility: Visibility::Shared,
                has_unreadable_due: false,
                responsibility: None,
            },
            number: 1,
            date: Some(date),
            due: Some(LocalDue { date, time }),
            assignee: Some(ME),
            is_substituted: false,
            is_done: false,
            completions: Vec::new(),
            can_reopen: false,
        }
    }

    pub fn event(title: &str, first_day: Date, hours: Option<(Time, Time)>) -> CalendarEntry {
        CalendarEntry {
            subject: CalendarSubject::Event(Box::new(EventOccurrence {
                entry: EventEntry {
                    event: crate::event::Event {
                        event_id: EventId::from_bytes([title.len() as u8; 16]),
                        title: title.into(),
                        ..events::plain_event()
                    },
                    visibility: EventVisibility::Shared,
                },
                time: events::afternoon(first_day),
                has_unknown_days: false,
            })),
            first_day,
            last_day: first_day,
            hours: hours.map(|(start, end)| CalendarHours { start, end }),
        }
    }

    /// Changes the event of an entry.
    pub fn with_event(
        mut entry: CalendarEntry,
        change: impl FnOnce(&mut EventEntry),
    ) -> CalendarEntry {
        if let CalendarSubject::Event(occurrence) = &mut entry.subject {
            change(&mut occurrence.entry);
        }
        entry
    }

    pub fn private_time(date: Date, at: Option<Timestamp>, is_event: bool) -> PrivateTime {
        let ends = at.filter(|_| is_event).map(|at| Timestamp {
            unix_millis: at.unix_millis + 3_600_000,
        });
        PrivateTime {
            date,
            at,
            ends,
            is_event,
        }
    }
}
