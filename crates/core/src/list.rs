//! Data types of a list: plain data without behaviour.

use serde::{Deserialize, Serialize};

use crate::household::{ItemId, ListId, MemberId, ResetId, Timestamp};

/// A list of things to do, to remember or to buy. Who may see it follows from
/// the area it is kept in, together with its entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HouseholdList {
    pub list_id: ListId,
    pub name: String,
    pub kind: ListKind,
    pub created_at: Timestamp,
    /// Set while the list is in the trash.
    pub trashed_at: Option<Timestamp>,
}

/// What a list is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ListKind {
    Topic,
    /// Its entries may have a store and an urgency.
    Shopping,
}

/// An entry of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListItem {
    pub item_id: ItemId,
    pub list_id: ListId,
    pub text: String,
    /// Where to buy it. Missing if it does not matter.
    pub store: Option<String>,
    pub urgency: Option<Urgency>,
    /// Set once it was checked off.
    pub done: Option<ItemDone>,
    /// Since when it is a task. The task has the same identifier.
    pub moved_at: Option<Timestamp>,
    /// Set if it is open because the list was reset, and nobody has touched
    /// its check mark since.
    pub reset_id: Option<ResetId>,
    pub created_at: Timestamp,
}

/// When an entry was checked off, and by whom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemDone {
    pub at: Timestamp,
    pub by: MemberId,
}

/// What resetting a list has changed, to take it back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListReset {
    pub reset_id: ResetId,
    pub items: Vec<ResetItem>,
}

/// An entry that was checked off before the list was reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResetItem {
    pub item_id: ItemId,
    pub done: ItemDone,
}

/// How soon something is needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Urgency {
    Soon,
    SomeTime,
}
