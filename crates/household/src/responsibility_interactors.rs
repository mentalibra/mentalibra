//! What the page of the responsibilities can do.

use std::path::Path;

use mentalibra_core::{
    follow_up::ReliefAgreement,
    hand_over::{HandOver, HandOverStep},
    household::{MemberId, OfferId, ResponsibilityId},
    membership::Membership,
    offer_rules::OfferRules,
    relief_rules::ReliefRules,
    responsibility::{PartOwner, Refusal, Responsibility, ResponsibilityOffer},
    responsibility_draft::{ResponsibilityDraft, ResponsibilityEdit},
    responsibility_entries::ResponsibilityEntries,
    responsibility_factory::ResponsibilityFactory,
    responsibility_rules::ResponsibilityRules,
    responsibility_update::ResponsibilityUpdate,
    task_occurrences::TaskOccurrences,
};
use mentalibra_store::{
    area_store::AreaStore, household_file_provider::HouseholdFileProvider, save_error::SaveError,
    secret_provider::SecretProvider,
};

use crate::{
    area_changes::AreaChanges,
    clock_provider::ClockProvider,
    dialog::{
        AgreeOnReliefOutcome, CreateResponsibilityOutcome, HandOverInput, HandOverOutcome,
        OfferAnswerInput, ReliefInput, ResponsibilitiesSummary, ResponsibilityEditInput,
        ResponsibilityFilter, ResponsibilityInput, ResponsibilityOfferKey,
        ShowResponsibilityOutcome,
    },
    hand_over_mapping::shorten_note,
    household_follow_ups::HouseholdFollowUps,
    household_persons::HouseholdPersons,
    household_responsibilities::{ChangeResponsibilityOutcome, HouseholdResponsibilities},
    household_sizes::HouseholdSizes,
    household_tasks::HouseholdTasks,
    member_names::MemberNames,
    responsibility_overview::ResponsibilityOverview,
    session::Session,
    size_overview::SizeOverview,
    sync_notices::SyncNotices,
    sync_queue::SyncQueue,
};

/// Shows, creates, changes and hands over responsibilities.
#[derive(Debug)]
pub struct ResponsibilityInteractors {
    session: Session,
    follow_ups: HouseholdFollowUps,
    persons: HouseholdPersons,
    responsibilities: HouseholdResponsibilities,
    tasks: HouseholdTasks,
    sizes: HouseholdSizes,
}

impl ResponsibilityInteractors {
    /// Works on the household in `folder` that is open in `session`.
    pub fn new(
        folder: &Path,
        session: Session,
        sync_queue: SyncQueue,
        notices: SyncNotices,
    ) -> Self {
        let areas = AreaStore::new(HouseholdFileProvider::new(folder));
        let area_changes = AreaChanges::new(session.clone(), areas, sync_queue, notices);
        Self {
            persons: HouseholdPersons::new(session.clone(), area_changes.clone()),
            responsibilities: HouseholdResponsibilities::new(session.clone(), area_changes.clone()),
            follow_ups: HouseholdFollowUps::new(area_changes.clone()),
            sizes: HouseholdSizes::new(session.clone(), area_changes.clone()),
            tasks: HouseholdTasks::new(session.clone(), area_changes),
            session,
        }
    }

    /// # Panics
    /// If the household is locked.
    pub fn show_responsibilities(&self, filter: ResponsibilityFilter) -> ResponsibilitiesSummary {
        let local_time = ClockProvider::read_local_time();
        let membership = self.persons.find_membership();
        let persons = self.persons.list_names();
        let responsibilities = self.responsibilities.list(&membership.member_ids);
        let occurrences = TaskOccurrences::list(self.tasks.list(), &local_time);
        let names = MemberNames {
            persons: &persons,
            membership: &membership,
        };
        ResponsibilitiesSummary {
            filter,
            is_first: responsibilities.is_empty(),
            offers: ResponsibilityOverview::list_offers(
                responsibilities.clone(),
                &occurrences,
                names,
                &local_time,
            ),
            groups: ResponsibilityOverview::build(
                filter,
                responsibilities,
                &occurrences,
                names,
                &local_time,
            ),
            askable_ids: ResponsibilityOverview::list_askable(names),
            persons,
        }
    }

    /// # Panics
    /// If the household is locked.
    pub fn show_responsibility(&self, responsibility_id: &str) -> ShowResponsibilityOutcome {
        let local_time = ClockProvider::read_local_time();
        let membership = self.persons.find_membership();
        let responsibilities = self.responsibilities.list(&membership.member_ids);
        let found = ResponsibilityId::parse(responsibility_id)
            .and_then(|id| ResponsibilityEntries::find(responsibilities, id));
        let Some(responsibility) = found.filter(|one| one.trashed_at.is_none()) else {
            return ShowResponsibilityOutcome::Missing;
        };
        let names = MemberNames {
            persons: &self.persons.list_names(),
            membership: &membership,
        };
        let occurrences = TaskOccurrences::list(self.tasks.list(), &local_time);
        let private = HouseholdFollowUps::list_from(&self.session.read_open_household());
        let mut details = ResponsibilityOverview::describe(
            &responsibility,
            &occurrences,
            private.as_ref(),
            names,
            &local_time,
        );
        SizeOverview::name_latest(details.tasks.iter_mut(), &self.sizes.list());
        ShowResponsibilityOutcome::Found(Box::new(details))
    }

    /// Only I and Mentalibra get a part at once. Somebody else is asked.
    pub fn create_responsibility(
        &self,
        input: ResponsibilityInput,
    ) -> Result<CreateResponsibilityOutcome, SaveError> {
        let draft = ResponsibilityDraft::from(input);
        if let Err(problem) = ResponsibilityRules::check(&draft) {
            return Ok(CreateResponsibilityOutcome::Invalid(problem));
        }
        let created = ResponsibilityFactory::create(
            draft,
            &self.persons.find_membership(),
            SecretProvider::draw_responsibility_ids(),
            &ClockProvider::read_local_time(),
        );
        let Some(responsibility) = created else {
            return Ok(CreateResponsibilityOutcome::CannotAsk);
        };
        self.responsibilities.save(&responsibility)?;
        Ok(CreateResponsibilityOutcome::Saved)
    }

    /// Changes everything but who takes care of it.
    pub fn edit_responsibility(
        &self,
        input: ResponsibilityEditInput,
    ) -> Result<ChangeResponsibilityOutcome, SaveError> {
        let Some(responsibility_id) = ResponsibilityId::parse(&input.responsibility_id) else {
            return Ok(ChangeResponsibilityOutcome::Missing);
        };
        let edit = ResponsibilityEdit {
            responsibility_id,
            before: input.before.into(),
            after: input.after.into(),
        };
        if let Err(problem) = ResponsibilityRules::check(&edit.after) {
            return Ok(ChangeResponsibilityOutcome::Invalid(problem));
        }
        self.responsibilities.change(responsibility_id, |stored| {
            ResponsibilityUpdate::apply(stored, edit)
        })
    }

    /// Its tasks vanish with it and come back with it.
    pub fn delete_responsibility(
        &self,
        responsibility_id: &str,
    ) -> Result<ChangeResponsibilityOutcome, SaveError> {
        let local_time = ClockProvider::read_local_time();
        self.change(responsibility_id, |stored| {
            Some(ResponsibilityUpdate::trash(stored, &local_time))
        })
    }

    /// Brings a responsibility back from the trash.
    pub fn restore_responsibility(
        &self,
        responsibility_id: &str,
    ) -> Result<ChangeResponsibilityOutcome, SaveError> {
        self.change(responsibility_id, |stored| {
            Some(ResponsibilityUpdate::restore(stored))
        })
    }

    /// Gives parts to somebody, or asks whoever has a say first.
    pub fn hand_over_responsibility(
        &self,
        input: HandOverInput,
    ) -> Result<HandOverOutcome, SaveError> {
        let membership = self.persons.find_membership();
        let local_time = ClockProvider::read_local_time();
        let ids = SecretProvider::draw_offer_ids();
        let responsibility_id = input.responsibility_id.clone();
        let hand_over = HandOver::from(input);
        let mut handed_over = HandOverOutcome::NotAllowed;
        let outcome = self.change(&responsibility_id, |stored| {
            let step = OfferRules::decide(&stored, &hand_over, &membership)?;
            let HandOver { parts, to, note } = hand_over;
            Some(match step {
                HandOverStep::AtOnce => {
                    handed_over = HandOverOutcome::HandedOver;
                    ResponsibilityUpdate::hand_over(stored, &parts, to, ids)
                }
                HandOverStep::NeedsAnswer { from, to } => {
                    handed_over = HandOverOutcome::Offered;
                    let offer = ResponsibilityOffer {
                        offer_id: ids.offer_id,
                        assignment_id: stored.owners.assignment_id,
                        parts,
                        from,
                        to,
                        proposed_by: membership.me,
                        note,
                        offered_at: local_time.now,
                        declined: None,
                    };
                    ResponsibilityUpdate::offer(stored, offer)
                }
            })
        })?;
        Ok(match outcome {
            ChangeResponsibilityOutcome::Missing => HandOverOutcome::Missing,
            _ => handed_over,
        })
    }

    /// Answers the offer the page showed. Any other one stays as it is.
    pub fn answer_offer(
        &self,
        input: OfferAnswerInput,
    ) -> Result<ChangeResponsibilityOutcome, SaveError> {
        let refusal = Refusal {
            at: ClockProvider::read_local_time().now,
            note: shorten_note(input.note.trim()),
        };
        let ids = SecretProvider::draw_offer_ids();
        self.change_offer(&input.key, OfferRules::find_asked, |stored, offer| {
            if input.is_accepted {
                let to = PartOwner::Member(offer.to);
                ResponsibilityUpdate::hand_over(stored, &offer.parts, to, ids)
            } else {
                ResponsibilityUpdate::decline(stored, offer.offer_id, &refusal)
            }
        })
    }

    /// Takes back my own offer, or puts it away after somebody declined.
    pub fn withdraw_offer(
        &self,
        key: &ResponsibilityOfferKey,
    ) -> Result<ChangeResponsibilityOutcome, SaveError> {
        self.change_offer(key, OfferRules::find_own, |stored, _| {
            ResponsibilityUpdate::withdraw(stored)
        })
    }

    /// Says who may be asked if I do not get round to something. Only my own
    /// devices know, until somebody is really asked.
    ///
    /// # Panics
    /// If the household is locked.
    pub fn agree_on_relief(&self, input: &ReliefInput) -> Result<AgreeOnReliefOutcome, SaveError> {
        let membership = self.persons.find_membership();
        let member_id = input.member_id.as_deref();
        let member_id = member_id.map(MemberId::parse);
        let responsibilities = self.responsibilities.list(&membership.member_ids);
        let found = ResponsibilityId::parse(&input.responsibility_id)
            .and_then(|id| ResponsibilityEntries::find(responsibilities, id));
        let (Some(responsibility), false) = (found, member_id == Some(None)) else {
            return Ok(AgreeOnReliefOutcome::NotAllowed);
        };
        let member_id = member_id.flatten();
        if !ReliefRules::can_agree(&responsibility, member_id, &membership) {
            return Ok(AgreeOnReliefOutcome::NotAllowed);
        }
        let is_saved = self.follow_ups.save_agreement(&ReliefAgreement {
            responsibility_id: responsibility.responsibility_id,
            doing_id: responsibility.owners.doing_id,
            relief_member_id: member_id,
        })?;
        Ok(if is_saved {
            AgreeOnReliefOutcome::Saved
        } else {
            AgreeOnReliefOutcome::NotAvailable
        })
    }

    fn change_offer(
        &self,
        key: &ResponsibilityOfferKey,
        find: FindOffer,
        change: impl FnOnce(Responsibility, ResponsibilityOffer) -> Responsibility,
    ) -> Result<ChangeResponsibilityOutcome, SaveError> {
        let membership = self.persons.find_membership();
        self.change(&key.responsibility_id, |stored| {
            let offer_id = OfferId::parse(&key.offer_id)?;
            let offer = find(&stored, offer_id, &membership)?.clone();
            Some(change(stored, offer))
        })
    }

    fn change(
        &self,
        responsibility_id: &str,
        change: impl FnOnce(Responsibility) -> Option<Responsibility>,
    ) -> Result<ChangeResponsibilityOutcome, SaveError> {
        match ResponsibilityId::parse(responsibility_id) {
            Some(responsibility_id) => self.responsibilities.change(responsibility_id, change),
            None => Ok(ChangeResponsibilityOutcome::Missing),
        }
    }
}

/// Finds an offer in a responsibility.
type FindOffer =
    for<'a> fn(&'a Responsibility, OfferId, &Membership) -> Option<&'a ResponsibilityOffer>;

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        responsibility::OwnerPart, responsibility_draft::ResponsibilityProblem,
        visibility::Visibility,
    };

    use super::*;
    use crate::{
        dialog::{
            OccurrenceKey, PartOwnerInput, PartOwnerName, ResponsibilityDetails,
            ResponsibilityGroupKind, TaskFilter, TaskInput,
        },
        household_tasks::ChangeTaskOutcome,
        setup_interactors::test_data::*,
        task_interactors::TaskInteractors,
    };

    const SAVED: ChangeResponsibilityOutcome = ChangeResponsibilityOutcome::Saved;
    const MISSING: ChangeResponsibilityOutcome = ChangeResponsibilityOutcome::Missing;

    struct Fixture {
        _device: TestDevice,
        responsibilities: ResponsibilityInteractors,
        tasks: TaskInteractors,
    }

    /// A founded household, open in the session.
    fn founded() -> Fixture {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        let folder = device.folder.path();
        let notices = SyncNotices::default();
        let (session, queue) = (|| session.clone(), unheard_queue);
        Fixture {
            responsibilities: ResponsibilityInteractors::new(
                folder,
                session(),
                queue(),
                notices.clone(),
            ),
            tasks: TaskInteractors::new(folder, session(), queue(), notices),
            _device: device,
        }
    }

    impl Fixture {
        fn input(&self, title: &str) -> ResponsibilityInput {
            let me = self.responsibilities.persons.find_own().to_string();
            ResponsibilityInput {
                title: title.into(),
                person_ids: vec![me.clone()],
                remembering: PartOwnerInput::Mentalibra,
                doing: PartOwnerInput::Member(me),
                knowledge: "Size 31".into(),
                follow_up_days: 3,
            }
        }

        fn create(&self, title: &str) -> String {
            let outcome = self
                .responsibilities
                .create_responsibility(self.input(title));
            assert_eq!(outcome.unwrap(), CreateResponsibilityOutcome::Saved);
            let rows = self.show(ResponsibilityFilter::Active).groups;
            let mut rows = rows.into_iter().flat_map(|group| group.rows);
            rows.find(|row| row.title == title.trim())
                .unwrap()
                .responsibility_id
        }

        fn show(&self, filter: ResponsibilityFilter) -> ResponsibilitiesSummary {
            self.responsibilities.show_responsibilities(filter)
        }

        fn find(&self, id: &str) -> Option<ResponsibilityDetails> {
            match self.responsibilities.show_responsibility(id) {
                ShowResponsibilityOutcome::Found(details) => Some(*details),
                ShowResponsibilityOutcome::Missing => None,
            }
        }

        fn hand_over(&self, id: &str, part: OwnerPart, to: PartOwnerInput) -> HandOverOutcome {
            let input = HandOverInput {
                responsibility_id: id.into(),
                parts: vec![part],
                to,
                note: String::new(),
            };
            let outcome = self.responsibilities.hand_over_responsibility(input);
            outcome.unwrap()
        }

        fn add_task(&self, title: &str, responsibility_id: &str) {
            let input = TaskInput {
                question: None,
                next_steps: Vec::new(),
                notes: String::new(),
                title: title.into(),
                visibility: Visibility::Shared,
                responsibility_id: Some(responsibility_id.into()),
                assignee: None,
                person_ids: Vec::new(),
                due: None,
            };
            self.tasks.create_task(input).unwrap();
        }
    }

    #[test]
    fn a_new_one_is_shown_with_its_open_tasks() {
        let fixture = founded();
        let empty = fixture.show(ResponsibilityFilter::Active);
        assert!(empty.is_first && empty.groups.is_empty());
        let id = fixture.create(" Shoes ");
        fixture.add_task("Buy boots", &id);
        let car = fixture.create("Car");
        fixture.add_task("Wash it", &car);
        for title in ["Done", "Deleted"] {
            fixture.add_task(title, &id);
            let rows = fixture.tasks.show_tasks(TaskFilter::All).rows;
            let row = rows.into_iter().find(|row| row.title == title).unwrap();
            let key = OccurrenceKey {
                task_id: row.task_id,
                number: row.number,
                is_private: row.is_private,
            };
            let outcome = match title {
                "Done" => fixture.tasks.complete_task(&key),
                _ => fixture.tasks.delete_task(&key),
            };
            assert_eq!(outcome.unwrap(), ChangeTaskOutcome::Saved);
        }
        let shown = fixture.show(ResponsibilityFilter::Active);
        assert!(!shown.is_first);
        let groups = shown.groups.iter();
        let groups: Vec<_> = groups
            .map(|group| {
                let titles = group.rows.iter().map(|row| row.title.as_str());
                (group.kind.clone(), titles.collect::<Vec<_>>())
            })
            .collect();
        let titles = vec!["Car", "Shoes"];
        let expected = [
            (
                ResponsibilityGroupKind::Does(PartOwnerName::Me),
                titles.clone(),
            ),
            (
                ResponsibilityGroupKind::Remembers(PartOwnerName::Mentalibra),
                titles,
            ),
        ];
        assert_eq!(groups, expected);
        let details = fixture.find(&id).unwrap();
        assert_eq!(details.row.open_task_count, 1);
        let titles = details.tasks.iter().map(|task| task.title.as_str());
        assert_eq!(titles.collect::<Vec<_>>(), ["Buy boots"]);
        assert_eq!(details.draft, fixture.input("Shoes"));
    }

    #[test]
    fn nothing_is_saved_that_cannot_be_right() {
        let fixture = founded();
        let create = |input| {
            let outcome = fixture.responsibilities.create_responsibility(input);
            outcome.unwrap()
        };
        let missing = ResponsibilityProblem::TitleMissing;
        let invalid = CreateResponsibilityOutcome::Invalid(missing);
        assert_eq!(create(fixture.input(" ")), invalid);
        let stranger = ResponsibilityInput {
            doing: PartOwnerInput::Member("07".repeat(16)),
            ..fixture.input("Shoes")
        };
        assert_eq!(create(stranger), CreateResponsibilityOutcome::CannotAsk);
        assert!(fixture.show(ResponsibilityFilter::Active).is_first);

        let id = fixture.create("Shoes");
        let edit = |id: &str, before: &str, after: ResponsibilityInput| {
            let input = ResponsibilityEditInput {
                responsibility_id: id.into(),
                before: ResponsibilityInput {
                    knowledge: before.into(),
                    ..fixture.input("Shoes")
                },
                after,
            };
            let outcome = fixture.responsibilities.edit_responsibility(input);
            outcome.unwrap()
        };
        let invalid = ChangeResponsibilityOutcome::Invalid(missing);
        assert_eq!(edit(&id, "Size 31", fixture.input("")), invalid);
        assert_eq!(edit("odd", "Size 31", fixture.input("Boots")), MISSING);
        let outdated = ChangeResponsibilityOutcome::Outdated;
        assert_eq!(edit(&id, "Size 30", fixture.input("Boots")), outdated);
        assert_eq!(edit(&id, "Size 31", fixture.input("Boots")), SAVED);
        assert_eq!(fixture.find(&id).unwrap().row.title, "Boots");
    }

    #[test]
    fn deleted_ones_come_back_with_their_tasks() {
        let fixture = founded();
        let id = fixture.create("Shoes");
        fixture.add_task("Buy boots", &id);
        let page = &fixture.responsibilities;
        assert_eq!(page.delete_responsibility(&id).unwrap(), SAVED);
        assert_eq!(fixture.find(&id), None);
        assert_eq!(fixture.show(ResponsibilityFilter::Active).groups, []);
        let trash = fixture.show(ResponsibilityFilter::Trash).groups;
        assert_eq!(trash[0].kind, ResponsibilityGroupKind::Trash);
        assert_eq!(trash[0].rows[0].responsibility_id, id);
        assert_eq!(page.restore_responsibility(&id).unwrap(), SAVED);
        assert_eq!(fixture.find(&id).unwrap().row.open_task_count, 1);
        assert_eq!(page.restore_responsibility("odd").unwrap(), MISSING);
        assert_eq!(fixture.find("odd"), None);
    }

    #[test]
    fn what_concerns_nobody_else_is_handed_over_at_once() {
        let fixture = founded();
        let id = fixture.create("Shoes");
        let me = fixture.input("").doing;
        let hand_over = |part, to: &PartOwnerInput| fixture.hand_over(&id, part, to.clone());
        let done = HandOverOutcome::HandedOver;
        assert_eq!(hand_over(OwnerPart::Remembering, &me), done);
        assert_eq!(hand_over(OwnerPart::Doing, &PartOwnerInput::Nobody), done);
        let row = fixture.find(&id).unwrap().row;
        let owners = (row.remembering, row.doing);
        assert_eq!(owners, (PartOwnerName::Me, PartOwnerName::Nobody));
        let mentalibra = PartOwnerInput::Mentalibra;
        let refused = HandOverOutcome::NotAllowed;
        assert_eq!(hand_over(OwnerPart::Doing, &mentalibra), refused);
        for unknown in ["odd".to_owned(), "07".repeat(16)] {
            let outcome = fixture.hand_over(&unknown, OwnerPart::Doing, me.clone());
            assert_eq!(outcome, HandOverOutcome::Missing);
        }
    }
}
