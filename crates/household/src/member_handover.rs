//! Gives a member who came back everything that was theirs.

use mentalibra_core::{
    device_log::HouseholdAccess, household::MemberId,
    household_document_mapper::HouseholdDocumentMapper, member_replacement::MemberReplacement,
    member_succession::MemberHandoverStep,
    member_succession_document_mapper::MemberSuccessionDocumentMapper,
};
use mentalibra_store::keys::KeyedArea;

use crate::{member_succession_rules::MemberSuccessionRules, session::OpenHousehold};

/// Every device does this on its own and comes to the same result.
#[derive(Debug)]
pub struct MemberHandover;

impl MemberHandover {
    /// Notes that the former member is `member_id` today and hands everything
    /// over. The areas to save, the family area first. `None` if the former one
    /// still has a device, or the other one has none.
    pub fn merge(
        mut open: OpenHousehold,
        access: &HouseholdAccess,
        former: MemberId,
        member_id: MemberId,
    ) -> Option<Vec<KeyedArea>> {
        let household = HouseholdDocumentMapper::read_household(&open.documents);
        let succession = MemberSuccessionRules::check_merge(&household, access, former, member_id)?;
        let family_id = open.keyring.family_key.area_id;
        for area in &mut open.documents {
            if area.area_id == family_id {
                *area = MemberSuccessionDocumentMapper::write(area.clone(), &succession);
            }
        }
        Self::run(open, access)
    }

    /// Hands over what still names a former member: a device that was offline
    /// may have gone on assigning tasks to them, and an area that was closed
    /// could not be changed before. The areas that changed, or `None` if there
    /// are none. So two devices do not go on calling each other.
    pub fn run(open: OpenHousehold, access: &HouseholdAccess) -> Option<Vec<KeyedArea>> {
        let family_id = open.keyring.family_key.area_id;
        let mut documents = open.documents.iter();
        let family = documents.find(|area| area.area_id == family_id)?;
        let steps = MemberSuccessionRules::find_valid(
            &MemberSuccessionDocumentMapper::list(family),
            &HouseholdDocumentMapper::read_household(&open.documents),
            access,
        );
        if steps.is_empty() {
            return None;
        }
        let mut keys = open.area_keys;
        let areas = open.documents.into_iter().filter_map(|document| {
            let position = keys
                .iter()
                .position(|key| key.area_id == document.area_id)?;
            let key = keys.swap_remove(position);
            hand_over(KeyedArea { document, key }, &steps)
        });
        let mut changed: Vec<_> = areas.collect();
        changed.sort_by_key(|area| area.key.area_id != family_id);
        (!changed.is_empty()).then_some(changed)
    }
}

/// `None` if the area names none of the former members.
fn hand_over(mut area: KeyedArea, steps: &[MemberHandoverStep]) -> Option<KeyedArea> {
    let before = area.document.document.get_heads();
    for step in steps {
        // Their private area is lost. Otherwise they would have two.
        let document = HouseholdDocumentMapper::remove_areas(area.document, step.former_member_id);
        area.document = MemberReplacement::replace(document, step.former_member_id, &step.member);
    }
    (area.document.document.get_heads() != before).then_some(area)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use mentalibra_core::{
        feed::Feed,
        feed_document_mapper::FeedDocumentMapper,
        household::{AreaDocument, AreaId, FeedId, Member, TaskId, Timestamp},
        log_identifiers::LogIdentifiers,
        task::Task,
        task_document_mapper::TaskDocumentMapper,
        visibility::Visibility,
    };
    use mentalibra_sync::sync_peer_provider::test_data::loopback_peers;

    use super::*;
    use crate::{
        household_invitation_rules::HouseholdInvitationPurpose,
        setup_interactors::test_data::PIN,
        sync_interactors::test_data::{TestHome, robin},
        sync_queue::SyncTrigger,
    };

    fn person(home: &TestHome) -> MemberId {
        LogIdentifiers::member_id(
            &home
                .session
                .read_locked_keyring()
                .device_secrets
                .public_keys()
                .endpoint,
        )
    }

    fn background_id(home: &TestHome) -> AreaId {
        let keyring = home.session.read_locked_keyring();
        keyring.background.unwrap().area_key.area_id
    }

    /// A private one about this person.
    fn feed(person: MemberId) -> Feed {
        Feed {
            feed_id: FeedId::from_bytes([5; 16]),
            visibility: Visibility::Private,
            name: "Sports club".into(),
            url: "https://example.org/club.ics".into(),
            person_ids: BTreeSet::from([person]),
            is_reminding: false,
            was_empty: false,
            loaded_version: None,
        }
    }

    fn write_task(area: &mut KeyedArea, number: u8, assignee: MemberId) {
        let task = Task {
            task_id: TaskId::from_bytes([number; 16]),
            title: "Call the doctor".into(),
            responsibility_id: None,
            assignee: Some(assignee),
            assignment_id: None,
            substitute: None,
            offers: Vec::new(),
            notes: String::new(),
            person_ids: BTreeSet::from([assignee]),
            due: None,
            open_number: None,
            last_date: None,
            completions: Vec::new(),
            question: None,
            next_steps: Vec::new(),
            origin: None,
            gift_for: None,
            created_at: Timestamp { unix_millis: 1 },
            trashed_at: None,
        };
        area.document = TaskDocumentMapper::write(area.document.clone(), &task);
    }

    fn assign(home: &TestHome, number: u8, assignee: MemberId) {
        let mut family = home.open_areas().0;
        write_task(&mut family, number, assignee);
        home.changes().commit(family).unwrap();
    }

    fn assignees(area: &AreaDocument) -> Vec<MemberId> {
        let tasks = TaskDocumentMapper::list(area, Visibility::Shared).into_iter();
        tasks.filter_map(|entry| entry.task.assignee).collect()
    }

    fn family_assignees(home: &TestHome) -> Vec<MemberId> {
        assignees(&home.open_areas().0.document)
    }

    fn members(home: &TestHome) -> Vec<Member> {
        let documents = home.session.read_open_household().documents;
        HouseholdDocumentMapper::read_household(&documents).members
    }

    /// The same areas always yield the same heads.
    fn run(home: &TestHome) -> Option<Vec<KeyedArea>> {
        let access = home.session.read_known_devices().access;
        MemberHandover::run(home.session.read_open_household(), &access)
    }

    fn merge(home: &TestHome, former: MemberId, member_id: MemberId) -> bool {
        let access = home.session.read_known_devices().access;
        let changes = home.changes();
        let merged = changes
            .save_and_commit_all(|open| MemberHandover::merge(open, &access, former, member_id));
        merged.unwrap()
    }

    /// Robin lost the first phone and has a new one.
    #[test]
    fn a_device_that_was_offline_follows_and_nobody_goes_on_calling() {
        let mut peers = loopback_peers(4).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let laptop = phone.invite(peers.next().unwrap(), HouseholdInvitationPurpose::OwnDevice);
        let lost = phone.invite(peers.next().unwrap(), robin());
        let former = person(&lost);
        for home in [&phone, &laptop] {
            home.sync.start_answering();
        }
        phone.sync_until(|| members(&laptop).len() == 2);
        phone.remove(lost.device_id());
        let back = phone.invite(peers.next().unwrap(), robin());
        let new = person(&back);

        assign(&phone, 1, former);
        // The laptop hears of nothing until later.
        assign(&laptop, 2, former);
        let mut private = laptop.open_areas().1;
        write_task(&mut private, 3, former);
        laptop.changes().commit(private).unwrap();

        assert!(merge(&phone, former, new));
        assert_eq!(family_assignees(&phone), [new]);
        assert!(run(&phone).is_none(), "nothing left");

        let both = [new, new];
        // The laptop answers in the background: first it saves what it
        // received, then it hands over.
        phone.sync_until(|| {
            [&phone, &laptop].map(family_assignees) == [both, both] && run(&laptop).is_none()
        });
        let private = laptop.open_areas().1.document;
        assert_eq!(assignees(&private), [new], "also in the private area");
        for home in [&phone, &laptop] {
            assert!(run(home).is_none());
            let members = members(home);
            assert_eq!(members.len(), 2);
            assert!(!members.iter().any(|one| one.member_id == former));
        }
    }

    /// The private area was closed when the news arrived.
    #[test]
    fn a_private_area_follows_once_it_is_open() {
        let mut peers = loopback_peers(3).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let lost = phone.invite(peers.next().unwrap(), robin());
        let former = person(&lost);
        let mut private = phone.open_areas().1;
        write_task(&mut private, 3, former);
        phone.changes().commit(private).unwrap();
        phone.remove(lost.device_id());
        let back = phone.invite(peers.next().unwrap(), robin());
        let new = person(&back);

        let mut background = phone.open_area(background_id(&phone));
        background.document = FeedDocumentMapper::write(background.document, &feed(former));
        phone.changes().commit(background).unwrap();
        let open = phone.session.read_open_household();
        let access = phone.session.read_known_devices().access;
        let changed = MemberHandover::merge(open, &access, former, new).unwrap();
        let area_ids: Vec<_> = changed.iter().map(|area| area.key.area_id).collect();
        let (family, private) = phone.open_areas();
        assert_eq!(area_ids.len(), 3);
        assert_eq!(area_ids[0], family.key.area_id);
        assert!(area_ids.contains(&private.key.area_id));

        phone.session.forget_private_area();
        assert!(merge(&phone, former, new));
        phone
            .device
            .private_interactors(&phone.session)
            .open_private_area(PIN)
            .unwrap();
        assert_eq!(assignees(&phone.open_areas().1.document), [former]);
        // That one needs no PIN.
        let background = phone.open_area(background_id(&phone)).document;
        let feeds = FeedDocumentMapper::list(&background, Visibility::Private);
        assert_eq!(feeds, [feed(new)]);
        phone.sync.sync_changes(SyncTrigger::Scheduled);
        assert_eq!(assignees(&phone.open_areas().1.document), [new]);
    }

    /// Two people agree on it at the same time, or one of them is mistaken.
    #[test]
    fn devices_that_merged_at_the_same_time_agree_in_the_end() {
        let mut peers = loopback_peers(4).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let laptop = phone.invite(peers.next().unwrap(), HouseholdInvitationPurpose::OwnDevice);
        let lost = phone.invite(peers.next().unwrap(), robin());
        let former = person(&lost);
        assign(&phone, 1, former);
        phone.remove(lost.device_id());
        let back = phone.invite(peers.next().unwrap(), robin());
        for home in [&phone, &laptop] {
            home.sync.start_answering();
        }
        phone.sync_until(|| members(&laptop).len() == 3 && family_assignees(&laptop) == [former]);
        assert!(merge(&phone, former, person(&back)));
        assert!(merge(&laptop, former, person(&phone)));
        phone.sync_until(|| {
            family_assignees(&phone) == family_assignees(&laptop)
                && members(&phone) == members(&laptop)
                && members(&phone).len() == 2
                && run(&phone).is_none()
                && run(&laptop).is_none()
        });
        assert_ne!(family_assignees(&phone), [former]);
    }

    #[test]
    fn nobody_who_has_a_device_is_merged() {
        let mut peers = loopback_peers(2).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let robin = phone.invite(peers.next().unwrap(), robin());
        assign(&phone, 1, person(&robin));
        assert!(!merge(&phone, person(&robin), person(&phone)));

        // A changed app writes it anyway.
        let succession = mentalibra_core::member_succession::MemberSuccession {
            former_member_id: person(&robin),
            member_id: person(&phone),
        };
        let mut family = phone.open_areas().0;
        family.document = MemberSuccessionDocumentMapper::write(family.document, &succession);
        phone.changes().commit(family).unwrap();
        phone.sync.sync_changes(SyncTrigger::Scheduled);
        assert_eq!(family_assignees(&phone), [person(&robin)]);
        assert_eq!(members(&phone).len(), 2);
    }
}
