//! Everything of the household that has a place in time.

use mentalibra_core::{
    busy_block_document_mapper::BusyBlockDocumentMapper,
    calendar_entries::CalendarEntries,
    household::{AreaDocument, MemberId},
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
    household_events::HouseholdEvents, household_runs::HouseholdRuns,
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
        let areas = AreaSelection::list(open);
        let family = areas
            .iter()
            .filter(|visible| visible.visibility == Visibility::Shared);
        let blocks = family
            .clone()
            .flat_map(|visible| BusyBlockDocumentMapper::list(&visible.area.document));
        let routines =
            family.flat_map(|visible| list_routine_days(&visible.area.document, me, local_time));
        ScheduledItems {
            routines: routines.collect(),
            occurrences: TaskOccurrences::list(
                HouseholdTasks::list_from(&areas, &membership.member_ids),
                local_time,
            ),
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
