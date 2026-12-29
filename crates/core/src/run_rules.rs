//! What counts in a run. Another device can write anything.

use crate::{
    household::Timestamp,
    routine_rules::RoutineRules,
    run::{RunPlan, RunProgress, RunState},
};

/// Longest that a step can be extended.
const MAX_EXTRA_MINUTES: u16 = 240;

/// The goal may have moved since, but not to another day.
const DAY_MILLIS: u64 = 24 * 60 * 60_000;

/// The clocks of two phones are never quite the same.
const CLOCK_DIFFERENCE: i64 = 5 * 60_000;

/// A routine is worth a look so long before it begins, and so long after it
/// should be over if nobody says that it is.
const AROUND_MILLIS: i64 = 2 * 60 * 60_000;

/// Checks what was typed or stored about a run.
#[derive(Debug)]
pub struct RunRules;

impl RunRules {
    pub fn is_possible_extension(minutes: u16) -> bool {
        (1..=MAX_EXTRA_MINUTES).contains(&minutes)
    }

    /// Whether it is on or about to begin.
    pub fn matters(progress: &RunProgress, now: Timestamp) -> bool {
        let begins = progress
            .steps
            .first()
            .map_or(progress.goal, |step| step.begins);
        let is_near = begins.unix_millis.saturating_sub(now.unix_millis) <= AROUND_MILLIS;
        match progress.state {
            RunState::Planned | RunState::Skipped => is_near && now < progress.goal,
            RunState::Running => {
                let ends = progress.goal.max(progress.hold_until);
                now.unix_millis.saturating_sub(ends.unix_millis) < AROUND_MILLIS
            }
            RunState::Finished => false,
        }
    }

    /// Whether somebody can have tapped at this time. A clock that is far off
    /// says nothing.
    pub fn is_possible_tap(plan: &RunPlan, at: Timestamp, now: Timestamp) -> bool {
        let earliest = plan.goal.unix_millis.saturating_sub_unsigned(DAY_MILLIS);
        let latest = now.unix_millis.saturating_add(CLOCK_DIFFERENCE);
        (earliest..=latest).contains(&at.unix_millis)
    }

    /// Whether a stored plan can be the one of that day, for which the routine
    /// now says `usual`.
    pub fn is_possible_plan(plan: &RunPlan, usual: &RunPlan) -> bool {
        let (goal, usual_goal) = (plan.goal.unix_millis, usual.goal.unix_millis);
        RoutineRules::check_times(&plan.steps).is_ok() && goal.abs_diff(usual_goal) < DAY_MILLIS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        run::{RoutineRun, test_data::*},
        run_schedule::RunSchedule,
        run_update::RunUpdate,
    };

    #[test]
    fn a_run_matters_from_two_hours_before_it_begins() {
        let at = |run: &RoutineRun, hour, minute| {
            let now = clock(hour, minute);
            RunRules::matters(&RunSchedule::build(run, now), now)
        };
        for run in [planned(), RunUpdate::skip(planned())] {
            let times = [(15, 19), (15, 20), (19, 59), (20, 0)];
            let seen = times.map(|(hour, minute)| at(&run, hour, minute));
            assert_eq!(seen, [false, true, true, false]);
        }
        let running = RunUpdate::start_step(planned(), step_id(4), clock(19, 0)).unwrap();
        assert!(at(&running, 21, 59) && !at(&running, 22, 0));
        let longer = RunUpdate::extend_step(running.clone(), step_id(4), 30).unwrap();
        assert!(at(&longer, 22, 29) && !at(&longer, 22, 30));
        let early = RunUpdate::start_step(planned(), step_id(5), clock(18, 0)).unwrap();
        assert!(at(&early, 21, 59));
        let finished = RunUpdate::finish(running, clock(19, 10)).unwrap();
        assert!(!at(&finished, 19, 20));
    }

    #[test]
    fn an_extension_has_its_limits() {
        let possible = [0, 1, 240, 241].map(RunRules::is_possible_extension);
        assert_eq!(possible, [false, true, true, false]);
    }

    #[test]
    fn a_tap_is_between_the_day_before_and_now() {
        let plan = planned().plan;
        let now = clock(21, 0);
        let is_possible = |from: Timestamp, millis| {
            let at = Timestamp {
                unix_millis: from.unix_millis + millis,
            };
            RunRules::is_possible_tap(&plan, at, now)
        };
        assert!(is_possible(plan.goal, -86_400_000));
        assert!(!is_possible(plan.goal, -86_400_001));
        assert!(is_possible(now, 300_000));
        assert!(!is_possible(now, 300_001));
    }

    #[test]
    fn a_plan_belongs_to_its_day() {
        let usual = planned().plan;
        let moved = |millis| RunPlan {
            goal: Timestamp {
                unix_millis: usual.goal.unix_millis + millis,
            },
            ..usual.clone()
        };
        let day = 86_400_000;
        let is_possible = |millis| RunRules::is_possible_plan(&moved(millis), &usual);
        let possible = [-day, 1 - day, 0, day - 1, day].map(is_possible);
        assert_eq!(possible, [false, true, true, true, false]);
        let without_steps = RunPlan {
            steps: Vec::new(),
            ..usual.clone()
        };
        assert!(!RunRules::is_possible_plan(&without_steps, &usual));
    }
}
