//! What the household page can do.

use std::path::Path;

use mentalibra_core::{
    household::MemberId,
    household_document_mapper::HouseholdDocumentMapper,
    person::{CaredForPersonDraft, PersonProblem},
    person_document_mapper::PersonDocumentMapper,
    person_factory::PersonFactory,
    person_rules::PersonRules,
    person_update::PersonUpdate,
};
use mentalibra_store::{
    area_store::AreaStore, household_file_provider::HouseholdFileProvider, save_error::SaveError,
    secret_provider::SecretProvider,
};
use serde::Serialize;

use crate::{
    area_changes::AreaChanges, clock_provider::ClockProvider, dialog::HouseholdMembersSummary,
    household_members::HouseholdMembers, household_persons::HouseholdPersons,
    member_handover::MemberHandover, session::Session, sync_notices::SyncNotices,
    sync_queue::SyncQueue,
};

/// How adding a cared-for person ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum AddPersonOutcome {
    Saved,
    Invalid(PersonProblem),
}

/// How changing a cared-for person ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum EditPersonOutcome {
    Saved,
    Invalid(PersonProblem),
    /// The page is out of date.
    Missing,
}

/// What became of merging somebody who came back with who they were before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum MergeMembersOutcome {
    Merged(HouseholdMembersSummary),
    /// The former person has a device again, or the other one has none.
    /// Nothing was changed.
    Unavailable,
}

/// Shows who belongs to the household and keeps the cared-for persons.
#[derive(Debug)]
pub struct HouseholdInteractors {
    session: Session,
    persons: HouseholdPersons,
    area_changes: AreaChanges,
}

impl HouseholdInteractors {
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
            area_changes,
            session,
        }
    }

    /// # Panics
    /// If the household is locked.
    pub fn show_household(&self) -> HouseholdMembersSummary {
        let family = self.session.read_open_household().into_family_area();
        HouseholdMembers::summarize(
            &self.session.read_known_devices().access,
            &HouseholdDocumentMapper::read_household(std::slice::from_ref(&family.document)),
            &PersonDocumentMapper::list_cared_for_persons(&family.document),
            self.session.read_locked_keyring().device_id,
        )
    }

    /// Somebody without a device is a member again who came with a new one.
    /// That cannot be undone.
    pub fn merge_members(
        &self,
        former_member_id: &str,
        member_id: &str,
    ) -> Result<MergeMembersOutcome, SaveError> {
        let (Some(former), Some(member_id)) = (
            MemberId::parse(former_member_id),
            MemberId::parse(member_id),
        ) else {
            return Ok(MergeMembersOutcome::Unavailable);
        };
        let access = self.session.read_known_devices().access;
        let is_merged = self
            .area_changes
            .save_and_commit_all(|open| MemberHandover::merge(open, &access, former, member_id))?;
        Ok(if is_merged {
            MergeMembersOutcome::Merged(self.show_household())
        } else {
            MergeMembersOutcome::Unavailable
        })
    }

    pub fn add_cared_for_person(
        &self,
        draft: &CaredForPersonDraft,
    ) -> Result<AddPersonOutcome, SaveError> {
        let draft = match PersonRules::check(draft, ClockProvider::read_clock()) {
            Ok(draft) => draft,
            Err(problem) => return Ok(AddPersonOutcome::Invalid(problem)),
        };
        let person = PersonFactory::create(draft, SecretProvider::draw_person_id());
        self.persons.save(&person)?;
        Ok(AddPersonOutcome::Saved)
    }

    /// # Panics
    /// If the household is locked.
    pub fn edit_cared_for_person(
        &self,
        person_id: &str,
        draft: &CaredForPersonDraft,
    ) -> Result<EditPersonOutcome, SaveError> {
        let draft = match PersonRules::check(draft, ClockProvider::read_clock()) {
            Ok(draft) => draft,
            Err(problem) => return Ok(EditPersonOutcome::Invalid(problem)),
        };
        let person = MemberId::parse(person_id).and_then(|id| self.persons.find(id));
        let Some(person) = person else {
            return Ok(EditPersonOutcome::Missing);
        };
        self.persons.save(&PersonUpdate::apply(person, draft))?;
        Ok(EditPersonOutcome::Saved)
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, fs};

    use automerge::{ROOT, ReadDoc};
    use jiff::civil::{Date, date};
    use mentalibra_core::household::{DeviceId, Member};
    use mentalibra_store::keys::KeyedArea;

    use super::*;
    use crate::{dialog::CaredForPersonSummary, setup_interactors::test_data::*};

    /// A founded household, open in the session.
    fn founded() -> (TestDevice, Session, HouseholdInteractors) {
        let device = TestDevice::new();
        let session = Session::default();
        device
            .launch_app(&session)
            .create_household(&draft(), PIN)
            .unwrap();
        let interactors = HouseholdInteractors::new(
            device.folder.path(),
            session.clone(),
            unheard_queue(),
            SyncNotices::default(),
        );
        (device, session, interactors)
    }

    fn person_draft(name: &str, birth_date: Option<Date>) -> CaredForPersonDraft {
        let name = name.into();
        CaredForPersonDraft { name, birth_date }
    }

    fn cared_for(interactors: &HouseholdInteractors) -> Vec<CaredForPersonSummary> {
        interactors.show_household().cared_for_persons
    }

    #[test]
    fn a_new_household_shows_its_founder() {
        let (_device, _, interactors) = founded();
        let shown = interactors.show_household();
        assert_eq!(shown.household_name, "Sample household");
        assert_eq!(shown.cared_for_persons, []);
        assert_eq!(shown.members.len(), 1);
        let founder = &shown.members[0];
        assert_eq!(founder.name, "Alex");
        assert!(founder.is_me);
        assert_eq!(founder.device_count, 1);
    }

    #[test]
    fn a_child_is_added_changed_and_still_there_after_a_restart() {
        let (device, _, interactors) = founded();
        let birth_date = Some(date(2019, 5, 4));
        let added = interactors.add_cared_for_person(&person_draft(" Mai ", birth_date));
        assert_eq!(added.unwrap(), AddPersonOutcome::Saved);
        let shown = cared_for(&interactors);
        assert_eq!(shown.len(), 1);
        assert_eq!(
            (shown[0].name.as_str(), shown[0].birth_date),
            ("Mai", birth_date)
        );

        let person_id = &shown[0].person_id;
        let edited = interactors.edit_cared_for_person(person_id, &person_draft("Mia", None));
        assert_eq!(edited.unwrap(), EditPersonOutcome::Saved);
        let expected = CaredForPersonSummary {
            person_id: person_id.clone(),
            name: "Mia".into(),
            birth_date: None,
        };
        let expected = [expected];
        assert_eq!(cared_for(&interactors), expected);

        let session = Session::default();
        let mut setup = device.launch_app(&session);
        setup.start();
        setup.unlock_app(PIN).unwrap();
        let restarted = HouseholdInteractors {
            persons: interactors.persons.clone(),
            area_changes: interactors.area_changes.clone(),
            session,
        };
        assert_eq!(cared_for(&restarted), expected);
    }

    #[test]
    fn a_wrong_input_or_an_unknown_person_changes_nothing() {
        let (_device, _, interactors) = founded();
        let added = interactors.add_cared_for_person(&person_draft(" ", None));
        let invalid = AddPersonOutcome::Invalid(PersonProblem::NameMissing);
        assert_eq!(added.unwrap(), invalid);

        let edit = |person_id: &str, name| {
            let draft = person_draft(name, None);
            interactors
                .edit_cared_for_person(person_id, &draft)
                .unwrap()
        };
        let unknown = MemberId::from_bytes([7; 16]).to_string();
        let invalid = EditPersonOutcome::Invalid(PersonProblem::NameMissing);
        assert_eq!(edit(&unknown, ""), invalid);
        assert_eq!(edit(&unknown, "Mia"), EditPersonOutcome::Missing);
        assert_eq!(edit("no id", "Mia"), EditPersonOutcome::Missing);
        assert_eq!(cared_for(&interactors), []);
    }

    #[test]
    fn nothing_about_a_child_is_in_a_personal_area() {
        let (_device, session, interactors) = founded();
        let draft = person_draft("Mia", Some(date(2019, 5, 4)));
        interactors.add_cared_for_person(&draft).unwrap();
        let open = session.read_open_household();
        assert!(session.is_private_area_open());
        let family = open.keyring.family_key.area_id;
        for area in open.documents {
            let holds_person = area
                .document
                .keys(ROOT)
                .any(|key| key.starts_with("person:"));
            assert_eq!(holds_person, area.area_id == family);
        }
    }

    #[test]
    fn a_failed_save_can_be_tried_again_without_a_second_child() {
        let (device, _, interactors) = founded();
        let areas = device.folder.path().join("areas");
        let aside = device.folder.path().join("aside");
        fs::rename(&areas, &aside).unwrap();
        // A file in place of the folder, so that nothing can be written.
        fs::write(&areas, b"").unwrap();
        let mia = person_draft("Mia", None);
        assert!(interactors.add_cared_for_person(&mia).is_err());
        assert_eq!(cared_for(&interactors), []);

        fs::remove_file(&areas).unwrap();
        fs::rename(&aside, &areas).unwrap();
        interactors.add_cared_for_person(&mia).unwrap();
        assert_eq!(cared_for(&interactors).len(), 1);
    }

    #[test]
    fn members_and_children_are_named_for_the_tasks() {
        let (_device, _, interactors) = founded();
        interactors
            .add_cared_for_person(&person_draft("Mia", None))
            .unwrap();
        let names = interactors.persons.list_names();
        let shown: Vec<_> = names
            .iter()
            .map(|person| (person.name.as_str(), person.is_member, person.is_me))
            .collect();
        assert_eq!(shown, [("Alex", true, true), ("Mia", false, false)]);
        assert_eq!(names[1].person_id, cared_for(&interactors)[0].person_id);
    }

    #[test]
    fn everybody_with_a_device_is_a_member() {
        let (_device, session, interactors) = founded();
        interactors
            .add_cared_for_person(&person_draft("Mia", None))
            .unwrap();
        let membership = interactors.persons.find_membership();
        let me = membership.me;
        assert_eq!(membership.member_ids, BTreeSet::from([me]));
        let robin = MemberId::from_bytes([7; 16]);
        let mut known = session.read_known_devices();
        let mut device = known.access.devices[0].clone();
        device.member_id = robin;
        device.device_id = DeviceId::from_bytes([7; 16]);
        known.access.devices.push(device);
        session.install_known_devices(known);
        assert_eq!(
            interactors.persons.find_membership().member_ids,
            BTreeSet::from([me, robin])
        );
    }

    #[test]
    fn somebody_who_came_back_is_merged_with_who_they_were() {
        let (device, session, interactors) = founded();
        let me = interactors.show_household().members.remove(0).member_id;
        let mut open = session.read_open_household();
        let robin = Member {
            member_id: MemberId::from_bytes([7; 16]),
            name: "Robin".into(),
        };
        let family_id = open.keyring.family_key.area_id;
        let position = open.documents.iter().position(|d| d.area_id == family_id);
        let document = open.documents.swap_remove(position.unwrap());
        let key = open.keyring.family_key.clone();
        let document = HouseholdDocumentMapper::write_member(document, &robin);
        interactors
            .area_changes
            .commit(KeyedArea { document, key })
            .unwrap();
        let former = robin.member_id.to_string();
        let merge = |former: &str, member: &str| interactors.merge_members(former, member).unwrap();
        for (former, member) in [
            ("invalid", me.as_str()),
            (&former, "invalid"),
            (&me, &former),
        ] {
            assert_eq!(merge(former, member), MergeMembersOutcome::Unavailable);
        }
        assert_eq!(interactors.show_household().members.len(), 2);

        let MergeMembersOutcome::Merged(shown) = merge(&former, &me) else {
            panic!("not merged");
        };
        let names: Vec<_> = shown.members.iter().map(|one| one.name.as_str()).collect();
        assert_eq!(names, ["Alex"]);
        assert_eq!(
            merge(&former, &me),
            MergeMembersOutcome::Unavailable,
            "done"
        );
        let session = Session::default();
        let mut setup = device.launch_app(&session);
        setup.start();
        setup.unlock_app(PIN).unwrap();
        let documents = session.read_open_household().documents;
        let saved = HouseholdDocumentMapper::read_household(&documents);
        assert_eq!(saved.members.len(), 1);
    }
}
