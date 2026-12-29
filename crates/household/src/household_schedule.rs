//! Everything of the household that has a place in time.

use mentalibra_core::{
    busy_block_document_mapper::BusyBlockDocumentMapper, calendar_entries::CalendarEntries,
    household::MemberId, local_time::LocalTime, routine_days::RoutineDays,
    routine_document_mapper::RoutineDocumentMapper, scheduled_items::ScheduledItems,
    task_occurrences::TaskOccurrences, visibility::Visibility,
};

use crate::{
    area_selection::AreaSelection, calendar_overview::CalendarOverview,
    household_events::HouseholdEvents, household_tasks::HouseholdTasks, session::OpenHousehold,
};

/// Lists tasks, events and routines from the areas it is given, so that it also
/// works
/// in the background, where only the family area is open.
#[derive(Debug)]
pub struct HouseholdSchedule;

impl HouseholdSchedule {
    pub fn list(open: OpenHousehold, me: MemberId, local_time: &LocalTime) -> ScheduledItems {
        let areas = AreaSelection::list(open);
        let family = areas
            .iter()
            .filter(|visible| visible.visibility == Visibility::Shared);
        let blocks = family
            .clone()
            .flat_map(|visible| BusyBlockDocumentMapper::list(&visible.area.document));
        let routines: Vec<_> = family
            .flat_map(|visible| RoutineDocumentMapper::list(&visible.area.document))
            .collect();
        ScheduledItems {
            routines: RoutineDays::list(&routines, me, local_time),
            occurrences: TaskOccurrences::list(HouseholdTasks::list_from(&areas), local_time),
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
