//! Translates between the plan of a week and what its page shows.

use mentalibra_core::{
    household::MemberId,
    week_plan::{SymbolTarget, WeekPlanDay, WeekPlanItem, WeekPlanScope},
};

use crate::{
    dialog::{PersonName, SymbolTargetInput, WeekPlanChoice, WeekPlanDayRow, WeekPlanRow},
    list_draft_mapping::shorten,
};

impl From<WeekPlanChoice> for WeekPlanScope {
    fn from(choice: WeekPlanChoice) -> Self {
        let person_ids = choice.person_ids.iter();
        Self {
            person_ids: person_ids.filter_map(|id| MemberId::parse(id)).collect(),
            with_unassigned: choice.with_unassigned,
            week_of: choice.week_of,
        }
    }
}

impl From<(WeekPlanDay, &[PersonName])> for WeekPlanDayRow {
    fn from((day, persons): (WeekPlanDay, &[PersonName])) -> Self {
        let convert = |items: Vec<WeekPlanItem>| {
            let items = items.into_iter();
            items.map(|item| (item, persons).into()).collect()
        };
        Self {
            morning: convert(day.morning),
            afternoon: convert(day.afternoon),
            evening: convert(day.evening),
        }
    }
}

impl From<(WeekPlanItem, &[PersonName])> for WeekPlanRow {
    fn from((item, persons): (WeekPlanItem, &[PersonName])) -> Self {
        let is_for = |person: &&PersonName| {
            MemberId::parse(&person.person_id).is_some_and(|id| item.person_ids.contains(&id))
        };
        let names = persons.iter().filter(is_for);
        Self {
            person_names: names.map(|person| person.name.clone()).collect(),
            target: item.target.into(),
            title: shorten(&item.title),
            symbol: item.symbol.map(|symbol| symbol.0),
            time: item.time,
            every_weeks: item.every_weeks,
        }
    }
}

impl From<SymbolTarget> for SymbolTargetInput {
    fn from(target: SymbolTarget) -> Self {
        match target {
            SymbolTarget::Event(event_id) => Self::Event(event_id.to_string()),
            SymbolTarget::Routine(routine_id) => Self::Routine(routine_id.to_string()),
        }
    }
}
