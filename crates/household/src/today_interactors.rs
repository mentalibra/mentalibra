//! What the page of today can do.

use std::path::Path;

use mentalibra_store::{area_store::AreaStore, household_file_provider::HouseholdFileProvider};

use crate::{
    area_changes::AreaChanges, clock_provider::ClockProvider, dialog::TodaySummary,
    household_feeds::HouseholdFeeds, household_persons::HouseholdPersons,
    household_responsibilities::HouseholdResponsibilities, household_schedule::HouseholdSchedule,
    household_sizes::HouseholdSizes, member_names::MemberNames,
    responsibility_overview::ResponsibilityOverview, session::Session, size_overview::SizeOverview,
    sync_notices::SyncNotices, sync_queue::SyncQueue, today_overview::TodayOverview,
};

/// Shows what is on today. Tasks are changed by their own interactors.
#[derive(Debug)]
pub struct TodayInteractors {
    session: Session,
    sizes: HouseholdSizes,
    persons: HouseholdPersons,
    feeds: HouseholdFeeds,
    responsibilities: HouseholdResponsibilities,
}

impl TodayInteractors {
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
            sizes: HouseholdSizes::new(session.clone(), area_changes.clone()),
            feeds: HouseholdFeeds::new(session.clone(), area_changes.clone()),
            responsibilities: HouseholdResponsibilities::new(session.clone(), area_changes),
            session,
        }
    }

    /// # Panics
    /// If the household is locked.
    pub fn show_today(&self) -> TodaySummary {
        let local_time = ClockProvider::read_local_time();
        let membership = self.persons.find_membership();
        let persons = self.persons.list_names();
        let open = self.session.read_open_household();
        let items = HouseholdSchedule::list(open, &membership, &local_time);
        let responsibilities = self.responsibilities.list(&membership.member_ids);
        let names = MemberNames {
            persons: &persons,
            membership: &membership,
        };
        let offers = ResponsibilityOverview::list_offers(
            responsibilities,
            &items.occurrences,
            names,
            &local_time,
        );
        let feeds = self.feeds.list();
        let mut today = TodayOverview::build(items, names, &feeds, offers, &local_time);
        let rows = [
            &mut today.task_offers,
            &mut today.follow_ups,
            &mut today.due_today,
            &mut today.still_open,
            &mut today.unassigned,
        ];
        SizeOverview::name_latest(rows.into_iter().flatten(), &self.sizes.list());
        today
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::visibility::Visibility;

    use super::*;
    use crate::{
        dialog::{DueInput, TaskInput},
        setup_interactors::test_data::*,
        task_interactors::TaskInteractors,
    };

    #[test]
    fn today_shows_what_is_due_by_now() {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        let folder = device.folder.path();
        let (queue, notices) = (unheard_queue, SyncNotices::default);
        let tasks = TaskInteractors::new(folder, session.clone(), queue(), notices());
        let today = TodayInteractors::new(folder, session, queue(), notices());
        let before = today.show_today();
        assert!(before.persons[0].is_me);
        let input = TaskInput {
            question: None,
            next_steps: Vec::new(),
            notes: String::new(),
            responsibility_id: None,
            title: "Shoes".into(),
            visibility: Visibility::Shared,
            assignee: Some(before.persons[0].person_id.clone()),
            person_ids: Vec::new(),
            due: Some(DueInput {
                date: before.date,
                time: None,
                rhythm: None,
            }),
        };
        tasks.create_task(input).unwrap();
        let after = today.show_today();
        // At midnight it moves from one to the other.
        assert_eq!(after.due_today.len() + after.still_open.len(), 1);
    }
}
