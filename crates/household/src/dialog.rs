//! Data the pages show: plain data without behaviour.

use jiff::civil::{Date, Time};
use mentalibra_core::{
    household::{CodeLine, Timestamp},
    task_draft::AssignmentScope,
    visibility::Visibility,
};
use serde::{Deserialize, Serialize};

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
    pub assignee: Option<String>,
    pub person_ids: Vec<String>,
    pub due: Option<DueInput>,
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
    /// Missing while nobody of the household takes care of it.
    pub assignee_name: Option<String>,
    /// What the form begins with to edit the task.
    pub draft: TaskInput,
    /// Whom it is for.
    pub person_names: Vec<String>,
    /// Another app wrote a due date that this one cannot read.
    pub has_unreadable_due: bool,
    /// Only for what was done.
    pub completion: Option<CompletionSummary>,
}

/// When an occurrence was done and by whom.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CompletionSummary {
    pub on: Date,
    /// Missing if the person does not belong to the household any more.
    pub completed_by: Option<String>,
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

/// A recovery sheet to print or copy by hand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecoverySheet {
    pub household_name: String,
    pub sheet_id: String,
    pub created_at: Timestamp,
    pub lines: Vec<CodeLine>,
}

/// An invitation to show to the invited device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShareableHouseholdInvitation {
    pub invitation_code: String,
    pub qr_image: QrImage,
    pub expires_at: Timestamp,
}

/// Who wants to join, shown to the one who invited.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JoinRequestSummary {
    pub request_id: u32,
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
