//! Data types of a calendar that is subscribed to: plain data without
//! behaviour.

use std::collections::BTreeSet;

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::{
    event::EventContent,
    household::{EventId, FeedId, MemberId},
    visibility::Visibility,
};

/// A calendar behind a link that anybody can offer, for example school
/// holidays.
#[derive(Clone, PartialEq, Eq)]
pub struct Feed {
    pub feed_id: FeedId,
    /// Follows from the area it is kept in. Nobody else hears of a private
    /// one, not even that somebody is busy.
    pub visibility: Visibility,
    pub name: String,
    /// Secret: it often holds a key.
    pub url: String,
    /// Whom its events are about.
    pub person_ids: BTreeSet<MemberId>,
    pub is_reminding: bool,
    /// Whether it had no events at all the last time.
    pub was_empty: bool,
    /// What was put into the inbox last. Missing for a shared one, and if all
    /// of it is to be fetched again.
    pub loaded_version: Option<String>,
}

/// A private feed and what the private area has of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivateFeed {
    pub feed: Feed,
    /// Several if own devices took over different ones at the same time. Then
    /// the events may be a mixture.
    pub applied_versions: BTreeSet<String>,
}

/// Without the link, so that it never ends up in a log.
impl std::fmt::Debug for Feed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Feed")
            .field("feed_id", &self.feed_id)
            .finish_non_exhaustive()
    }
}

/// A feed as it was typed.
#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct FeedDraft {
    /// Missing for a new one.
    pub feed_id: Option<FeedId>,
    /// Cannot change once it is there.
    pub visibility: Visibility,
    pub name: String,
    pub url: String,
    pub person_ids: BTreeSet<MemberId>,
    pub is_reminding: bool,
}

impl std::fmt::Debug for FeedDraft {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FeedDraft")
            .field("feed_id", &self.feed_id)
            .finish_non_exhaustive()
    }
}

/// Why a feed cannot be saved with this input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum FeedProblem {
    NameMissing,
    NameTooLong,
    AddressNotAllowed,
    AlreadyThere,
    TooMany,
}

/// An event as another calendar wrote it down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerEvent {
    /// Missing in some exports.
    pub uid: Option<String>,
    /// The day of a series that this event replaces.
    pub replaced_day: Option<Date>,
    pub content: EventContent,
    pub is_cancelled: bool,
}

/// What a file of a feed holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FeedContent {
    /// What the calendar calls itself.
    pub name: Option<String>,
    pub events: Vec<ServerEvent>,
    pub unreadable_count: u32,
}

/// Everything a feed brings, as the household keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportBatch {
    pub feed_id: FeedId,
    pub person_ids: BTreeSet<MemberId>,
    pub events: Vec<ImportedEvent>,
    /// Only then something that is not there is gone.
    pub is_complete: bool,
}

/// An event with the identifier it always gets here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedEvent {
    pub event_id: EventId,
    pub content: EventContent,
}

/// What to do with a batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportStep {
    Import,
    /// It may be a mistake of the server. The next time decides.
    WaitAndSee,
    TooLarge,
}

/// What somebody sees before subscribing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FeedPreview {
    pub suggested_name: Option<String>,
    pub event_count: usize,
    pub next_title: Option<String>,
    pub next_day: Option<Date>,
}

#[cfg(test)]
pub(crate) mod test_data {
    use super::*;
    use crate::event::{EventTime, test_data::*};

    pub const FEED_ID: FeedId = FeedId::from_bytes([5; 16]);

    pub fn feed() -> Feed {
        Feed {
            feed_id: FEED_ID,
            visibility: Visibility::Shared,
            name: "School holidays".into(),
            url: "https://example.org/holidays.ics?key=secret".into(),
            person_ids: BTreeSet::from([MemberId::from_bytes([3; 16])]),
            is_reminding: false,
            was_empty: false,
            loaded_version: None,
        }
    }

    pub fn content(title: &str, time: EventTime) -> EventContent {
        EventContent {
            title: title.into(),
            place: None,
            time,
            recurrence: None,
            excluded_days: BTreeSet::new(),
        }
    }

    pub fn server_event(uid: &str) -> ServerEvent {
        ServerEvent {
            uid: Some(uid.into()),
            replaced_day: None,
            content: content(uid, whole_days(DAY, DAY)),
            is_cancelled: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{test_data::*, *};

    #[test]
    fn a_link_never_ends_up_in_a_log() {
        let feed = feed();
        let draft = FeedDraft {
            feed_id: Some(FEED_ID),
            visibility: Visibility::Private,
            name: feed.name.clone(),
            url: feed.url.clone(),
            person_ids: feed.person_ids.clone(),
            is_reminding: feed.is_reminding,
        };
        for text in [format!("{feed:?}"), format!("{draft:?}")] {
            assert!(text.contains(&format!("{FEED_ID:?}")));
            assert!(!text.contains("example") && !text.contains("School"));
        }
    }
}
