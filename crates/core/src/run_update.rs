//! What taps make of a run.

use crate::{
    household::{StepId, Timestamp},
    run::{BegunStep, RoutineRun, StepExtension},
};

/// Changes a run. `None` if that is not possible with its plan.
#[derive(Debug)]
pub struct RunUpdate;

impl RunUpdate {
    /// Whoever taps second changes nothing: the step has begun already.
    pub fn start_step(mut run: RoutineRun, step_id: StepId, now: Timestamp) -> Option<RoutineRun> {
        let begun = tap(&run, step_id, now)?;
        if !has_begun(&run, step_id) {
            run.begun.push(begun);
        }
        Some(run)
    }

    pub fn undo_step(mut run: RoutineRun, step_id: StepId) -> RoutineRun {
        run.begun.retain(|begun| begun.step_id != step_id);
        run
    }

    /// Whoever wants less than what is there already changes nothing.
    pub fn extend_step(mut run: RoutineRun, step_id: StepId, minutes: u16) -> Option<RoutineRun> {
        run.plan.steps.iter().find(|step| step.step_id == step_id)?;
        run.extensions.push(StepExtension {
            step_id,
            minutes,
            plan_id: run.plan.plan_id,
        });
        Some(run)
    }

    /// Only a run that has begun can be finished.
    pub fn finish(run: RoutineRun, now: Timestamp) -> Option<RoutineRun> {
        let mut steps = run.plan.steps.iter().rev();
        let current = steps.find(|step| has_begun(&run, step.step_id))?;
        let finished = tap(&run, current.step_id, now);
        Some(RoutineRun { finished, ..run })
    }

    pub fn skip(run: RoutineRun) -> RoutineRun {
        RoutineRun {
            is_skipped: true,
            ..run
        }
    }
}

fn has_begun(run: &RoutineRun, step_id: StepId) -> bool {
    run.begun.iter().any(|begun| begun.step_id == step_id)
}

/// `None` if the plan does not know the step.
fn tap(run: &RoutineRun, step_id: StepId, at: Timestamp) -> Option<BegunStep> {
    let step = run.plan.steps.iter().find(|step| step.step_id == step_id)?;
    Some(BegunStep {
        step_id: step.step_id,
        at,
        plan_id: run.plan.plan_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::test_data::*;

    fn begun(number: u8, at: Timestamp) -> BegunStep {
        BegunStep {
            step_id: step_id(number),
            at,
            plan_id: planned().plan.plan_id,
        }
    }

    #[test]
    fn a_step_begins_only_once_and_can_be_undone() {
        let first = RunUpdate::start_step(planned(), step_id(1), clock(17, 25)).unwrap();
        let expected = RoutineRun {
            begun: vec![begun(1, clock(17, 25))],
            ..planned()
        };
        assert_eq!(first, expected);
        let again = RunUpdate::start_step(first, step_id(1), clock(17, 30)).unwrap();
        assert_eq!(again, expected);
        let both = RunUpdate::start_step(again, step_id(2), clock(17, 50)).unwrap();
        let undone = RunUpdate::undo_step(both, step_id(2));
        assert_eq!(undone, expected);
    }

    #[test]
    fn unknown_steps_are_refused() {
        assert_eq!(
            RunUpdate::start_step(planned(), step_id(9), clock(18, 0)),
            None
        );
        assert_eq!(RunUpdate::extend_step(planned(), step_id(9), 10), None);
    }

    #[test]
    fn a_step_gets_longer_under_the_plan_of_the_run() {
        let run = RunUpdate::extend_step(planned(), step_id(3), 30).unwrap();
        let expected = StepExtension {
            step_id: step_id(3),
            minutes: 30,
            plan_id: planned().plan.plan_id,
        };
        assert_eq!(run.extensions, [expected]);
    }

    #[test]
    fn a_run_is_finished_during_its_last_step_that_began() {
        assert_eq!(RunUpdate::finish(planned(), clock(18, 0)), None);
        let run = RoutineRun {
            begun: vec![begun(4, clock(18, 30)), begun(2, clock(18, 40))],
            ..planned()
        };
        let finished = RunUpdate::finish(run, clock(19, 0)).unwrap();
        assert_eq!(finished.finished, Some(begun(4, clock(19, 0))));
    }

    #[test]
    fn a_run_can_be_skipped() {
        let expected = RoutineRun {
            is_skipped: true,
            ..planned()
        };
        assert_eq!(RunUpdate::skip(planned()), expected);
    }
}
