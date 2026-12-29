//! What the page of the birthdays can do.

use std::path::Path;

use mentalibra_core::{
    birthday::{BirthdayDraft, BirthdayProblem},
    birthday_factory::BirthdayFactory,
    birthday_rules::BirthdayRules,
};
use mentalibra_store::{
    area_store::AreaStore, household_file_provider::HouseholdFileProvider, save_error::SaveError,
    secret_provider::SecretProvider,
};

use crate::{
    area_changes::AreaChanges,
    clock_provider::ClockProvider,
    dialog::{AddBirthdaysOutcome, BirthdayInput, BirthdayRow},
    household_birthdays::HouseholdBirthdays,
    session::Session,
    sync_notices::SyncNotices,
    sync_queue::SyncQueue,
};

/// Puts birthdays into the calendar. From then on they are ordinary events.
#[derive(Debug)]
pub struct BirthdayInteractors {
    birthdays: HouseholdBirthdays,
}

impl BirthdayInteractors {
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
            birthdays: HouseholdBirthdays::new(session, area_changes),
        }
    }

    /// # Panics
    /// If the household is locked.
    pub fn show_candidates(&self) -> Vec<BirthdayRow> {
        let candidates = self.birthdays.list_candidates().into_iter();
        candidates.map(Into::into).collect()
    }

    /// # Panics
    /// If the household is locked.
    pub fn add_birthdays(
        &self,
        inputs: Vec<BirthdayInput>,
    ) -> Result<AddBirthdaysOutcome, SaveError> {
        let known = self.birthdays.list_candidates();
        let is_known = |draft: &BirthdayDraft| {
            let person_id = draft.person_id;
            person_id.is_none_or(|person_id| known.iter().any(|it| it.person_id == person_id))
        };
        let local_time = ClockProvider::read_local_time();
        let mut birthdays = Vec::new();
        for input in inputs {
            let draft: Option<BirthdayDraft> = input.into();
            let Some(draft) = draft.filter(is_known) else {
                return Ok(AddBirthdaysOutcome::Invalid(BirthdayProblem::PersonMissing));
            };
            if let Err(problem) = BirthdayRules::check(&draft, &local_time) {
                return Ok(AddBirthdaysOutcome::Invalid(problem));
            }
            let event_id = SecretProvider::draw_event_id();
            birthdays.push(BirthdayFactory::create(draft, event_id, &local_time));
        }
        self.birthdays.save(&birthdays)?;
        Ok(AddBirthdaysOutcome::Saved)
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use mentalibra_core::{
        birthday::{GiftPlan, YearlyDate},
        event_document_mapper::EventDocumentMapper,
        household::MemberId,
        person::CaredForPerson,
        task_document_mapper::TaskDocumentMapper,
        visibility::Visibility,
    };

    use super::*;
    use crate::{household_persons::HouseholdPersons, setup_interactors::test_data::*};

    struct Fixture {
        _device: TestDevice,
        session: Session,
        interactors: BirthdayInteractors,
    }

    impl Fixture {
        /// The titles of all events and then of all tasks.
        fn titles(&self) -> [Vec<String>; 2] {
            let family = self.session.read_open_household().into_family_area();
            let events = EventDocumentMapper::list(&family.document, Visibility::Shared);
            let tasks = TaskDocumentMapper::list(&family.document, Visibility::Shared);
            let events = events.into_iter().map(|entry| entry.event.title);
            let tasks = tasks.into_iter().map(|entry| entry.task.title);
            [events.collect(), tasks.collect()]
        }
    }

    /// A household that cares for Mia, open in the session.
    fn with_mia() -> Fixture {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        let areas = AreaStore::new(HouseholdFileProvider::new(device.folder.path()));
        let (queue, notices) = (unheard_queue(), SyncNotices::default());
        let changes = AreaChanges::new(session.clone(), areas, queue, notices.clone());
        let mia = CaredForPerson {
            person_id: MemberId::from_bytes([3; 16]),
            name: "Mia".into(),
            birth_date: Some(date(2019, 3, 1)),
        };
        let persons = HouseholdPersons::new(session.clone(), changes);
        persons.save(&mia).unwrap();
        let folder = device.folder.path();
        let interactors =
            BirthdayInteractors::new(folder, session.clone(), unheard_queue(), notices);
        Fixture {
            _device: device,
            session,
            interactors,
        }
    }

    fn input(person_id: Option<String>, name: &str) -> BirthdayInput {
        BirthdayInput {
            person_id,
            name: format!(" {name} "),
            birthday: YearlyDate {
                day: 1,
                month: 3,
                year: None,
            },
            title: format!(" Birthday: {name} "),
            gift: Some(GiftPlan {
                title: format!(" Gift for {name} "),
                days_before: 14,
            }),
        }
    }

    #[test]
    fn chosen_birthdays_are_in_the_calendar_with_a_gift_to_think_of() {
        let fixture = with_mia();
        let show = || fixture.interactors.show_candidates().remove(0);
        let mia = show();
        assert_eq!((mia.name.as_str(), mia.is_added), ("Mia", false));
        assert_eq!(mia.birth_date, date(2019, 3, 1));
        // Nothing is there without being chosen.
        assert_eq!(fixture.titles(), [Vec::<String>::new(), Vec::new()]);
        let mut grandma = input(None, "Grandma");
        grandma.gift = None;
        let inputs = vec![input(Some(mia.person_id), "Mia"), grandma];
        let outcome = fixture.interactors.add_birthdays(inputs).unwrap();
        assert_eq!(outcome, AddBirthdaysOutcome::Saved);
        assert!(show().is_added);
        let [mut events, tasks] = fixture.titles();
        events.sort();
        assert_eq!(events, ["Birthday: Grandma", "Birthday: Mia"]);
        assert_eq!(tasks, ["Gift for Mia"]);
    }

    #[test]
    fn if_one_of_them_cannot_be_none_is_added() {
        let fixture = with_mia();
        for (odd, problem) in [
            (input(None, " "), BirthdayProblem::NameMissing),
            (
                input(Some("odd".into()), "Kim"),
                BirthdayProblem::PersonMissing,
            ),
            (
                input(Some("f".repeat(32)), "Kim"),
                BirthdayProblem::PersonMissing,
            ),
        ] {
            let inputs = vec![input(None, "Grandma"), odd];
            let outcome = fixture.interactors.add_birthdays(inputs).unwrap();
            assert_eq!(outcome, AddBirthdaysOutcome::Invalid(problem));
        }
        assert_eq!(fixture.titles(), [Vec::<String>::new(), Vec::new()]);
    }
}
