//! Founds a household that goes on with the content of a backup.

use mentalibra_core::{
    event_document_mapper::EventDocumentMapper,
    feed_document_mapper::FeedDocumentMapper,
    household::{Area, AreaDocument, Member, MemberId, Timestamp},
    household_document_mapper::HouseholdDocumentMapper,
    household_replacement::HouseholdReplacement,
    leftover_rules::LeftoverRules,
    log_identifiers::LogIdentifiers,
    member_replacement::MemberReplacement,
    member_succession::MemberSuccession,
    member_succession_document_mapper::MemberSuccessionDocumentMapper,
    visibility::Visibility,
};
use mentalibra_store::keys::{AreaKey, DeviceKeys, NewHouseholdKeys};

use crate::{
    pending_join_approval::ApprovedDevice, private_area::PrivateArea, session::KnownDevices,
    setup_interactors::found_device_log,
};

/// What the new household consists of. Nothing is saved yet.
#[derive(Debug)]
pub struct FoundedHousehold {
    pub keys: DeviceKeys,
    pub documents: Vec<AreaDocument>,
    pub known_devices: KnownDevices,
}

/// Gives the content of a former household new keys and a new list of
/// devices.
#[derive(Debug)]
pub struct RestoredHousehold;

impl RestoredHousehold {
    /// A device of the former household does not belong to the new one, even
    /// if somebody stole it. Everybody else is let in again.
    ///
    /// `private` is the private area of the former member, or nothing if it
    /// starts empty.
    ///
    /// `None` if the former member is not in the household.
    pub fn found(
        family: &AreaDocument,
        private: Option<&AreaDocument>,
        former: MemberId,
        device_name: &str,
        keys: NewHouseholdKeys,
        now: Timestamp,
    ) -> Option<FoundedHousehold> {
        let household = HouseholdDocumentMapper::read_household(std::slice::from_ref(family));
        let mut members = household.members.into_iter();
        let name = members.find(|member| member.member_id == former)?.name;
        let known_devices = found_device_log(device_name, &keys, now);
        let household_id = LogIdentifiers::household_id(known_devices.log.household_anchor);
        let member = Member {
            member_id: keys.ids.member_id,
            name,
        };
        let document = HouseholdReplacement::replace(family.clone(), household_id, now);
        let document = HouseholdDocumentMapper::remove_areas(document, former);
        let document = MemberReplacement::replace(document, former, &member);
        // Then their private part can still be fetched from a backup later.
        let succession = MemberSuccession {
            former_member_id: former,
            member_id: member.member_id,
        };
        let mut document = MemberSuccessionDocumentMapper::write(document, &succession);
        let family_key = AreaKey {
            area_id: document.area_id,
            ..keys.family_key
        };
        let mut personal_key = None;
        let private = private.map(|private| {
            let area = Area {
                area_id: private.area_id,
                member_id: member.member_id,
            };
            document = HouseholdDocumentMapper::write_area(document.clone(), &area);
            personal_key = Some(AreaKey {
                area_id: private.area_id,
                ..keys.personal_key
            });
            // The feeds are not in a backup.
            let private = remove_fetched_events(private.clone());
            MemberReplacement::replace(private, former, &member)
        });
        let founder = ApprovedDevice {
            member_id: member.member_id,
            device_id: keys.ids.device_id,
            device_secrets: keys.device_secrets,
            family_key,
            personal_key,
            documents: std::iter::once(document).chain(private).collect(),
            known_devices: known_devices.clone(),
        };
        let (keys, documents) = PrivateArea::complete(founder, now);
        Some(FoundedHousehold {
            keys,
            documents,
            known_devices,
        })
    }
}

/// What private feeds brought. It comes again once somebody subscribes to
/// them again.
pub(crate) fn remove_fetched_events(private: AreaDocument) -> AreaDocument {
    let visibility = Visibility::Private;
    let mut events = EventDocumentMapper::list(&private, visibility);
    events.retain(|entry| LeftoverRules::is_without_feed_in_backup(&entry.event, visibility));
    let private = events.into_iter().fold(private, |private, entry| {
        EventDocumentMapper::remove(private, entry.event.event_id)
    });
    let applied = FeedDocumentMapper::list_applied(&private).into_iter();
    applied.fold(private, FeedDocumentMapper::remove_applied_version)
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        event::{BusyReason, Event, EventSource, EventTime},
        event_draft::{EventEntry, EventVisibility},
        household::{EventId, FeedId},
    };
    use mentalibra_store::{backup::OpenedPrivate, secret_provider::SecretProvider};
    use mentalibra_sync::sync_peer_provider::test_data::loopback_peers;

    use super::*;
    use crate::{
        private_recovery::PrivateRecovery, restore_interactors::RecoverEntriesOutcome,
        sync_interactors::test_data::TestHome,
    };

    fn event(number: u8, source: EventSource) -> EventEntry {
        let day = jiff::civil::date(2027, 1, 5);
        EventEntry {
            event: Event {
                event_id: EventId::from_bytes([number; 16]),
                source,
                title: number.to_string(),
                place: None,
                time: EventTime::AllDay {
                    first_day: day,
                    last_day: day,
                },
                recurrence: None,
                excluded_days: [].into(),
                series: None,
                continues: None,
                person_ids: [].into(),
                busy_id: None,
                busy_reason: BusyReason::BusyOnly,
                created_at: Timestamp { unix_millis: 0 },
                trashed_at: None,
            },
            visibility: EventVisibility::Private,
        }
    }

    /// Nobody could delete them: the feed is in no backup.
    #[test]
    fn events_of_private_feeds_do_not_come_back() {
        let home = TestHome::founded(loopback_peers(1).remove(0));
        let (family, private) = home.open_areas();
        let feed_id = FeedId::from_bytes([5; 16]);
        let own = event(1, EventSource::Mentalibra);
        let private = [event(2, EventSource::Feed(feed_id)), own.clone()]
            .iter()
            .fold(private.document, EventDocumentMapper::write);
        let private = FeedDocumentMapper::write_applied_version(private, feed_id, "v1");
        let former = HouseholdDocumentMapper::find_private_owner(&private).unwrap();
        let founded = RestoredHousehold::found(
            &family.document,
            Some(&private),
            former,
            "Laptop",
            SecretProvider::draw_new_household_keys(),
            Timestamp { unix_millis: 0 },
        );
        let documents = founded.unwrap().documents;
        let mut documents = documents.iter();
        let restored = documents
            .find(|area| area.area_id == private.area_id)
            .unwrap();
        let events = EventDocumentMapper::list(restored, Visibility::Private);
        assert_eq!(events, std::slice::from_ref(&own));
        assert_eq!(FeedDocumentMapper::list_applied(restored), [].into());

        // Nor if somebody fetches private entries later.
        let part = OpenedPrivate {
            member_id: former,
            document: private,
        };
        let access = home.session.read_known_devices().access;
        let open = home.session.read_open_household();
        let (outcome, recovered) = PrivateRecovery::run(open, &access, &part);
        assert_eq!(outcome, RecoverEntriesOutcome::Recovered(1));
        let recovered = recovered.unwrap().document;
        let events = EventDocumentMapper::list(&recovered, Visibility::Private);
        assert_eq!(events, [own]);
        assert_eq!(FeedDocumentMapper::list_applied(&recovered), [].into());
    }
}
