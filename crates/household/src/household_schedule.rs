//! Everything of the household that has a place in time.

use mentalibra_core::{
    busy_block_document_mapper::BusyBlockDocumentMapper,
    calendar_entries::CalendarEntries,
    follow_ups::FollowUps,
    household::{AreaDocument, MemberId},
    household_offers::HouseholdOffers,
    local_time::LocalTime,
    membership::Membership,
    routine_days::RoutineDays,
    routine_document_mapper::RoutineDocumentMapper,
    run::RoutineDay,
    run_schedule::RunSchedule,
    scheduled_items::ScheduledItems,
    task_occurrences::TaskOccurrences,
    visibility::Visibility,
};

use crate::{
    area_selection::AreaSelection, calendar_overview::CalendarOverview,
    household_events::HouseholdEvents, household_follow_ups::HouseholdFollowUps,
    household_responsibilities::HouseholdResponsibilities, household_runs::HouseholdRuns,
    household_tasks::HouseholdTasks, session::OpenHousehold,
};

/// Lists tasks, events and routines from the areas it is given, so that it also
/// works in the background, where only the family area is open.
#[derive(Debug)]
pub struct HouseholdSchedule;

impl HouseholdSchedule {
    pub fn list(
        open: OpenHousehold,
        membership: &Membership,
        local_time: &LocalTime,
    ) -> ScheduledItems {
        let me = membership.me;
        // Without a background area, nothing was put off or agreed on.
        let private = HouseholdFollowUps::list_from(&open).unwrap_or_default();
        let areas = AreaSelection::list(open);
        let family = areas
            .iter()
            .filter(|visible| visible.visibility == Visibility::Shared);
        let blocks = family
            .clone()
            .flat_map(|visible| BusyBlockDocumentMapper::list(&visible.area.document));
        let routines =
            family.flat_map(|visible| list_routine_days(&visible.area.document, me, local_time));
        let member_ids = &membership.member_ids;
        let responsibilities = HouseholdResponsibilities::list_from(&areas, member_ids);
        let tasks = HouseholdTasks::list_from(&areas, member_ids);
        let occurrences = TaskOccurrences::list(tasks, local_time);
        ScheduledItems {
            routines: routines.collect(),
            offers: HouseholdOffers::list_asked(&responsibilities, &occurrences, membership),
            follow_ups: FollowUps::list(&occurrences, membership, &private, local_time),
            occurrences,
            entries: CalendarEntries::list_between(
                HouseholdEvents::list_from(&areas),
                blocks.collect(),
                me,
                CalendarOverview::find_upcoming_days(local_time.today),
                local_time,
            ),
            is_private_area_open: areas
                .iter()
                .any(|visible| visible.visibility == Visibility::Private),
        }
    }
}

/// What somebody else tapped counts as much as what I did.
fn list_routine_days(
    family: &AreaDocument,
    me: MemberId,
    local_time: &LocalTime,
) -> Vec<RoutineDay> {
    let routines = RoutineDocumentMapper::list(family);
    let planned = RoutineDays::list(&routines, me, local_time).into_iter();
    planned
        .filter_map(|planned| {
            let run = HouseholdRuns::read(family, &planned.routine, planned.day)?;
            Some(RoutineDay {
                progress: RunSchedule::build(&run, local_time.now),
                planned,
            })
        })
        .collect()
}
