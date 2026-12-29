//! What only the own devices know about asking again.

use mentalibra_core::{
    follow_up::{FollowUpKind, PrivateFollowUps, ReliefAgreement, TaskPause},
    follow_up_document_mapper::FollowUpDocumentMapper,
    follow_ups::FollowUps,
    household::AreaDocument,
    local_time::LocalTime,
    membership::Membership,
    task_document_mapper::TaskDocumentMapper,
    task_draft::{AssignmentScope, TaskAssignment},
    task_occurrences::TaskOccurrences,
    task_offer_factory::TaskOfferFactory,
    task_offer_rules::TaskOfferRules,
    task_update::TaskUpdate,
    visibility::Visibility,
};
use mentalibra_store::{
    background_key_deriver::BackgroundKeyDeriver, keys::KeyedArea, save_error::SaveError,
};

use crate::{
    area_changes::AreaChanges, area_selection::AreaSelection, household_tasks::HouseholdTasks,
    session::OpenHousehold,
};

/// Keeps pauses and agreements in the background area: it is open without the
/// app PIN, and nobody else can read or write it. Without that area nothing of
/// this is available.
#[derive(Debug, Clone)]
pub struct HouseholdFollowUps {
    area_changes: AreaChanges,
}

impl HouseholdFollowUps {
    pub const fn new(area_changes: AreaChanges) -> Self {
        Self { area_changes }
    }

    /// `None` without a background area.
    pub fn list_from(open: &OpenHousehold) -> Option<PrivateFollowUps> {
        let area_id = open.keyring.background.as_ref()?.area_key.area_id;
        let area = open.documents.iter().find(|area| area.area_id == area_id)?;
        Some(FollowUpDocumentMapper::list(area))
    }

    /// Returns whether the area was there to keep it.
    pub fn save_pause(&self, pause: &TaskPause) -> Result<bool, SaveError> {
        self.change(|area| FollowUpDocumentMapper::write_pause(area, pause))
    }

    /// Returns whether the area was there to keep it.
    pub fn save_agreement(&self, agreement: &ReliefAgreement) -> Result<bool, SaveError> {
        self.change(|area| FollowUpDocumentMapper::write_agreement(area, agreement))
    }

    /// Asks whoever I agreed on about every task that has waited long enough,
    /// once for each occurrence. Returns whether anybody is asked now.
    ///
    /// Everything is read again while nothing else can be saved. So whoever
    /// put it off or called off the agreement just before is heard.
    pub fn offer_relief(
        &self,
        membership: &Membership,
        local_time: &LocalTime,
    ) -> Result<bool, SaveError> {
        self.area_changes.save_and_commit(|open| {
            let key = open.keyring.background.as_ref()?.area_key.clone();
            let private = Self::list_from(&open)?;
            let areas = AreaSelection::list(open);
            let tasks = HouseholdTasks::list_from(&areas, &membership.member_ids);
            let occurrences = TaskOccurrences::list(tasks, local_time);
            let mut family = AreaSelection::choose(areas, Visibility::Shared)?;
            let mut is_anybody_asked = false;
            for step in FollowUps::list(&occurrences, membership, &private, local_time) {
                let mut occurrences = occurrences.iter();
                let is_same = |task_id| task_id == step.task_id;
                let occurrence = occurrences.find(|it| is_same(it.entry.task.task_id));
                let (FollowUpKind::AskRelief(to), Some(occurrence)) = (step.kind, occurrence)
                else {
                    continue;
                };
                let task = &occurrence.entry.task;
                let offer_id =
                    BackgroundKeyDeriver::derive_relief_offer_id(&key, task.task_id, step.number);
                if step.at > local_time.now
                    || TaskDocumentMapper::knows_offer(&family.document, task, offer_id)
                {
                    continue;
                }
                let assignment = TaskAssignment {
                    number: step.number,
                    assignee: Some(to),
                    scope: AssignmentScope::OnlyThisTime,
                    note: String::new(),
                    is_urgent: false,
                };
                let decided = TaskOfferRules::decide(occurrence, &assignment, membership);
                let offer = decided.and_then(|decided| {
                    let (me, now) = (membership.me, local_time.now);
                    TaskOfferFactory::create(occurrence, &assignment, decided, me, offer_id, now)
                });
                if let Some(offer) = offer {
                    let task = TaskUpdate::offer(task.clone(), offer);
                    family.document = TaskDocumentMapper::write(family.document, &task);
                    is_anybody_asked = true;
                }
            }
            is_anybody_asked.then_some(family)
        })
    }

    fn change(&self, change: impl FnOnce(AreaDocument) -> AreaDocument) -> Result<bool, SaveError> {
        self.area_changes.save_and_commit(|open| {
            let area_id = open.keyring.background.as_ref()?.area_key.area_id;
            let KeyedArea { document, key } = open.into_area(area_id)?;
            Some(KeyedArea {
                document: change(document),
                key,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use jiff::{ToSpan, civil::Time};
    use mentalibra_core::{
        household::{MemberId, OfferId},
        responsibility::Refusal,
        task::DueTime,
        time_zone_conversion::TimeZoneConversion,
    };
    use mentalibra_store::{
        household_file_provider::HouseholdFileProvider, reminder_store::ReminderStore,
    };
    use mentalibra_sync::sync_peer_provider::test_data::loopback_peers;

    use super::*;
    use crate::{
        clock_provider::ClockProvider,
        dialog::{
            AgreeOnReliefOutcome, DueInput, HandOverInput, OccurrenceKey, PartOwnerInput,
            PostponeTaskOutcome, ReliefInput, ReliefSummary, ResponsibilityFilter,
            ResponsibilityInput, ShowResponsibilityOutcome, TaskInput, TaskOfferKey, TaskRow,
            TodaySummary,
        },
        household_invitation_rules::HouseholdInvitationPurpose,
        household_persons::HouseholdPersons,
        household_tasks::ChangeTaskOutcome,
        reminder_interactors::{ReminderInteractors, test_data::FakeSystem},
        responsibility_interactors::ResponsibilityInteractors,
        session::Session,
        sync_interactors::test_data::{TestHome, robin},
        task_interactors::TaskInteractors,
        today_interactors::TodayInteractors,
    };
    use mentalibra_core::responsibility::OwnerPart;

    fn find_membership(home: &TestHome) -> Membership {
        HouseholdPersons::new(home.session.clone(), home.changes()).find_membership()
    }

    fn open_tasks(home: &TestHome) -> TaskInteractors {
        let session = home.session.clone();
        let (queue, notices) = (home.queue.clone(), home.notices.clone());
        TaskInteractors::new(home.device.folder.path(), session, queue, notices)
    }

    fn open_responsibilities(home: &TestHome) -> ResponsibilityInteractors {
        let session = home.session.clone();
        let (queue, notices) = (home.queue.clone(), home.notices.clone());
        ResponsibilityInteractors::new(home.device.folder.path(), session, queue, notices)
    }

    fn show_today(home: &TestHome) -> TodaySummary {
        let session = home.session.clone();
        let (queue, notices) = (home.queue.clone(), home.notices.clone());
        TodayInteractors::new(home.device.folder.path(), session, queue, notices).show_today()
    }

    /// What the regular run in the background does.
    fn ask(home: &TestHome) -> bool {
        let folder = home.device.folder.path();
        let files = HouseholdFileProvider::new(folder);
        let system = FakeSystem::new();
        let reminders = ReminderInteractors::new(
            folder,
            home.session.clone(),
            home.queue.clone(),
            home.notices.clone(),
            ReminderStore::new(files, home.device.keystore.clone()),
            system.clone(),
            system,
        );
        reminders.ask_for_relief()
    }

    /// Adds something that Alex takes care of. Returns its identifier.
    fn add_responsibility(home: &TestHome) -> String {
        let me = PartOwnerInput::Member(find_membership(home).me.to_string());
        let page = open_responsibilities(home);
        page.create_responsibility(ResponsibilityInput {
            title: "Shoes".into(),
            person_ids: Vec::new(),
            remembering: me.clone(),
            doing: me,
            knowledge: String::new(),
            follow_up_days: 3,
        })
        .unwrap();
        let shown = page.show_responsibilities(ResponsibilityFilter::Active);
        shown.groups[0].rows[0].responsibility_id.clone()
    }

    /// Adds a task that was due so many days ago.
    fn add_task(home: &TestHome, responsibility_id: &str, title: &str, days: i64) {
        let today = ClockProvider::read_local_time().today;
        let input = TaskInput {
            question: None,
            next_steps: Vec::new(),
            title: title.into(),
            notes: String::new(),
            visibility: Visibility::Shared,
            assignee: None,
            responsibility_id: Some(responsibility_id.into()),
            person_ids: Vec::new(),
            due: Some(DueInput {
                date: today.checked_sub(days.days()).unwrap(),
                time: None,
                rhythm: None,
            }),
        };
        open_tasks(home).create_task(input).unwrap();
    }

    fn agree(home: &TestHome, id: &str, member_id: Option<MemberId>) -> AgreeOnReliefOutcome {
        let input = ReliefInput {
            responsibility_id: id.into(),
            member_id: member_id.map(|member_id| member_id.to_string()),
        };
        open_responsibilities(home).agree_on_relief(&input).unwrap()
    }

    fn find_relief(home: &TestHome, id: &str) -> Option<ReliefSummary> {
        match open_responsibilities(home).show_responsibility(id) {
            ShowResponsibilityOutcome::Found(details) => details.relief,
            ShowResponsibilityOutcome::Missing => panic!("it is there"),
        }
    }

    fn key(row: &TaskRow) -> OccurrenceKey {
        OccurrenceKey {
            task_id: row.task_id.clone(),
            number: row.number,
            is_private: false,
        }
    }

    fn titles(rows: &[TaskRow]) -> Vec<&str> {
        rows.iter().map(|row| row.title.as_str()).collect()
    }

    /// What everybody can see.
    fn read_family(home: &TestHome) -> Vec<automerge::ChangeHash> {
        home.open_areas().0.document.document.get_heads()
    }

    #[test]
    fn nobody_is_asked_or_hears_anything_without_an_agreement() {
        let mut peers = loopback_peers(2).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let robins = phone.invite(peers.next().unwrap(), robin());
        let robin_id = find_membership(&robins).me;
        let id = add_responsibility(&phone);
        add_task(&phone, &id, "Boots", 100);
        add_task(&phone, &id, "Socks", 4);
        let before = read_family(&phone);
        assert!(!ask(&phone));
        let today = show_today(&phone);
        assert_eq!(titles(&today.follow_ups), ["Boots"]);
        assert_eq!(titles(&today.still_open), ["Socks"]);

        // Something only the own devices see.
        assert_eq!(
            agree(&phone, &id, Some(robin_id)),
            AgreeOnReliefOutcome::Saved
        );
        assert_eq!(agree(&phone, &id, None), AgreeOnReliefOutcome::Saved);
        assert!(!ask(&phone));
        let postponed = open_tasks(&phone).postpone_task(&key(&today.follow_ups[0]));
        assert_eq!(postponed.unwrap(), PostponeTaskOutcome::Saved);
        assert_eq!(show_today(&phone).follow_ups, []);
        assert_eq!(read_family(&phone), before);

        // A hostile device writes an agreement where it can.
        let open = phone.session.read_open_household();
        let owners = {
            let areas = AreaSelection::list(open);
            HouseholdTasks::list_from(&areas, &[find_membership(&phone).me].into())
                .remove(0)
                .responsibility
                .unwrap()
        };
        add_task(&phone, &id, "Hat", 100);
        let mut family = phone.open_areas().0;
        family.document = FollowUpDocumentMapper::write_agreement(
            family.document,
            &ReliefAgreement {
                responsibility_id: owners.responsibility_id,
                doing_id: owners.owners.doing_id,
                relief_member_id: Some(robin_id),
            },
        );
        phone.changes().commit(family).unwrap();
        assert!(!ask(&phone));
    }

    #[test]
    fn own_devices_ask_once_and_respect_what_was_put_off() {
        let mut peers = loopback_peers(3).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let robins = phone.invite(peers.next().unwrap(), robin());
        let laptop = phone.invite(peers.next().unwrap(), HouseholdInvitationPurpose::OwnDevice);
        for home in [&phone, &robins, &laptop] {
            home.sync.start_answering();
        }
        let robin_id = find_membership(&robins).me;
        let id = add_responsibility(&phone);
        assert_eq!(
            agree(&phone, &id, Some(robin_id)),
            AgreeOnReliefOutcome::Saved
        );
        let relief = find_relief(&phone, &id).unwrap();
        assert_eq!(relief.member_id, Some(robin_id.to_string()));
        assert_eq!(relief.choices.len(), 1);
        assert_eq!(relief.choices[0].name, "Robin");
        // Only four days ago, so it is still too early.
        add_task(&phone, &id, "Laces", 4);
        assert!(!ask(&phone));

        add_task(&phone, &id, "Boots", 10);
        add_task(&phone, &id, "Socks", 10);
        phone.sync_until(|| show_today(&laptop).follow_ups.len() == 2);
        phone.sync_until(|| find_relief(&laptop, &id).unwrap().member_id.is_some());
        let rows = show_today(&phone).follow_ups;
        let socks = rows.iter().find(|row| row.title == "Socks").unwrap();
        open_tasks(&phone).postpone_task(&key(socks)).unwrap();
        phone.sync_until(|| titles(&show_today(&laptop).follow_ups) == ["Boots"]);

        // Both at the same time, the laptop without the app PIN.
        let mut app = laptop.device.launch_app(&laptop.session);
        app.start();
        assert!(!laptop.session.is_open());
        assert!(ask(&laptop) && ask(&phone));
        app.unlock_app(crate::setup_interactors::test_data::PIN)
            .unwrap();
        phone.sync_until(|| show_today(&robins).task_offers.len() == 1);
        phone.sync_until(|| laptop.synced.try_recv().is_ok());
        let asked = show_today(&robins).task_offers.remove(0);
        assert_eq!(asked.title, "Boots");
        // Nothing tells that nobody typed it.
        let offer = asked.offer.clone().unwrap();
        assert_eq!((offer.note.as_str(), offer.is_urgent), ("", false));
        assert_eq!(show_today(&phone).follow_ups, []);

        // Taken back means for good, on every device and however often they look.
        let key = TaskOfferKey {
            key: key(&asked),
            offer_id: offer.offer_id,
        };
        let pauses = || {
            let open = phone.session.read_open_household();
            HouseholdFollowUps::list_from(&open).unwrap().pauses.len()
        };
        let before = pauses();
        // A page that is out of date changes nothing.
        let outdated = TaskOfferKey {
            offer_id: OfferId::from_bytes([1; 16]).to_string(),
            ..key.clone()
        };
        let missing = open_tasks(&phone).withdraw_task_offer(&outdated).unwrap();
        assert_eq!(missing, ChangeTaskOutcome::Missing);
        assert_eq!(pauses(), before);
        let withdrawn = open_tasks(&phone).withdraw_task_offer(&key).unwrap();
        assert_eq!(withdrawn, ChangeTaskOutcome::Saved);
        assert_eq!(pauses(), before + 1);
        assert_eq!(show_today(&phone).follow_ups, [], "it counts anew");
        phone.sync_until(|| show_today(&robins).task_offers.is_empty());
        for _ in 0..20 {
            assert!(!ask(&phone) && !ask(&laptop));
        }
    }

    #[test]
    fn nobody_is_asked_before_it_is_up() {
        let mut peers = loopback_peers(2).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let robins = phone.invite(peers.next().unwrap(), robin());
        let membership = find_membership(&phone);
        let id = add_responsibility(&phone);
        agree(&phone, &id, Some(find_membership(&robins).me));
        // Three times three days later, at five.
        add_task(&phone, &id, "Boots", 0);
        let mut later = ClockProvider::read_local_time();
        later.today = later.today.checked_add(9.days()).unwrap();
        let at_five = DueTime {
            time: Time::constant(17, 0, 0, 0),
            time_zone: later.time_zone.clone(),
        };
        let up = TimeZoneConversion::to_timestamp(later.today, &at_five).unwrap();
        let follow_ups = HouseholdFollowUps::new(phone.changes());
        later.now.unix_millis = up.unix_millis - 1;
        assert!(!follow_ups.offer_relief(&membership, &later).unwrap());
        later.now = up;
        assert!(follow_ups.offer_relief(&membership, &later).unwrap());
    }

    #[test]
    fn it_is_not_asked_again_after_a_refusal_or_for_somebody_who_left() {
        let mut peers = loopback_peers(2).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let robins = phone.invite(peers.next().unwrap(), robin());
        let membership = find_membership(&phone);
        let robin_id = find_membership(&robins).me;
        let id = add_responsibility(&phone);
        agree(&phone, &id, Some(robin_id));
        add_task(&phone, &id, "Boots", 10);
        assert!(ask(&phone));
        let follow_ups = HouseholdFollowUps::new(phone.changes());
        // Refused long ago, and all the time has passed since.
        let mut later = ClockProvider::read_local_time();
        phone
            .changes()
            .save_and_commit(|open| {
                let areas = AreaSelection::list(open);
                let mut family = AreaSelection::choose(areas, Visibility::Shared)?;
                let entry = TaskDocumentMapper::list(&family.document, Visibility::Shared);
                let task = entry.into_iter().next()?.task;
                let offer_id = task.offers[0].offer_id;
                let refusal = Refusal {
                    at: later.now,
                    note: String::new(),
                };
                let task = TaskUpdate::decline(task, offer_id, &refusal);
                family.document = TaskDocumentMapper::write(family.document, &task);
                Some(family)
            })
            .unwrap();
        later.today = later.today.checked_add(30.days()).unwrap();
        later.now.unix_millis += 30 * 24 * 60 * 60_000;
        assert!(!follow_ups.offer_relief(&membership, &later).unwrap());
        // The next one goes out, but not to somebody who is not there.
        add_task(&phone, &id, "Hat", 10);
        phone.remove(robins.device_id());
        assert!(!ask(&phone));
        assert!(follow_ups.offer_relief(&membership, &later).unwrap());
    }

    #[test]
    fn whoever_hands_it_over_has_agreed_on_nothing_any_more() {
        let mut peers = loopback_peers(2).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let robins = phone.invite(peers.next().unwrap(), robin());
        let robin_id = find_membership(&robins).me;
        let id = add_responsibility(&phone);
        agree(&phone, &id, Some(robin_id));
        add_task(&phone, &id, "Boots", 10);
        let give = |to| {
            let input = HandOverInput {
                responsibility_id: id.clone(),
                parts: vec![OwnerPart::Doing],
                to,
                note: String::new(),
            };
            open_responsibilities(&phone)
                .hand_over_responsibility(input)
                .unwrap();
        };
        give(PartOwnerInput::Nobody);
        assert_eq!(find_relief(&phone, &id), None);
        assert_eq!(
            agree(&phone, &id, Some(robin_id)),
            AgreeOnReliefOutcome::NotAllowed
        );
        let me = find_membership(&phone).me;
        give(PartOwnerInput::Member(me.to_string()));
        assert_eq!(find_relief(&phone, &id).unwrap().member_id, None);
        assert!(!ask(&phone));
        for wrong in ["nobody", &me.to_string()] {
            let input = ReliefInput {
                responsibility_id: id.clone(),
                member_id: Some(wrong.into()),
            };
            let outcome = open_responsibilities(&phone).agree_on_relief(&input);
            assert_eq!(outcome.unwrap(), AgreeOnReliefOutcome::NotAllowed);
        }
        assert_eq!(
            agree(&phone, "unknown", None),
            AgreeOnReliefOutcome::NotAllowed
        );
    }

    #[test]
    fn a_device_that_was_removed_asks_nobody() {
        let mut peers = loopback_peers(2).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let robins = phone.invite(peers.next().unwrap(), robin());
        let robin_id = find_membership(&robins).me;
        let id = add_responsibility(&phone);
        agree(&phone, &id, Some(robin_id));
        add_task(&phone, &id, "Boots", 10);
        robins.remove(phone.device_id());
        phone.hear_from(&robins);
        assert!(!ask(&phone));
        assert_eq!(show_today(&phone).task_offers, []);
    }

    /// Without the area nothing can be kept, and that is said.
    #[test]
    fn without_a_background_area_only_the_first_steps_are_left() {
        let mut peers = loopback_peers(2).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        let robins = phone.invite(peers.next().unwrap(), robin());
        let robin_id = find_membership(&robins).me;
        let id = add_responsibility(&phone);
        agree(&phone, &id, Some(robin_id));
        add_task(&phone, &id, "Boots", 10);
        let mut keyring = phone.session.read_locked_keyring();
        keyring.background = None;
        phone.session.replace_keyring(keyring);
        let today = show_today(&phone);
        assert_eq!(titles(&today.follow_ups), ["Boots"]);
        assert!(!ask(&phone));
        assert_eq!(find_relief(&phone, &id), None);
        assert_eq!(agree(&phone, &id, None), AgreeOnReliefOutcome::NotAvailable);
        let tasks = open_tasks(&phone);
        let mut row = key(&today.follow_ups[0]);
        let outcome = tasks.postpone_task(&row).unwrap();
        assert_eq!(outcome, PostponeTaskOutcome::NotAvailable);
        row.number = 2;
        let outcome = tasks.postpone_task(&row).unwrap();
        assert_eq!(outcome, PostponeTaskOutcome::Missing);
        assert!(!ask(&TestHome {
            session: Session::default(),
            ..phone
        }));
    }
}
