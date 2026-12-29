//! Turns planned steps into what the pages show.

use jiff::civil::Time;
use mentalibra_core::routine::PlannedStep;

use crate::dialog::StepRow;

/// `begins` is when the step begins on the clock of the routine.
impl From<(&PlannedStep, Time)> for StepRow {
    fn from((planned, begins): (&PlannedStep, Time)) -> Self {
        let step = &planned.step;
        Self {
            step_id: step.step_id.to_string(),
            title: step.title.clone(),
            begins,
            minutes: step.minutes,
            is_break: step.is_break,
        }
    }
}
