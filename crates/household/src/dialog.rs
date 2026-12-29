//! Data the pages show: plain data without behaviour.

use std::num::NonZeroU16;

use jiff::civil::{Date, Time};
use mentalibra_core::{
    birthday::{BirthdayProblem, GiftPlan, YearlyDate},
    event::{BusyLabel, BusyReason, EventTime},
    event_draft::EventVisibility,
    household::{CodeLine, Timestamp},
    list::{ListKind, Urgency},
    list_draft::ListProblem,
    reminder::{NotificationAccess, ReminderPreferences, ReminderProblem},
    responsibility::OwnerPart,
    responsibility_draft::ResponsibilityProblem,
    routine_draft::RoutineProblem,
    run::{RunState, RunStepState},
    size::{SizeKind, SizeProblem},
    task_draft::AssignmentScope,
    visibility::Visibility,
};
use mentalibra_store::backup::BackupProblem;
use serde::{Deserialize, Serialize};

use crate::autostart_provider::AutostartState;

/// What the pages show about a household.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HouseholdSummary {
    pub household_name: String,
    pub member_names: Vec<String>,
}

/// Everybody in the household as the household page shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HouseholdMembersSummary {
    pub household_name: String,
    pub members: Vec<MemberSummary>,
    pub cared_for_persons: Vec<CaredForPersonSummary>,
}

/// A member of the household.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MemberSummary {
    /// Hexadecimal.
    pub member_id: String,
    pub name: String,
    /// Whoever uses this device.
    pub is_me: bool,
    pub device_count: usize,
}

/// A cared-for person of the household.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CaredForPersonSummary {
    /// Hexadecimal, as the page hands it back to change the person.
    pub person_id: String,
    pub name: String,
    pub birth_date: Option<Date>,
}

/// Somebody a task can be for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PersonName {
    /// Hexadecimal.
    pub person_id: String,
    pub name: String,
    /// Only members can be responsible for a task.
    pub is_member: bool,
    /// Whoever uses this device.
    pub is_me: bool,
}

/// A task as it was typed, with the identifiers the page was given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskInput {
    pub title: String,
    pub visibility: Visibility,
    /// Then whoever does what belongs to it takes care of the task.
    pub responsibility_id: Option<String>,
    /// Somebody else is asked first.
    pub assignee: Option<String>,
    pub notes: String,
    pub person_ids: Vec<String>,
    pub due: Option<DueInput>,
    /// Then it is answered instead of done.
    pub question: Option<QuestionInput>,
    /// What follows whenever it is done.
    pub next_steps: Vec<NextStepInput>,
}

/// What a task asks, on the way to the form and back. The text is the title of
/// the task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value")]
pub enum QuestionInput {
    YesNo {
        on_yes: Vec<NextStepInput>,
        on_no: Vec<NextStepInput>,
    },
    /// Whether a size still fits.
    Size {
        /// Hexadecimal.
        person_id: String,
        size: SizeKind,
        on_new: Vec<NextStepInput>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value")]
pub enum AnswerValue {
    Yes,
    No,
    SizeFits,
    NewSize(String),
}

/// An answer, and the question as the page showed it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct AnswerInput {
    pub key: OccurrenceKey,
    pub shown: QuestionInput,
    pub answer: AnswerValue,
}

/// Which of several answers is right. The number of the key is that of the
/// dispute.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct AnswerChoiceInput {
    pub key: OccurrenceKey,
    /// Hexadecimal. The one that gave the right answer.
    pub device_id: String,
    /// All that the page showed.
    pub shown: Vec<ShownAnswer>,
}

/// One answer as the page showed it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ShownAnswer {
    /// Hexadecimal.
    pub device_id: String,
    pub answered_at: String,
}

/// How answering a question ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum AnswerTaskOutcome {
    Saved,
    Invalid(SizeProblem),
    /// Something else is asked by now, or there is another answer. The page
    /// shows it anew.
    OutOfDate,
    Missing,
}

/// Different answers to the same question. Until somebody has chosen, nothing
/// follows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AnswerDispute {
    /// Which occurrence it is about.
    pub number: u32,
    pub answers: Vec<GivenAnswer>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GivenAnswer {
    /// Hexadecimal.
    pub device_id: String,
    /// In milliseconds. As a text, because a wrong clock may give a number that
    /// is too large for the page.
    pub answered_at: String,
    /// Missing if the person does not belong to the household any more.
    pub answered_by: Option<String>,
    pub answer: AnswerValue,
    /// Of the tasks that would follow.
    pub next_titles: Vec<String>,
}

/// One consequence of doing a task, on the way to the form and back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value")]
pub enum NextStepInput {
    CreateTask(NextTaskInput),
    /// This task does not come back any more.
    EndSeries,
    /// Neither do the others that began together with it.
    EndGroup,
}

/// Another task, counted from the day this one is done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextTaskInput {
    /// Hexadecimal. Missing if the step is new.
    pub step_id: Option<String>,
    pub title: String,
    pub after_days: u16,
    pub repeat_every_days: Option<NonZeroU16>,
    pub ends_after_days: Option<u16>,
    pub question: Option<QuestionInput>,
    pub next_steps: Vec<NextStepInput>,
}

/// One occurrence of a task as the page shows it. The page hands it back, so
/// that a tap never reaches another one.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct OccurrenceKey {
    /// Hexadecimal.
    pub task_id: String,
    pub number: u32,
    pub is_private: bool,
}

/// When a task is due, on the clock of this device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DueInput {
    pub date: Date,
    pub time: Option<Time>,
    pub rhythm: Option<RhythmInput>,
}

/// How a task comes back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RhythmInput {
    pub every: u16,
    pub unit: RhythmUnit,
    /// Only for weeks, 1 for Monday, in order.
    pub weekdays: Vec<i8>,
}

/// What a rhythm counts in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RhythmUnit {
    Days,
    Weeks,
    Months,
    Years,
}

/// What was changed on the form of a task.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TaskEditInput {
    pub key: OccurrenceKey,
    /// The draft the row came with.
    pub before: TaskInput,
    pub after: TaskInput,
}

/// Who is to take care of a task.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct AssignmentInput {
    pub key: OccurrenceKey,
    /// Missing if nobody has taken it on.
    pub assignee: Option<String>,
    pub scope: AssignmentScope,
    /// A word to whoever is asked.
    pub note: String,
    /// They are to hear of it at once.
    pub is_urgent: bool,
}

/// How assigning a task ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum AssignTaskOutcome {
    Saved,
    /// It stays as it is until somebody agrees.
    Offered,
    /// It is gone, or not any more as the page shows it.
    Missing,
}

/// Somebody I can give a task to, and how it goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AssignmentChoice {
    pub scope: AssignmentScope,
    /// Hexadecimal. Missing for nobody.
    pub assignee: Option<String>,
    /// Missing for nobody and for me.
    pub assignee_name: Option<String>,
    /// Whoever is asked first. Missing if it happens at once.
    pub asked_name: Option<String>,
}

/// An offer for a task as the page showed it, so that nobody answers another
/// one.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TaskOfferKey {
    pub key: OccurrenceKey,
    /// Hexadecimal.
    pub offer_id: String,
}

/// What somebody says to an offer for a task.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TaskOfferAnswerInput {
    pub offer: TaskOfferKey,
    pub is_accepted: bool,
    /// Only for whoever would rather not.
    pub note: String,
}

/// An offer for a task as I see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskOfferSummary {
    /// Hexadecimal. The page hands it back.
    pub offer_id: String,
    pub kind: OfferKind,
    pub scope: AssignmentScope,
    /// Missing if they do not belong to the household any more.
    pub other_name: Option<String>,
    pub note: String,
    pub is_urgent: bool,
    /// What they said to it. Only if they would rather not.
    pub refusal: Option<String>,
    /// They have had enough time to answer.
    pub is_unanswered: bool,
}

/// How putting off a task ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum PostponeTaskOutcome {
    Saved,
    /// It is no longer mine, or no longer open.
    Missing,
    /// This device can only keep it after the app PIN was entered once.
    NotAvailable,
}

/// Which tasks the page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskFilter {
    /// Those I take care of.
    Mine,
    All,
    Private,
    /// What was done lately, the latest first.
    Done,
    /// Deleted ones, the latest first.
    Trash,
}

/// When a task is due, seen from today.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum TaskGroup {
    /// Due before today. The app does not call it late.
    StillOpen,
    Today,
    ThisWeek,
    Later,
    WithoutDate,
}

/// A task as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskRow {
    /// Hexadecimal.
    pub task_id: String,
    /// Which occurrence of the task it is. The page hands both back.
    pub number: u32,
    pub title: String,
    pub is_private: bool,
    pub group: TaskGroup,
    /// On the clock of this device.
    pub date: Option<Date>,
    pub time: Option<Time>,
    /// Hexadecimal. Whoever takes care of this occurrence.
    pub assignee: Option<String>,
    /// Somebody other than usual takes care of it, only this time.
    pub is_substituted: bool,
    pub is_recurring: bool,
    /// Then it stays where the task before is: private or shared.
    pub follows_task: bool,
    /// Missing while nobody of the household takes care of it.
    pub assignee_name: Option<String>,
    /// What the form begins with to edit the task.
    pub draft: TaskInput,
    /// Whom it is for.
    pub person_names: Vec<String>,
    /// Another app wrote a due date that this one cannot read.
    pub has_unreadable_due: bool,
    /// Another app wrote a question that this one cannot read. Then the task
    /// cannot be done here.
    pub has_unreadable_question: bool,
    /// The size known by now, if the task asks for one.
    pub latest_size: Option<String>,
    pub dispute: Option<AnswerDispute>,
    /// The list it comes from, if that is still there.
    pub list: Option<ListLink>,
    /// Only for what was done.
    pub completion: Option<CompletionSummary>,
    /// Only if I am part of it.
    pub offer: Option<TaskOfferSummary>,
    /// Everything I can do about who takes care of it.
    pub choices: Vec<AssignmentChoice>,
}

/// When an occurrence was done and by whom.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CompletionSummary {
    pub on: Date,
    /// Missing if the person does not belong to the household any more.
    pub completed_by: Option<String>,
    /// Only if it was a question.
    pub answer: Option<AnswerValue>,
    pub can_reopen: bool,
}

/// The tasks that match a filter, and what a new one needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TasksSummary {
    pub filter: TaskFilter,
    pub rows: Vec<TaskRow>,
    pub persons: Vec<PersonName>,
    pub is_private_area_open: bool,
}

/// An event as it was typed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventInput {
    pub title: String,
    pub place: Option<String>,
    /// On the clock of its time zone.
    pub time: EventTime,
    pub rhythm: Option<EventRhythmInput>,
    /// Hexadecimal.
    pub person_ids: Vec<String>,
    pub visibility: EventVisibility,
    /// Counts only if the others see that I am busy.
    pub busy_reason: BusyReason,
}

/// How an event comes back, as it was typed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventRhythmInput {
    pub rhythm: RhythmInput,
    /// Missing if it goes on.
    pub last_date: Option<Date>,
}

/// An event as the page shows it. The page hands it back, so that a tap never
/// reaches another one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventKey {
    /// Hexadecimal.
    pub event_id: String,
    /// Whether it is in the private area. The others may still see that I am
    /// busy.
    pub is_private: bool,
}

/// What was changed about an event.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct EventEditInput {
    pub key: EventKey,
    /// The draft the event came with.
    pub before: EventInput,
    pub after: EventInput,
}

/// Names one day of an event that comes back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventDayKey {
    pub event: EventKey,
    /// The day it starts, on the clock of its time zone.
    pub day: Date,
}

/// Where an event that comes back was ended. The page hands it back to undo
/// that.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeriesRemoval {
    /// The first day that is gone.
    pub key: EventDayKey,
    /// In milliseconds. The days that were deleted along with it have the same.
    pub removed_at: i64,
}

/// What was changed about one day of an event that comes back, or from it on.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct EventDayEditInput {
    pub key: EventDayKey,
    /// The draft the event came with, with the time of this day.
    pub before: EventInput,
    pub after: EventInput,
}

/// How many days the calendar shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CalendarView {
    Week,
    Month,
}

/// The week or the month with this day in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarPeriod {
    pub view: CalendarView,
    /// Today if it is missing.
    pub date: Option<Date>,
}

/// Part of the calendar, and what a new event needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CalendarSummary {
    pub view: CalendarView,
    pub date: Date,
    pub today: Date,
    /// Whole weeks from Monday on.
    pub days: Vec<CalendarDay>,
    pub persons: Vec<PersonName>,
    pub is_private_area_open: bool,
    /// Of this device, as an IANA name.
    pub time_zone: String,
}

/// A day of the calendar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CalendarDay {
    pub date: Date,
    /// Whole days first, then by when they start.
    pub rows: Vec<CalendarRow>,
}

/// Something that takes place on a day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CalendarRow {
    /// When it starts, if that is on this day.
    pub start: Option<Time>,
    /// When it ends, if that is on this day.
    pub end: Option<Time>,
    /// Good to know, but nothing to do, like holidays.
    pub is_notice: bool,
    pub subject: CalendarRowSubject,
}

/// What a row of the calendar is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum CalendarRowSubject {
    Event(Box<EventSummary>),
    /// Somebody is busy.
    Busy {
        /// Missing if the person does not belong to the household any more.
        name: Option<String>,
        is_me: bool,
        /// Missing if nobody says why.
        label: Option<BusyLabel>,
    },
}

/// An event as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EventSummary {
    pub key: EventKey,
    /// What the form begins with to edit it. Its time is the first one.
    pub draft: EventInput,
    /// This time, on the clock of its time zone.
    pub time: EventTime,
    pub is_recurring: bool,
    /// It comes back in a way this app cannot follow. Only the first time
    /// shows.
    pub has_unknown_days: bool,
    /// Another calendar wrote it in a way this app cannot change.
    pub can_edit: bool,
    /// Whom it is about.
    pub person_names: Vec<String>,
    /// The feed it comes from.
    pub feed_name: Option<String>,
}

/// What the page about subscribed calendars shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FeedsSummary {
    /// By name.
    pub feeds: Vec<FeedSummary>,
    /// Whom the events can be about.
    pub persons: Vec<PersonName>,
    /// Otherwise there may be private ones that do not show.
    pub is_private_area_open: bool,
}

/// A calendar that is subscribed to, as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FeedSummary {
    pub feed_id: String,
    pub visibility: Visibility,
    pub name: String,
    /// Where it comes from. Nobody sees the link again: it may hold a key.
    pub host: Option<String>,
    pub person_ids: Vec<String>,
    pub is_reminding: bool,
}

/// What is on today, for whoever uses this device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TodaySummary {
    pub date: Date,
    /// Mine that are running or about to begin.
    pub routines: Vec<RunSummary>,
    /// Responsibilities somebody asks me about, or answered me about.
    pub offers: Vec<ResponsibilityRow>,
    /// The same for single tasks.
    pub task_offers: Vec<TaskRow>,
    /// Mine that have waited for long. Somebody could relieve me.
    pub follow_ups: Vec<TaskRow>,
    pub events: Vec<CalendarRow>,
    /// Mine.
    pub due_today: Vec<TaskRow>,
    /// Mine, from earlier days.
    pub still_open: Vec<TaskRow>,
    /// Due by now, and nobody takes care of them yet.
    pub unassigned: Vec<TaskRow>,
    pub first_event_tomorrow: Option<CalendarRow>,
    pub persons: Vec<PersonName>,
    pub is_private_area_open: bool,
}

/// A list as the page shows it. The page hands it back, so that a tap never
/// reaches another one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListKey {
    /// Hexadecimal.
    pub list_id: String,
    pub is_private: bool,
}

/// An entry of a list as the page shows it. The page hands it back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemKey {
    /// Hexadecimal.
    pub item_id: String,
    pub is_private: bool,
}

/// What the page of a task needs to lead to the list it comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListLink {
    pub key: ListKey,
    pub name: String,
}

/// A new list as it was typed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ListInput {
    pub name: String,
    pub kind: ListKind,
    pub visibility: Visibility,
}

/// An entry of a list as it was typed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemInput {
    pub text: String,
    /// Where to buy it. Missing if it does not matter.
    pub store: Option<String>,
    pub urgency: Option<Urgency>,
}

/// What was changed about an entry.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ItemEditInput {
    pub key: ItemKey,
    /// The draft the row came with.
    pub before: ItemInput,
    pub after: ItemInput,
}

/// Which lists the page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ListFilter {
    Active,
    /// Deleted ones, the latest first.
    Trash,
}

/// The lists that match a filter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListsSummary {
    pub filter: ListFilter,
    pub rows: Vec<ListRow>,
    pub is_private_area_open: bool,
}

/// A list among others.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListRow {
    pub key: ListKey,
    pub name: String,
    pub kind: ListKind,
    /// The first open ones.
    pub first_items: Vec<String>,
}

/// A single list with its entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListSummary {
    pub key: ListKey,
    pub name: String,
    pub kind: ListKind,
    /// Those needed soon first.
    pub open_items: Vec<ItemRow>,
    /// Checked off or turned into a task, the latest first.
    pub done_items: Vec<ItemRow>,
    /// To choose from.
    pub known_stores: Vec<String>,
}

/// An entry of a list as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItemRow {
    pub key: ItemKey,
    pub list_name: String,
    /// What it says, and what the form begins with.
    pub draft: ItemInput,
    /// What became of the task it was turned into. Missing if it was not.
    pub task: Option<ItemTask>,
}

/// What became of the task an entry was turned into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ItemTask {
    Open,
    Done,
    Trash,
    /// Private and locked, private to somebody else, or gone.
    OutOfSight,
}

/// How the page finds the list that was just created.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum CreateListOutcome {
    Saved(ListKey),
    Invalid(ListProblem),
    /// The page asks for the app PIN and tries again.
    PrivateAreaLocked,
}

/// What resetting a list has changed. The page hands it back to undo it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListReset {
    /// Hexadecimal.
    pub reset_id: String,
    pub items: Vec<ResetItem>,
}

/// How an entry was checked off before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResetItem {
    /// Hexadecimal.
    pub item_id: String,
    pub done_at: Timestamp,
    /// Hexadecimal.
    pub done_by: String,
}

/// How resetting a list ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum ResetListOutcome {
    Reset(ListReset),
    /// It is gone, in the trash, or private and locked by now.
    Missing,
}

/// How copying a list ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum CopyListOutcome {
    /// The new list.
    Saved(ListKey),
    Invalid(ListProblem),
    /// It is gone, in the trash, or private and locked by now.
    Missing,
}

/// Which entries of all shopping lists the page shows.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ShoppingFilter {
    /// Missing for all stores.
    pub store: Option<String>,
}

/// What is open on all shopping lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShoppingSummary {
    /// Stores with something to buy.
    pub stores: Vec<String>,
    pub groups: Vec<ShoppingGroup>,
}

/// What to buy together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShoppingGroup {
    /// Missing if the store does not matter.
    pub store: Option<String>,
    pub items: Vec<ItemRow>,
}

/// One device of the household as the device page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeviceSummary {
    /// Hexadecimal, as the page hands it back to remove the device.
    pub device_id: String,
    pub device_name: String,
    /// The same for every device of one person.
    pub member_id: String,
    pub member_name: String,
    pub is_this_device: bool,
    /// The device that let it in. Missing for the first one of the household.
    pub added_by: Option<String>,
    pub added_at: Timestamp,
    /// When it joined with the recovery sheet, without anybody confirming it.
    pub joined_with_sheet_at: Option<Timestamp>,
}

/// What "Today" tells about the devices and the recovery sheet until it was
/// read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RecoveryNotices {
    /// Devices that joined with the sheet since the last read.
    pub sheet_joins: Vec<DeviceSummary>,
    /// Devices that left since the last read, because the one that let them in
    /// was removed. Nobody removed them on purpose.
    pub dropped_devices: Vec<DeviceSummary>,
    /// Another device confirmed a new sheet since the last read.
    pub sheet_replaced: bool,
    /// The sheet valid when the notices were read, hexadecimal. The page
    /// hands it back with the joins it showed, so that only these count as
    /// read.
    pub sheet_id: Option<String>,
}

/// A removal that contradicts another one. The person decides whether it
/// counts, only for this device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DisputedRemovalSummary {
    /// The page hands it back with the answer.
    pub entry_id: String,
    pub removed_by: DeviceSummary,
    pub removed_devices: Vec<DeviceSummary>,
    /// The answer, missing while nobody gave one here.
    pub counts: Option<bool>,
}

/// The answer to a [`DisputedRemovalSummary`].
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RemovalDecision {
    pub entry_id: String,
    pub counts: bool,
}

/// Why devices do not stay in sync.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum SyncNoticeKind {
    AppUpdateNeeded,
    InvalidChanges,
    HistoryRepaired,
    UnusableKey,
    NewerEntries,
    ManyEntries,
    ThisDeviceRemoved,
    UnusableSheet,
}

/// A notice about syncing as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SyncNoticeSummary {
    pub kind: SyncNoticeKind,
    /// Missing if no known device is concerned.
    pub device_name: Option<String>,
}

/// A recovery sheet or a personal sheet to print or copy by hand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecoverySheet {
    pub household_name: String,
    /// Only on a personal sheet, which opens the private area of this person.
    pub person_name: Option<String>,
    pub sheet_id: String,
    pub created_at: Timestamp,
    pub lines: Vec<CodeLine>,
}

/// How the backups of this device and of the household are doing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackupStatus {
    /// `None` until somebody chose one on this device.
    pub folder_name: Option<String>,
    pub last_saved_at: Option<Timestamp>,
    /// Without one no backup could be opened. Sheets of earlier versions of
    /// the app do not count.
    pub has_usable_sheet: bool,
    /// The last day another device told of a backup.
    pub household_saved_on: Option<Date>,
    /// "Today" says so.
    pub is_notice_due: bool,
    /// Why the last attempt failed.
    pub problem: Option<BackupProblem>,
    /// The sheet with which this device backs up the private area. `None`
    /// without one, or if the area was not open here since it was made.
    pub personal_sheet_id: Option<String>,
    /// Whether the last backup of this device has a private part.
    pub includes_private_area: bool,
}

/// What is in a backup, before anything is restored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackupPreview {
    pub household_name: String,
    pub saved_at: Timestamp,
    pub saved_by_device: String,
    pub saved_by_member: String,
    /// Hexadecimal, as in [`BackupMember`].
    pub saved_by_member_id: String,
    /// Always that of `saved_by_member`. It opens with their personal sheet.
    pub has_private_part: bool,
    /// The household had not agreed whether that device still belongs to it.
    pub is_disputed: bool,
    pub members: Vec<BackupMember>,
}

/// Somebody who can go on with the household.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackupMember {
    /// Hexadecimal.
    pub member_id: String,
    pub name: String,
}

/// Who goes on with the household of a backup, and where.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RestoreDraft {
    /// Hexadecimal, as in [`BackupMember`].
    pub former_member_id: String,
    pub device_name: String,
}

/// An invitation to show to the invited device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShareableHouseholdInvitation {
    /// The requests for it carry the same.
    pub invitation_id: u64,
    pub invitation_code: String,
    pub qr_image: QrImage,
    pub expires_at: Timestamp,
}

/// Who wants to join, shown to the one who invited.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JoinRequestSummary {
    pub request_id: u32,
    pub invitation_id: u64,
    /// Afterwards the device is turned away.
    pub expires_at: Timestamp,
    pub device_name: String,
    /// Missing if it is another device of the same member.
    pub person_name: Option<String>,
}

/// A QR code: `size` rows of `size` modules, `true` for dark ones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QrImage {
    pub size: usize,
    pub modules: Vec<bool>,
}

/// Why a household cannot be founded with this input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum InputProblem {
    HouseholdNameMissing,
    MemberNameMissing,
    DeviceNameMissing,
    PinTooShort,
    PasswordTooShort,
    VaultLossNotConfirmed,
    PrivateAreaLocked,
    VaultAlreadyExists,
}

/// How this device goes on while no window is open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackgroundSettings {
    pub autostart: AutostartState,
}

/// What became of the switch for starting the app at sign-in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum SaveAutostartOutcome {
    Saved,
    NotAllowed,
}

/// How whoever uses this device is reminded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReminderSettings {
    /// On every device of this member.
    pub preferences: ReminderPreferences,
    /// This device does not remind.
    pub is_silent: bool,
    pub access: NotificationAccess,
}

/// The settings as they were typed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ReminderSettingsEdit {
    pub preferences: ReminderPreferences,
    pub is_silent: bool,
}

/// What came of saving the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum SaveSettingsOutcome {
    Saved,
    Invalid(ReminderProblem),
}

/// Whether a test reminder is going to come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum TestReminderOutcome {
    Scheduled,
    NotAllowed,
}

/// How the others may wake this phone.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", content = "value")]
pub enum WakeMethod {
    /// Not at all: it looks by itself every now and then.
    PeriodicOnly,
    /// Through the app with this identifier.
    Distributor(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum WakeMethodOutcome {
    Chosen,
    /// The app has been removed in the meantime.
    NoDistributor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum WakeState {
    PeriodicOnly,
    /// The push service has not sent an address yet.
    Registering,
    On,
    /// Somebody has removed the chosen app.
    DistributorMissing,
}

/// What the page about waking shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WakeSettings {
    pub state: WakeState,
    pub distributors: Vec<DistributorSummary>,
    pub chosen_distributor_id: Option<String>,
}

/// An app that passes signals on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DistributorSummary {
    pub distributor_id: String,
    pub name: String,
}

/// A step of a routine as it was typed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepInput {
    /// Hexadecimal. Missing for a new one.
    pub step_id: Option<String>,
    pub title: String,
    pub minutes: u16,
    pub is_break: bool,
}

/// A routine as it was typed, with the identifiers the page was given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineInput {
    pub title: String,
    /// On the clock of its time zone.
    pub goal_time: Time,
    /// Missing for a new one: it gets the one of this device.
    pub time_zone: Option<String>,
    /// 1 for Monday.
    pub weekdays: Vec<i8>,
    pub steps: Vec<StepInput>,
    /// Who carries it out.
    pub member_ids: Vec<String>,
    /// Whom it is for.
    pub person_ids: Vec<String>,
    pub lead_minutes: u16,
    pub holds_back: bool,
    pub paused_until: Option<Date>,
}

/// What was changed about a routine on its form.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RoutineEditInput {
    /// Hexadecimal.
    pub routine_id: String,
    /// As the form showed it.
    pub before: RoutineInput,
    pub after: RoutineInput,
}

/// Which routines the page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoutineFilter {
    Active,
    /// Deleted ones, the latest first.
    Trash,
}

/// A routine among others.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RoutineRow {
    /// Hexadecimal.
    pub routine_id: String,
    pub title: String,
    /// On the clock of its time zone, like the goal. Missing if it cannot be
    /// calculated.
    pub starts_at: Option<Time>,
    /// Only if this device has another one.
    pub other_time_zone: Option<String>,
    /// Whom it is for.
    pub person_names: Vec<String>,
    /// Only while it is paused.
    pub paused_until: Option<Date>,
    /// What the form begins with to edit the routine.
    pub draft: RoutineInput,
    /// What somebody else made of the steps at the same time.
    pub other_steps: Vec<StepInput>,
    /// Without this, the routine never reminds. It was damaged or comes from a
    /// newer app.
    pub is_readable: bool,
    /// What would fit better, going by how it went lately.
    pub suggestion: Option<SuggestionRow>,
}

/// A suggestion with the times it leads to, on the clock of the routine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum SuggestionRow {
    /// A step usually takes so many minutes.
    LongerStep {
        /// Hexadecimal.
        step_id: String,
        title: String,
        minutes: u16,
        /// When it would begin then.
        starts_at: Time,
    },
    /// It usually begins at this time.
    LaterStart { usual_start: Time, goal_time: Time },
}

/// The routines that match a filter, and what a new one needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RoutinesSummary {
    pub filter: RoutineFilter,
    pub rows: Vec<RoutineRow>,
    pub persons: Vec<PersonName>,
}

/// A step with the time it begins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StepRow {
    /// Hexadecimal.
    pub step_id: String,
    pub title: String,
    /// On the clock of the routine.
    pub begins: Time,
    pub minutes: u16,
    pub is_break: bool,
}

/// What the form of a routine shows while somebody types.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum PreviewRoutineOutcome {
    Planned(Vec<StepRow>),
    Invalid(RoutineProblem),
}

/// A routine on one day. The page hands it back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunKey {
    /// Hexadecimal.
    pub routine_id: String,
    /// The day of its goal where the routine belongs.
    pub day: Date,
}

/// How far a routine is on one day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunSummary {
    pub key: RunKey,
    pub title: String,
    pub state: RunState,
    pub steps: Vec<RunStepRow>,
    pub goal_time: Time,
    /// Only if it is going to take noticeably longer.
    pub expected_time: Option<Time>,
    /// Only if there is noticeably more time than needed.
    pub spare_minutes: Option<i64>,
    /// Only if this device has another one.
    pub other_time_zone: Option<String>,
}

/// A step and how far it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunStepRow {
    pub step: StepRow,
    pub extra_minutes: u16,
    pub state: RunStepState,
}

/// How creating a routine ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum CreateRoutineOutcome {
    Saved,
    Invalid(RoutineProblem),
}

/// What the plan of the week is to show.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WeekPlanChoice {
    /// Everybody if there are none.
    pub person_ids: Vec<String>,
    /// Also what is for nobody in particular.
    pub with_unassigned: bool,
    /// Any day of the week to show. The usual week without one.
    pub week_of: Option<Date>,
}

/// The plan of a week.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WeekPlanSummary {
    /// Whom it can be made for.
    pub persons: Vec<PersonName>,
    pub today: Date,
    /// From Monday on.
    pub days: Vec<WeekPlanDayRow>,
}

/// One day of the plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WeekPlanDayRow {
    pub morning: Vec<WeekPlanRow>,
    pub afternoon: Vec<WeekPlanRow>,
    pub evening: Vec<WeekPlanRow>,
}

/// A box of the plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WeekPlanRow {
    pub target: SymbolTargetInput,
    pub title: String,
    pub symbol: Option<String>,
    /// Missing if it takes all day.
    pub time: Option<Time>,
    /// More than one if it does not take place every week.
    pub every_weeks: u16,
    /// Whoever left the household is left out.
    pub person_names: Vec<String>,
}

/// What a picture belongs to, by its identifier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value")]
pub enum SymbolTargetInput {
    Event(String),
    Routine(String),
}

/// Which picture somebody has chosen. None takes it away.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SymbolChoice {
    pub target: SymbolTargetInput,
    pub symbol: Option<String>,
}

/// How choosing a picture ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ChooseSymbolOutcome {
    Saved,
    /// It is gone or private by now.
    Missing,
}

/// Whom a part of a responsibility is to belong to.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value")]
pub enum PartOwnerInput {
    /// Hexadecimal.
    Member(String),
    Mentalibra,
    Nobody,
}

/// Whom a part of a responsibility belongs to, as the page names them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum PartOwnerName {
    Me,
    Other(String),
    Mentalibra,
    Nobody,
}

/// A responsibility as it was typed, with the identifiers the page was given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResponsibilityInput {
    pub title: String,
    /// Whom it is for.
    pub person_ids: Vec<String>,
    /// Counts only for a new one. After that it is handed over.
    pub remembering: PartOwnerInput,
    /// Counts only for a new one. After that it is handed over.
    pub doing: PartOwnerInput,
    pub knowledge: String,
    pub follow_up_days: u16,
}

/// What was changed about a responsibility on its form.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ResponsibilityEditInput {
    /// Hexadecimal.
    pub responsibility_id: String,
    /// As the form showed it.
    pub before: ResponsibilityInput,
    pub after: ResponsibilityInput,
}

/// Which responsibilities the page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResponsibilityFilter {
    Active,
    /// Deleted ones, the latest first.
    Trash,
}

/// What the responsibilities of a group have in common.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum ResponsibilityGroupKind {
    Remembers(PartOwnerName),
    Does(PartOwnerName),
    /// Nobody took on at least one part.
    Open,
    Trash,
}

/// Responsibilities the page shows together. One can be in several groups.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResponsibilityGroup {
    pub kind: ResponsibilityGroupKind,
    pub rows: Vec<ResponsibilityRow>,
}

/// A responsibility among others.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResponsibilityRow {
    /// Hexadecimal.
    pub responsibility_id: String,
    pub title: String,
    pub remembering: PartOwnerName,
    pub doing: PartOwnerName,
    /// Whom it is for.
    pub person_names: Vec<String>,
    pub open_task_count: usize,
    /// Two devices assigned it at the same time. One of them counts.
    pub has_conflict: bool,
    /// Only if I am part of it.
    pub offer: Option<OfferSummary>,
    /// I offered something at the same time as somebody else. Theirs is
    /// answered first.
    pub has_later_offer: bool,
}

/// Who has to answer an offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum OfferKind {
    /// Somebody would like me to take over.
    OfferedToMe,
    /// Somebody would like to take over from me.
    AskedOfMe,
    WaitingForOther,
}

/// An offer as I see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OfferSummary {
    /// Hexadecimal. The page hands it back.
    pub offer_id: String,
    pub kind: OfferKind,
    pub parts: Vec<OwnerPart>,
    /// Missing if they do not belong to the household any more.
    pub other_name: Option<String>,
    pub note: String,
    /// What they said to it. Only if they would rather not.
    pub refusal: Option<String>,
    /// They have had enough time to answer.
    pub is_unanswered: bool,
}

/// The responsibilities that match a filter, and what a new one needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResponsibilitiesSummary {
    pub filter: ResponsibilityFilter,
    pub groups: Vec<ResponsibilityGroup>,
    /// Those with an offer that needs me.
    pub offers: Vec<ResponsibilityRow>,
    pub persons: Vec<PersonName>,
    /// Hexadecimal. Other members who can be asked.
    pub askable_ids: Vec<String>,
    /// There was never one. From then on, older apps cannot take part.
    pub is_first: bool,
}

/// Parts of a responsibility, and to whom I can give them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HandOverChoice {
    pub parts: Vec<OwnerPart>,
    pub to: PartOwnerInput,
    pub to_name: PartOwnerName,
    /// Whoever is asked first. Missing if it happens at once.
    pub asked_name: Option<String>,
}

/// Everything about one responsibility.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResponsibilityDetails {
    pub row: ResponsibilityRow,
    /// What the form begins with to edit it.
    pub draft: ResponsibilityInput,
    /// Those that are open.
    pub tasks: Vec<TaskRow>,
    pub hand_overs: Vec<HandOverChoice>,
    /// Only if I do it, and if this device can keep the answer.
    pub relief: Option<ReliefSummary>,
}

/// Whom Mentalibra may ask if I do not get round to something. Only my own
/// devices know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReliefSummary {
    /// Hexadecimal. Missing if nobody is to be asked.
    pub member_id: Option<String>,
    pub choices: Vec<ReliefChoice>,
}

/// Somebody who can be asked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReliefChoice {
    /// Hexadecimal. The page hands it back.
    pub member_id: String,
    pub name: String,
}

/// Whom I want to be asked in my place.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ReliefInput {
    /// Hexadecimal.
    pub responsibility_id: String,
    /// Hexadecimal. Missing if nobody is to be asked.
    pub member_id: Option<String>,
}

/// How agreeing on that ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum AgreeOnReliefOutcome {
    Saved,
    /// I do not do it any more, or they do not belong to the household.
    NotAllowed,
    /// This device can only keep it after the app PIN was entered once.
    NotAvailable,
}

/// How showing a responsibility ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum ShowResponsibilityOutcome {
    Found(Box<ResponsibilityDetails>),
    Missing,
}

/// How creating a responsibility ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum CreateResponsibilityOutcome {
    Saved,
    Invalid(ResponsibilityProblem),
    /// It is for two others, or for somebody who hears of nothing right now.
    CannotAsk,
}

/// Who is to have parts of a responsibility.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct HandOverInput {
    /// Hexadecimal.
    pub responsibility_id: String,
    pub parts: Vec<OwnerPart>,
    pub to: PartOwnerInput,
    pub note: String,
}

/// How handing over a responsibility ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum HandOverOutcome {
    HandedOver,
    /// It stays as it is until somebody agrees.
    Offered,
    /// Not any more, or not at all.
    NotAllowed,
    Missing,
}

/// An offer as the page showed it, so that nobody answers another one.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ResponsibilityOfferKey {
    /// Hexadecimal.
    pub responsibility_id: String,
    /// Hexadecimal.
    pub offer_id: String,
}

/// What somebody says to an offer.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct OfferAnswerInput {
    pub key: ResponsibilityOfferKey,
    pub is_accepted: bool,
    /// Only for whoever would rather not.
    pub note: String,
}

/// A size as it was typed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SizeInput {
    /// Hexadecimal.
    pub person_id: String,
    pub kind: SizeKind,
    pub value: String,
    pub measured_on: Date,
}

/// How saving a size ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum SaveSizeOutcome {
    Saved,
    Invalid(SizeProblem),
}

/// How removing a size ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum RemoveSizeOutcome {
    Saved,
    Missing,
}

/// One size as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SizeRow {
    /// Hexadecimal.
    pub size_id: String,
    pub kind: SizeKind,
    pub value: String,
    pub measured_on: Date,
    /// Then it goes with the answer and cannot be removed on its own.
    pub is_from_answer: bool,
    /// The one to buy.
    pub is_latest: bool,
}

/// The sizes of one person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PersonSizes {
    /// Hexadecimal.
    pub person_id: String,
    pub name: String,
    pub rows: Vec<SizeRow>,
}

/// Somebody whose birthday the household knows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BirthdayRow {
    /// Hexadecimal.
    pub person_id: String,
    pub name: String,
    pub birth_date: Date,
    /// It is in the calendar already.
    pub is_added: bool,
}

/// A birthday as the page sends it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BirthdayInput {
    /// Hexadecimal. Missing if somebody typed it.
    pub person_id: Option<String>,
    pub name: String,
    pub birthday: YearlyDate,
    /// What the event is called.
    pub title: String,
    pub gift: Option<GiftPlan>,
}

/// How adding birthdays ended. Either all are in the calendar or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum AddBirthdaysOutcome {
    Saved,
    Invalid(BirthdayProblem),
}

/// What the page of the sizes shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SizesSummary {
    pub today: Date,
    /// Only persons with a size.
    pub sizes: Vec<PersonSizes>,
    /// Everybody who can get one.
    pub persons: Vec<PersonName>,
}
