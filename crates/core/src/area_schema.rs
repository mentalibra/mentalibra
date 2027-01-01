//! Keys of the area documents, versions 0 and 1 of the household data model.
//!
//! Everything that several devices may add at the same time is a map keyed by
//! its identifier, so that Automerge keeps every addition.
//!
//! ```text
//! family area                         private area
//!   schema, area_id, kind               schema, area_id, kind
//!   household  { id, name, founded_at } member_id
//!   members    { <id>: { name } }       created_at
//!   device_names { <id>: name }
//!   areas      { <id>: { member_id } }
//!   relays     { <url>: true }
//!   family_key_update:<author>
//!              signature (64 bytes) and signed bytes
//!   person:<id> { name, birth_date }
//!
//! family area and private area
//!   task:<id>  { title, created_at, assignee, persons { <id>: true },
//!                completions { <number>:<device>: { at, on, by, due } }, due,
//!                trashed_at, substitute { number, assignee }, number }
//!                In the private area also moved_from, moved_to: the map in
//!                the family area that this one replaces or that replaces it
//!                next_steps (JSON, also in a completion: what followed
//!                then). Needs version 1
//!                question (JSON), in a completion answer (JSON). Needs
//!                version 1, too
//!   next_task:<id>:<field>
//!              Only what was changed about a task that follows from a
//!              completion: title, notes, persons, assignment, due,
//!              question, next_steps, completion:<number>:<device> (each JSON),
//!              offer (JSON), number, trashed_at. detached (JSON): all it
//!              began with, once the task before is gone from this area
//!   due        { number, date, rhythm_date, time, time_zone, start, every,
//!                rhythm, weekdays, lead_days }
//!   due and substitute are always replaced as a whole
//!   list:<id>  { name, kind, created_at, trashed_at }
//!   list_item:<id>
//!              { list_id, text, store, urgency, done { at, by }, moved_at,
//!                reset_id, created_at }
//!                In the same area as its list. The task it was turned into
//!                has the same identifier
//!   event:<id>:<field>
//!              title, place, time, trashed_at, excluded:<day> (each as
//!              { "value": ... } in JSON), created_at, person:<id>,
//!              series: the day of another event this one takes the place
//!              of (JSON), continues: the first series and the day from which
//!              on this event goes on for it (JSON)
//!              Only at the first series, for all that continue it:
//!              split:<day>, and also excluded:<day>
//!              In the private area also busy_id, former_busy:<id>,
//!              moved_from, moved_to: the created_at in the family area
//!              From another calendar: server_version (JSON), what that one
//!              says, always replaced as a whole. It takes the place of
//!              title, place, time and excluded:<day>
//!              Of a birthday: source (JSON), the title, day and gift it was
//!              added with. It stands in for title and time while they are
//!              missing
//!   feed:<id>:<field>
//!              name, url, person:<id>, is_reminding, was_empty. Of a removed
//!              one only removed_at is left, for good
//!
//! private area
//!   personal_sheet
//!              public part of the sheet that opens the private part of the
//!              backups of this person (112 bytes)
//!
//! family area
//!   routine:<id>
//!              { title, goal_time, time_zone, weekdays, steps (JSON),
//!                members { <id>: true }, persons { <id>: true },
//!                lead_minutes, holds_back, paused_until, created_at,
//!                trashed_at, symbol }
//!                The steps are always replaced as a whole
//!   responsibility:<id>
//!              { title, persons { <id>: true }, owners (JSON), offer (JSON),
//!                knowledge (a text in which several can write at once),
//!                follow_up_days, created_at, trashed_at }
//!                Needs version 1
//!   size:<id>  { member_id, kind, label, value, on, created_at }
//!                Never changed, only removed
//!   birthday:<event id>:is_known
//!              says that the event has a source
//!   event_symbol:<event id>
//!              the name of the picture of a shared event
//!   run:<routine id>:<day>:<field>
//!              What happened with a routine on one day.
//!              step:<id> (JSON: when it began, under which plan),
//!              extra:<step id>:<minutes> (under which plan), plan (JSON),
//!              finished (JSON), skipped
//!   busy:<id>:<field>
//!              member_id, time (JSON), excluded:<day>
//!   reminders:<member id>
//!              how this member wants to be reminded (JSON)
//!   backup_status:<device id>
//!              the day of the last backup of this device that it told of
//!   successor:<former member id>
//!              who that member is today, if every device they had is gone.
//!              Stays for good
//!   sheet_seal:<sheet id>
//!              proves with the code of the sheet that it is for this household
//!
//!   job:<id>:<field>
//!              kind, needs (JSON), every_minutes, next_run_at, claim,
//!              last_run (JSON)
//!   device_status:<device id>:<field>
//!              has_mains_power, seen_at
//!   wake_endpoint:<device id>
//!              signature (64 bytes) and signed bytes
//!
//! background area, one per person, derived from the personal key
//!   schema, area_id, kind
//!              Every own device writes them itself, all the same
//!   feed:<id>:<field>
//!              as in the family area, and loaded_version
//!   job:, device_status:
//!              as in the family area
//!   inbox:<id>:sealed
//!              what a private calendar brought, sealed (bytes). See
//!              `InboxCodec`
//!   pause:<task id>
//!              number, until (JSON): nothing is asked about it until then
//!   relief:<responsibility id>
//!              doing_id, member_id (JSON): who is asked in my place
//!
//! Events, blocks, runs and jobs have no map of their own: each field is a value at the
//! root. So several devices can create the same one at the same time, and
//! what one deleted can come back.
//! ```

use crate::{
    household::{
        BusyId, DeviceId, EventId, FeedId, InboxEntryId, ItemId, JobId, ListId, MemberId, OfferId,
        ResponsibilityId, RoutineId, SizeId, TaskId,
    },
    run::RunKey,
};

/// The highest version this app reads. Raise it only for changes older apps
/// cannot read.
pub(crate) const SCHEMA_VERSION: i64 = 1;

/// What a new area begins with. It gets a higher version only with the first
/// entry that needs it.
pub(crate) const FIRST_SCHEMA_VERSION: i64 = 0;

pub(crate) const SCHEMA: &str = "schema";
pub(crate) const AREA_ID: &str = "area_id";
pub(crate) const KIND: &str = "kind";
pub(crate) const KIND_FAMILY: &str = "family";
pub(crate) const KIND_PRIVATE: &str = "private";
pub(crate) const KIND_VAULT: &str = "vault";
pub(crate) const KIND_BACKGROUND: &str = "background";

pub(crate) const HOUSEHOLD: &str = "household";
pub(crate) const MEMBERS: &str = "members";
pub(crate) const DEVICE_NAMES: &str = "device_names";
pub(crate) const AREAS: &str = "areas";

pub(crate) const RELAYS: &str = "relays";

pub(crate) const ID: &str = "id";
pub(crate) const NAME: &str = "name";
pub(crate) const FOUNDED_AT: &str = "founded_at";
pub(crate) const CREATED_AT: &str = "created_at";
pub(crate) const MEMBER_ID: &str = "member_id";

pub(crate) const BIRTH_DATE: &str = "birth_date";

pub(crate) const TITLE: &str = "title";
pub(crate) const ASSIGNEE: &str = "assignee";
pub(crate) const SUBSTITUTE: &str = "substitute";
/// Who has a task for good, in place of `ASSIGNEE`, which older apps write.
pub(crate) const ASSIGNED: &str = "assigned";
/// Who has a task for once, in place of `SUBSTITUTE`.
pub(crate) const STAND_IN: &str = "stand_in";
pub(crate) const RESPONSIBILITY_ID: &str = "responsibility_id";
pub(crate) const PERSONS: &str = "persons";
pub(crate) const COMPLETIONS: &str = "completions";
pub(crate) const AT: &str = "at";
pub(crate) const ON: &str = "on";
pub(crate) const BY: &str = "by";
pub(crate) const TRASHED_AT: &str = "trashed_at";

pub(crate) const DUE: &str = "due";
pub(crate) const NUMBER: &str = "number";
pub(crate) const DATE: &str = "date";
pub(crate) const RHYTHM_DATE: &str = "rhythm_date";
pub(crate) const TIME: &str = "time";
pub(crate) const TIME_ZONE: &str = "time_zone";
pub(crate) const START: &str = "start";
pub(crate) const EVERY: &str = "every";
pub(crate) const RHYTHM: &str = "rhythm";
pub(crate) const WEEKDAYS: &str = "weekdays";

pub(crate) const MOVED_FROM: &str = "moved_from";
pub(crate) const MOVED_TO: &str = "moved_to";

pub(crate) const LIST_ID: &str = "list_id";
pub(crate) const TEXT: &str = "text";
pub(crate) const STORE: &str = "store";
pub(crate) const URGENCY: &str = "urgency";
pub(crate) const DONE: &str = "done";
pub(crate) const MOVED_AT: &str = "moved_at";
pub(crate) const RESET_ID: &str = "reset_id";

pub(crate) const PLACE: &str = "place";
pub(crate) const BUSY_ID: &str = "busy_id";
/// The sheet of one person, only in their private area.
pub(crate) const PERSONAL_SHEET: &str = "personal_sheet";
/// Whether the others may know that I am busy, only in the private area.
pub(crate) const VISIBILITY: &str = "visibility";
/// What the others may know of why I am busy, only in the private area.
pub(crate) const BUSY_REASON: &str = "busy_reason";
/// Why a member is busy, at the block.
pub(crate) const LABEL: &str = "label";
/// Starts the field of a day on which an event does not take place.
pub(crate) const EXCLUDED: &str = "excluded:";
/// Starts the field of a day from which on a series goes on in another way.
pub(crate) const SPLIT: &str = "split:";
/// The series that an event goes on for, and from which day on.
pub(crate) const CONTINUES: &str = "continues";
/// The day of a series that an event takes the place of.
pub(crate) const SERIES: &str = "series";
/// Starts the field of a block that an event does not have any more.
pub(crate) const FORMER_BUSY: &str = "former_busy:";

pub(crate) const GOAL_TIME: &str = "goal_time";
pub(crate) const STEPS: &str = "steps";
pub(crate) const LEAD_MINUTES: &str = "lead_minutes";
pub(crate) const HOLDS_BACK: &str = "holds_back";
pub(crate) const PAUSED_UNTIL: &str = "paused_until";
pub(crate) const DECLINED_ON: &str = "declined_on";

/// What another calendar says about an event.
pub(crate) const SERVER_VERSION: &str = "server_version";

pub(crate) const URL: &str = "url";
pub(crate) const IS_REMINDING: &str = "is_reminding";
pub(crate) const WAS_EMPTY: &str = "was_empty";
pub(crate) const REMOVED_AT: &str = "removed_at";

pub(crate) const NEEDS: &str = "needs";
pub(crate) const EVERY_MINUTES: &str = "every_minutes";
pub(crate) const NEXT_RUN_AT: &str = "next_run_at";
pub(crate) const CLAIM: &str = "claim";
pub(crate) const LAST_RUN: &str = "last_run";
pub(crate) const HAS_MAINS_POWER: &str = "has_mains_power";
pub(crate) const SEEN_AT: &str = "seen_at";
pub(crate) const LOADED_VERSION: &str = "loaded_version";
pub(crate) const APPLIED_VERSION: &str = "applied_version";

/// Starts the keys of all events.
pub(crate) const EVENT: &str = "event:";
/// What a birthday begins with, inside its event.
pub(crate) const SOURCE: &str = "source";
/// Starts the keys that say which events are birthdays.
pub(crate) const BIRTHDAY: &str = "birthday:";
/// Starts the keys of all busy blocks.
pub(crate) const BUSY: &str = "busy:";
/// Starts the keys of all feeds.
pub(crate) const FEED: &str = "feed:";
/// Starts the keys of all jobs.
pub(crate) const JOB: &str = "job:";
/// Starts the keys of all that waits in the inbox.
pub(crate) const INBOX: &str = "inbox:";
/// What was sealed, in one value: the parts of two versions never mix.
pub(crate) const SEALED: &str = "sealed";
/// Starts the keys of what the devices can do.
pub(crate) const DEVICE_STATUS: &str = "device_status:";
/// Starts the key of a list.
pub(crate) const LIST: &str = "list:";
/// Starts the key of an entry of a list.
pub(crate) const LIST_ITEM: &str = "list_item:";
/// Starts the key of a task.
pub(crate) const TASK: &str = "task:";
/// Starts the key of a routine.
pub(crate) const EVENT_SYMBOL: &str = "event_symbol:";
pub(crate) const SYMBOL: &str = "symbol";
pub(crate) const ROUTINE: &str = "routine:";
pub(crate) const RESPONSIBILITY: &str = "responsibility:";
pub(crate) const OWNERS: &str = "owners";
pub(crate) const OFFER: &str = "offer";
/// Starts the key of what became of an offer for a task.
pub(crate) const TASK_OFFER: &str = "task_offer:";
pub(crate) const NEXT_STEPS: &str = "next_steps";
pub(crate) const QUESTION: &str = "question";
pub(crate) const ANSWER: &str = "answer";
/// Starts the keys of what was changed about a task that follows another.
pub(crate) const NEXT_TASK: &str = "next_task:";
pub(crate) const ASSIGNMENT: &str = "assignment";
pub(crate) const COMPLETION: &str = "completion:";
pub(crate) const DETACHED: &str = "detached";
/// How many days before the date of the rhythm.
pub(crate) const LEAD_DAYS: &str = "lead_days";
pub(crate) const NOTES: &str = "notes";
/// Starts the key of the answer to an offer, inside its responsibility.
pub(crate) const REFUSAL: &str = "refusal:";
pub(crate) const KNOWLEDGE: &str = "knowledge";
pub(crate) const FOLLOW_UP_DAYS: &str = "follow_up_days";
/// Starts the key of a size.
pub(crate) const SIZE: &str = "size:";
pub(crate) const VALUE: &str = "value";
/// Starts the keys of what happened with a routine.
pub(crate) const RUN: &str = "run:";
/// Starts the key of a cared-for person.
pub(crate) const PERSON: &str = "person:";
/// Starts the key of the reminder preferences of a member.
pub(crate) const REMINDERS: &str = "reminders:";
/// Starts the key of until when nothing is asked about a task.
pub(crate) const PAUSE: &str = "pause:";
/// Starts the key of who is asked in my place.
pub(crate) const RELIEF: &str = "relief:";
/// Starts the key of where a phone can be woken.
pub(crate) const WAKE_ENDPOINT: &str = "wake_endpoint:";
pub(crate) const FAMILY_KEY_UPDATE_OF: &str = "family_key_update:";

/// Starts the key of what a device tells of its backups.
pub(crate) const BACKUP_STATUS: &str = "backup_status:";
/// Starts the key of who a former member is today.
pub(crate) const SUCCESSOR: &str = "successor:";
/// Starts the key of the seal of a recovery sheet.
pub(crate) const SHEET_SEAL: &str = "sheet_seal:";

/// Where the task is, at the root of its area.
pub(crate) fn task_key(task_id: TaskId) -> String {
    format!("{TASK}{task_id}")
}

/// Starts the keys of what was changed about the task, at the root of its
/// area.
pub(crate) fn next_task_prefix(task_id: TaskId) -> String {
    format!("{NEXT_TASK}{task_id}:")
}

/// Where it says that an offer for a task is over, at the root of the area.
pub(crate) fn closed_offer_key(offer_id: OfferId) -> String {
    format!("{TASK_OFFER}{offer_id}:closed")
}

/// Where the pause of a task is, at the root of the background area.
pub(crate) fn pause_key(task_id: TaskId) -> String {
    format!("{PAUSE}{task_id}")
}

/// Where it says who is asked in my place, at the root of the background area.
pub(crate) fn relief_key(responsibility_id: ResponsibilityId) -> String {
    format!("{RELIEF}{responsibility_id}")
}

/// Where the responsibility is, at the root of the family area.
pub(crate) fn responsibility_key(responsibility_id: ResponsibilityId) -> String {
    format!("{RESPONSIBILITY}{responsibility_id}")
}

/// Where the routine is, at the root of the family area.
pub(crate) fn routine_key(routine_id: RoutineId) -> String {
    format!("{ROUTINE}{routine_id}")
}

/// Where the size is, at the root of the family area.
pub(crate) fn size_key(size_id: SizeId) -> String {
    format!("{SIZE}{size_id}")
}

/// What the keys of a run begin with, at the root of the family area.
pub(crate) fn run_prefix(run_key: RunKey) -> String {
    let RunKey { routine_id, day } = run_key;
    format!("{RUN}{routine_id}:{day}:")
}

/// Where the list is, at the root of its area.
pub(crate) fn list_key(list_id: ListId) -> String {
    format!("{LIST}{list_id}")
}

/// Where the entry of a list is, at the root of its area.
pub(crate) fn list_item_key(item_id: ItemId) -> String {
    format!("{LIST_ITEM}{item_id}")
}

/// Starts the keys of everything about the event, at the root of its area.
pub(crate) fn event_prefix(event_id: EventId) -> String {
    format!("{EVENT}{event_id}:")
}

/// Where it says that the event is a birthday, at the root of the family area.
pub(crate) fn birthday_prefix(event_id: EventId) -> String {
    format!("{BIRTHDAY}{event_id}:")
}

/// Starts the keys of everything about the block, at the root of the family
/// area.
pub(crate) fn event_symbol_key(event_id: EventId) -> String {
    format!("{EVENT_SYMBOL}{event_id}")
}

pub(crate) fn busy_prefix(busy_id: BusyId) -> String {
    format!("{BUSY}{busy_id}:")
}

/// Starts the keys of everything about the feed, at the root of its area.
pub(crate) fn feed_prefix(feed_id: FeedId) -> String {
    format!("{FEED}{feed_id}:")
}

/// Starts the keys of what waits for one file, at the root of the background
/// area.
pub(crate) fn inbox_prefix(entry_id: InboxEntryId) -> String {
    format!("{INBOX}{entry_id}:")
}

/// Starts the keys of everything about the job, at the root of its area.
pub(crate) fn job_prefix(job_id: JobId) -> String {
    format!("{JOB}{job_id}:")
}

/// Starts the keys of what the device can do, at the root of the area.
pub(crate) fn device_status_prefix(device_id: DeviceId) -> String {
    format!("{DEVICE_STATUS}{device_id}:")
}

/// Where the reminder preferences of the member are, at the root of the family
/// area.
pub(crate) fn reminders_key(member_id: MemberId) -> String {
    format!("{REMINDERS}{member_id}")
}
