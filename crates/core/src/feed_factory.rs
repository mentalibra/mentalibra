//! Creating a feed.

use crate::{
    feed::{Feed, FeedDraft},
    household::FeedId,
};

/// Creates a feed from what was typed.
#[derive(Debug)]
pub struct FeedFactory;

impl FeedFactory {
    /// `new_id` counts only for a new one. All of it is to be fetched again:
    /// the link or the persons may be other ones.
    pub fn create(draft: FeedDraft, new_id: FeedId) -> Feed {
        Feed {
            feed_id: draft.feed_id.unwrap_or(new_id),
            visibility: draft.visibility,
            name: draft.name.trim().into(),
            url: draft.url.trim().into(),
            person_ids: draft.person_ids,
            is_reminding: draft.is_reminding,
            was_empty: false,
            loaded_version: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        feed::test_data::{FEED_ID, feed},
        visibility::Visibility,
    };

    #[test]
    fn a_feed_is_as_typed_and_keeps_its_identifier() {
        let expected = feed();
        let draft = FeedDraft {
            feed_id: None,
            visibility: Visibility::Private,
            name: format!(" {} ", expected.name),
            url: format!("{}\n", expected.url),
            person_ids: expected.person_ids.clone(),
            is_reminding: true,
        };
        let expected = Feed {
            visibility: Visibility::Private,
            is_reminding: true,
            ..expected
        };
        assert_eq!(FeedFactory::create(draft.clone(), FEED_ID), expected);
        let existing = FeedDraft {
            feed_id: Some(FEED_ID),
            ..draft
        };
        let other = FeedId::from_bytes([6; 16]);
        assert_eq!(FeedFactory::create(existing, other), expected);
    }
}
