//! The calendars that the household subscribed to.

use std::collections::BTreeSet;

use mentalibra_core::{
    event::EventSource,
    event_document_mapper::EventDocumentMapper,
    feed::{Feed, PrivateFeed},
    feed_document_mapper::FeedDocumentMapper,
    household::{AreaDocument, AreaId, FeedId, Timestamp},
    job_document_mapper::JobDocumentMapper,
    job_factory::JobFactory,
    visibility::Visibility,
};
use mentalibra_store::{keys::KeyedArea, save_error::SaveError};

use crate::{
    area_changes::AreaChanges,
    session::{OpenHousehold, Session},
};

/// Keeps the feeds together with what belongs to them: the job that loads
/// each one, and its events. Shared ones are in the family area, private ones
/// in the background area: their events are in the private area.
#[derive(Debug, Clone)]
pub struct HouseholdFeeds {
    session: Session,
    area_changes: AreaChanges,
}

impl HouseholdFeeds {
    pub const fn new(session: Session, area_changes: AreaChanges) -> Self {
        Self {
            session,
            area_changes,
        }
    }

    /// Also works while the app is locked. None without a household.
    pub fn list(&self) -> Vec<Feed> {
        let open = self.session.read_syncable_household();
        open.map(|open| Self::list_from(&open)).unwrap_or_default()
    }

    /// The private ones first, then the shared ones. Without a shared one that
    /// has the identifier of a private one: only a changed app of another
    /// member can do that, and nothing of the private one may follow it.
    pub fn list_from(open: &OpenHousehold) -> Vec<Feed> {
        let background = find_background(open);
        let private = background.map(|area| FeedDocumentMapper::list(area, Visibility::Private));
        let mut feeds = private.unwrap_or_default();
        let private_ids: BTreeSet<_> = feeds.iter().map(|feed| feed.feed_id).collect();
        let family = find_document(open, open.keyring.family_key.area_id);
        let shared = family.map(|area| FeedDocumentMapper::list(area, Visibility::Shared));
        let shared = shared.into_iter().flatten();
        feeds.extend(shared.filter(|feed| !private_ids.contains(&feed.feed_id)));
        feeds
    }

    /// The private ones with what the private area has of them. `None` while
    /// that is closed.
    pub fn list_private(open: &OpenHousehold) -> Option<Vec<PrivateFeed>> {
        let private = find_document(open, open.keyring.personal_key_wrapped.area_id)?;
        let feeds = FeedDocumentMapper::list(find_background(open)?, Visibility::Private);
        let feeds = feeds.into_iter().map(|feed| PrivateFeed {
            applied_versions: FeedDocumentMapper::list_applied_versions(private, feed.feed_id),
            feed,
        });
        Some(feeds.collect())
    }

    pub fn find(&self, feed_id: FeedId) -> Option<Feed> {
        let mut feeds = self.list().into_iter();
        feeds.find(|feed| feed.feed_id == feed_id)
    }

    /// Only the one in the same area as its job. Other members can write any
    /// identifier into the family area.
    pub fn find_in_area(&self, feed_id: FeedId, area_id: AreaId) -> Option<Feed> {
        let open = self.session.read_syncable_household()?;
        let mut visibilities = [Visibility::Private, Visibility::Shared].into_iter();
        let visibility =
            visibilities.find(|visibility| Self::find_area(&open, *visibility) == Some(area_id))?;
        FeedDocumentMapper::find(find_document(&open, area_id)?, feed_id, visibility)
    }

    /// Where feeds and their jobs are kept.
    pub fn find_area(open: &OpenHousehold, visibility: Visibility) -> Option<AreaId> {
        match visibility {
            Visibility::Shared => Some(open.keyring.family_key.area_id),
            Visibility::Private => Some(open.keyring.background.as_ref()?.area_key.area_id),
        }
    }

    /// Loads it at once, also after a change: the link or the persons may be
    /// other ones. Returns whether it is there now: somebody may have removed
    /// it in the meantime.
    pub fn save(&self, feed: &Feed, now: Timestamp) -> Result<bool, SaveError> {
        let is_there =
            |area: &_| FeedDocumentMapper::find(area, feed.feed_id, feed.visibility).is_some();
        self.area_changes.save_new(
            |open| {
                let KeyedArea { document, key } = choose_area(open, feed.visibility)?;
                let document = FeedDocumentMapper::write(document, feed);
                if !is_there(&document) {
                    return None;
                }
                let job = JobFactory::create_for_feed(feed.feed_id, now);
                let document = JobDocumentMapper::write(document, &job);
                Some(KeyedArea { document, key })
            },
            is_there,
        )
    }

    /// Whether the feed had no events at all. The others need not hurry to
    /// hear of it. Returns whether the feed still was as in `before`. If not,
    /// nothing is noted: what was loaded may be the wrong calendar.
    pub fn note_loaded(&self, before: &Feed, loaded: &Feed) -> Result<bool, SaveError> {
        let mut is_same = false;
        self.area_changes.save_quietly(|open| {
            let KeyedArea { document, key } = choose_area(open, before.visibility)?;
            let stored = FeedDocumentMapper::find(&document, before.feed_id, before.visibility);
            is_same = stored.as_ref() == Some(before);
            if !is_same || before == loaded {
                return None;
            }
            let document = FeedDocumentMapper::write(document, loaded);
            Some(vec![KeyedArea { document, key }])
        })?;
        Ok(is_same)
    }

    /// Lets private feeds be fetched as if for the first time, the next time
    /// that any own device looks for work. Not one that is different from what
    /// it is in `outdated` by now: it was changed or loaded in the meantime.
    pub fn request_again(&self, outdated: &[Feed], now: Timestamp) -> Result<(), SaveError> {
        if outdated.is_empty() {
            return Ok(());
        }
        self.area_changes.save_quietly(|open| {
            let KeyedArea { mut document, key } = open.into_background_area()?;
            let mut feeds = FeedDocumentMapper::list(&document, Visibility::Private);
            feeds.retain(|feed| outdated.contains(feed));
            for feed in feeds {
                let feed = Feed {
                    loaded_version: None,
                    ..feed
                };
                document = FeedDocumentMapper::write(document, &feed);
                let job_id = JobFactory::find_feed_job(feed.feed_id);
                document = JobDocumentMapper::write_restart(document, job_id, now);
            }
            Some(vec![KeyedArea { document, key }])
        })?;
        Ok(())
    }

    /// Removes the feed, its job and all of its events in the same area.
    /// `DroppedCalendars` removes what is elsewhere. Returns whether it was
    /// there.
    pub fn remove(
        &self,
        feed_id: FeedId,
        visibility: Visibility,
        now: Timestamp,
    ) -> Result<bool, SaveError> {
        self.area_changes.save_and_commit(|open| {
            let KeyedArea { document, key } = choose_area(open, visibility)?;
            FeedDocumentMapper::find(&document, feed_id, visibility)?;
            let events = EventDocumentMapper::list(&document, visibility);
            let document = FeedDocumentMapper::mark_removed(document, feed_id, now);
            let job_id = JobFactory::find_feed_job(feed_id);
            let document = JobDocumentMapper::remove(document, job_id);
            let source = EventSource::Feed(feed_id);
            let document = events
                .into_iter()
                .filter(|entry| entry.event.source == source)
                .fold(document, |document, entry| {
                    EventDocumentMapper::remove(document, entry.event.event_id)
                });
            Some(KeyedArea { document, key })
        })
    }
}

fn choose_area(open: OpenHousehold, visibility: Visibility) -> Option<KeyedArea> {
    match visibility {
        Visibility::Shared => Some(open.into_family_area()),
        Visibility::Private => open.into_background_area(),
    }
}

fn find_background(open: &OpenHousehold) -> Option<&AreaDocument> {
    find_document(open, HouseholdFeeds::find_area(open, Visibility::Private)?)
}

fn find_document(open: &OpenHousehold, area_id: AreaId) -> Option<&AreaDocument> {
    let mut documents = open.documents.iter();
    documents.find(|area| area.area_id == area_id)
}
