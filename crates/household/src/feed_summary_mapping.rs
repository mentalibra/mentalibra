//! Turns a feed into what the page shows.

use mentalibra_core::{feed::Feed, household::MemberId};
use mentalibra_dav::server_address_rules::ServerAddressRules;

use crate::dialog::FeedSummary;

impl From<Feed> for FeedSummary {
    fn from(feed: Feed) -> Self {
        Self {
            feed_id: feed.feed_id.to_string(),
            visibility: feed.visibility,
            host: ServerAddressRules::find_host(&feed.url),
            name: feed.name,
            person_ids: feed.person_ids.iter().map(MemberId::to_string).collect(),
            is_reminding: feed.is_reminding,
        }
    }
}
