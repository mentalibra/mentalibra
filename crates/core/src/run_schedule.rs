//! How far a run is and when it is going to be over.

use std::cmp::Ordering;

use crate::{
    household::{StepId, Timestamp},
    run::{
        BegunStep, RoutineRun, RunForecast, RunProgress, RunState, RunStep, RunStepState,
        StepExtension,
    },
};

const MINUTE: i64 = 60_000;
const DAY_MILLIS: i64 = 24 * 60 * MINUTE;

/// The goal is given in steps of so many milliseconds, and less than that is
/// not worth mentioning.
const PRECISION: i64 = 5 * MINUTE;

/// The clocks of two phones are never quite the same.
const CLOCK_DIFFERENCE: i64 = 5 * MINUTE;

/// Calculates with the plan of the run. Which step it has reached follows from
/// what was tapped alone, never from a clock: so all devices agree, even if one
/// of their clocks is wrong.
#[derive(Debug)]
pub struct RunSchedule;

impl RunSchedule {
    pub fn build(run: &RoutineRun, now: Timestamp) -> RunProgress {
        let current = find_current(run);
        let state = find_state(run, current);
        let planned = list_planned_begins(run);
        let read = |begun: &BegunStep, planned: Timestamp| read_clock(run, begun, planned, now);

        let mut steps = Vec::new();
        let mut next = planned.first().copied().unwrap_or(run.plan.goal);
        let mut hold_until = next;
        for (index, step) in run.plan.steps.iter().enumerate() {
            let begun = find_begun(run, step.step_id);
            let extra_minutes = find_extra(run, step.step_id);
            let length = i64::from(step.minutes) + i64::from(extra_minutes);
            let is_ahead = current.is_none_or(|current| index > current);
            let begins = match begun {
                Some(begun) => read(begun, planned[index]),
                None if is_ahead => next,
                None => planned[index],
            };
            let ends = add(begins, length * MINUTE);
            if is_ahead {
                next = ends;
                hold_until = add(hold_until, length * MINUTE);
            } else {
                // Whoever has not gone on yet is still at it.
                next = ends.max(now);
                hold_until = ends;
            }
            steps.push(RunStep {
                step: step.clone(),
                extra_minutes,
                state: describe(state, index, current, begun.is_some()),
                begins,
                ends,
            });
        }
        if let Some(finished) = run
            .finished
            .as_ref()
            .filter(|_| state == RunState::Finished)
        {
            hold_until = read(finished, run.plan.goal);
        }
        RunProgress {
            state,
            steps,
            goal: run.plan.goal,
            forecast: match state {
                RunState::Planned | RunState::Running => compare(run.plan.goal, next),
                RunState::Finished | RunState::Skipped => RunForecast::OnTime,
            },
            hold_until,
        }
    }
}

/// The last step of the plan that began. The ones before it are over, whatever
/// happened to them.
fn find_current(run: &RoutineRun) -> Option<usize> {
    let mut steps = run.plan.steps.iter();
    steps.rposition(|step| find_begun(run, step.step_id).is_some())
}

/// If two devices say different things, whoever goes on is right.
fn find_state(run: &RoutineRun, current: Option<usize>) -> RunState {
    match (&run.finished, current) {
        (Some(finished), _) if !has_gone_on(run, finished) => RunState::Finished,
        (_, Some(_)) => RunState::Running,
        (_, None) if run.is_skipped => RunState::Skipped,
        (_, None) => RunState::Planned,
    }
}

/// Whether a later step began after all. What was tapped with another plan in
/// view says nothing about that: there, the steps have another order.
fn has_gone_on(run: &RoutineRun, finished: &BegunStep) -> bool {
    let plan_id = run.plan.plan_id;
    let mut steps = run.plan.steps.iter();
    let is_known =
        finished.plan_id == plan_id && steps.any(|step| step.step_id == finished.step_id);
    // Only the steps after it are left.
    is_known
        && steps.any(|step| {
            let begun = find_begun(run, step.step_id);
            begun.is_some_and(|begun| begun.plan_id == plan_id)
        })
}

fn describe(
    state: RunState,
    index: usize,
    current: Option<usize>,
    has_begun: bool,
) -> RunStepState {
    let is_over = state == RunState::Finished;
    match current.map(|current| index.cmp(&current)) {
        Some(Ordering::Equal) if !is_over => RunStepState::Current,
        _ if has_begun => RunStepState::Done,
        Some(Ordering::Less) => RunStepState::LeftOut,
        _ if is_over => RunStepState::LeftOut,
        _ => RunStepState::Ahead,
    }
}

fn find_begun(run: &RoutineRun, step_id: StepId) -> Option<&BegunStep> {
    run.begun.iter().find(|begun| begun.step_id == step_id)
}

/// Two people who tap "30 more minutes" mean the same 30 minutes.
fn find_extra(run: &RoutineRun, step_id: StepId) -> u16 {
    let counts = |extension: &&StepExtension| {
        extension.step_id == step_id && extension.plan_id == run.plan.plan_id
    };
    let extensions = run.extensions.iter().filter(counts);
    extensions
        .map(|extension| extension.minutes)
        .max()
        .unwrap_or(0)
}

/// Back from the goal, without anything that was tapped.
fn list_planned_begins(run: &RoutineRun) -> Vec<Timestamp> {
    let mut begins = run.plan.goal;
    let steps = run.plan.steps.iter().rev();
    let planned = steps.map(|step| {
        begins = add(begins, -i64::from(step.minutes) * MINUTE);
        begins
    });
    let mut planned: Vec<_> = planned.collect();
    planned.reverse();
    planned
}

/// A clock that is far off says nothing. Then the plan has to do.
fn read_clock(
    run: &RoutineRun,
    begun: &BegunStep,
    planned: Timestamp,
    now: Timestamp,
) -> Timestamp {
    let earliest = add(run.plan.goal, -DAY_MILLIS);
    let latest = add(now, CLOCK_DIFFERENCE);
    if (earliest..=latest).contains(&begun.at) {
        begun.at
    } else {
        planned
    }
}

fn compare(goal: Timestamp, end: Timestamp) -> RunForecast {
    let late = end.unix_millis.saturating_sub(goal.unix_millis);
    let rounded = Timestamp {
        unix_millis: end
            .unix_millis
            .saturating_add(PRECISION - 1)
            .div_euclid(PRECISION)
            * PRECISION,
    };
    let spare = goal.unix_millis.saturating_sub(rounded.unix_millis);
    if late >= PRECISION {
        RunForecast::Later(rounded)
    } else if spare >= PRECISION {
        RunForecast::Spare(spare / MINUTE)
    } else {
        RunForecast::OnTime
    }
}

fn add(at: Timestamp, millis: i64) -> Timestamp {
    Timestamp {
        unix_millis: at.unix_millis.saturating_add(millis),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{household::PlanId, run::test_data::*, run_update::RunUpdate};

    use RunStepState::{Ahead, Current, Done, LeftOut};

    fn start(run: RoutineRun, number: u8, at: Timestamp) -> RoutineRun {
        RunUpdate::start_step(run, step_id(number), at).unwrap()
    }

    fn extend(run: RoutineRun, number: u8, minutes: u16) -> RoutineRun {
        RunUpdate::extend_step(run, step_id(number), minutes).unwrap()
    }

    /// As it went until the break, five minutes behind.
    fn at_the_break() -> RoutineRun {
        let run = start(planned(), 1, clock(17, 20));
        start(start(run, 2, clock(17, 55)), 3, clock(18, 30))
    }

    fn states(progress: &RunProgress) -> Vec<RunStepState> {
        progress.steps.iter().map(|step| step.state).collect()
    }

    fn begins(progress: &RunProgress) -> Vec<Timestamp> {
        progress.steps.iter().map(|step| step.begins).collect()
    }

    const OTHER_PLAN: PlanId = PlanId::from_bytes([8; 16]);

    #[test]
    fn without_a_tap_there_is_only_the_plan() {
        for now in [clock(12, 0), clock(19, 0), clock(23, 0)] {
            let progress = RunSchedule::build(&planned(), now);
            assert_eq!(progress.state, RunState::Planned);
            assert_eq!(progress.forecast, RunForecast::OnTime);
            assert_eq!(progress.goal, clock(20, 0));
            assert_eq!(progress.hold_until, clock(20, 0));
            assert_eq!(states(&progress), [Ahead; 5]);
            let expected = [(17, 20), (17, 50), (18, 30), (19, 0), (19, 30)];
            let expected = expected.map(|(hour, minute)| clock(hour, minute));
            assert_eq!(begins(&progress), expected);
        }
    }

    #[test]
    fn a_longer_break_moves_the_goal() {
        let run = extend(at_the_break(), 3, 30);
        let progress = RunSchedule::build(&run, clock(18, 40));
        assert_eq!(progress.state, RunState::Running);
        assert_eq!(progress.forecast, RunForecast::Later(clock(20, 30)));
        assert_eq!(progress.hold_until, clock(20, 30));
        assert_eq!(states(&progress), [Done, Done, Current, Ahead, Ahead]);
        let expected = [(17, 20), (17, 55), (18, 30), (19, 30), (20, 0)];
        let expected = expected.map(|(hour, minute)| clock(hour, minute));
        assert_eq!(begins(&progress), expected);
        assert_eq!(progress.steps[2].ends, clock(19, 30));
        assert_eq!(progress.steps[2].extra_minutes, 30);
        assert_eq!(progress.steps[0].ends, clock(17, 50));
    }

    #[test]
    fn a_break_that_is_still_ahead_can_be_longer() {
        let run = extend(start(planned(), 1, clock(17, 20)), 3, 20);
        let progress = RunSchedule::build(&run, clock(17, 30));
        assert_eq!(progress.forecast, RunForecast::Later(clock(20, 20)));
        // Even before anything began.
        let progress = RunSchedule::build(&extend(planned(), 3, 20), clock(17, 0));
        assert_eq!(progress.state, RunState::Planned);
        assert_eq!(progress.forecast, RunForecast::Later(clock(20, 20)));
        assert_eq!(progress.hold_until, clock(20, 20));
    }

    #[test]
    fn whoever_does_not_go_on_moves_the_goal_but_not_the_end_of_holding_back() {
        let progress = RunSchedule::build(&at_the_break(), clock(19, 12));
        // Until 19:12, then two steps of half an hour.
        assert_eq!(progress.forecast, RunForecast::Later(clock(20, 15)));
        assert_eq!(progress.hold_until, clock(20, 0));
        assert_eq!(progress.steps[3].begins, clock(19, 12));
        assert_eq!(progress.steps[2].ends, clock(19, 0));
    }

    #[test]
    fn a_few_minutes_are_not_worth_mentioning() {
        let forecast = |minute| {
            let run = start(planned(), 5, clock(19, minute));
            RunSchedule::build(&run, clock(19, minute)).forecast
        };
        assert_eq!(forecast(34), RunForecast::OnTime);
        assert_eq!(forecast(35), RunForecast::Later(clock(20, 5)));
        assert_eq!(forecast(36), RunForecast::Later(clock(20, 10)));
        assert_eq!(forecast(26), RunForecast::OnTime);
        assert_eq!(forecast(25), RunForecast::Spare(5));
        assert_eq!(forecast(16), RunForecast::Spare(10));
    }

    #[test]
    fn a_finished_run_is_over() {
        let run = RunUpdate::finish(at_the_break(), clock(18, 50)).unwrap();
        let progress = RunSchedule::build(&run, clock(23, 0));
        assert_eq!(progress.state, RunState::Finished);
        assert_eq!(progress.hold_until, clock(18, 50));
        assert_eq!(progress.forecast, RunForecast::OnTime);
        assert_eq!(states(&progress), [Done, Done, Done, LeftOut, LeftOut]);
    }

    #[test]
    fn whoever_goes_on_after_the_end_is_right() {
        // The clock of the other phone is an hour behind.
        let run = RunUpdate::finish(at_the_break(), clock(18, 50)).unwrap();
        let run = start(run, 4, clock(17, 51));
        let progress = RunSchedule::build(&run, clock(18, 55));
        assert_eq!(progress.state, RunState::Running);
        assert_eq!(states(&progress), [Done, Done, Done, Current, Ahead]);
    }

    #[test]
    fn an_earlier_step_does_not_reopen_a_finished_run() {
        let run = start(planned(), 3, clock(18, 30));
        let mut run = RunUpdate::finish(run, clock(18, 50)).unwrap();
        run = start(run, 2, clock(19, 30));
        let progress = RunSchedule::build(&run, clock(19, 40));
        assert_eq!(progress.state, RunState::Finished);
    }

    #[test]
    fn taps_with_another_plan_in_view_do_not_reopen_a_finished_run() {
        let finished = RunUpdate::finish(at_the_break(), clock(18, 50)).unwrap();
        let mut later = start(finished.clone(), 4, clock(18, 55));
        later.begun[3].plan_id = OTHER_PLAN;
        let mut elsewhere = start(finished.clone(), 4, clock(18, 55));
        elsewhere.finished.as_mut().unwrap().plan_id = OTHER_PLAN;
        let mut unknown = finished;
        unknown.finished.as_mut().unwrap().step_id = step_id(9);
        for run in [later, elsewhere, unknown] {
            let progress = RunSchedule::build(&run, clock(19, 0));
            assert_eq!(progress.state, RunState::Finished);
        }
    }

    #[test]
    fn a_skipped_run_counts_unless_somebody_began() {
        let run = RunUpdate::skip(extend(planned(), 3, 30));
        let progress = RunSchedule::build(&run, clock(17, 0));
        assert_eq!(progress.state, RunState::Skipped);
        assert_eq!(progress.forecast, RunForecast::OnTime);
        let run = start(run, 1, clock(17, 20));
        let progress = RunSchedule::build(&run, clock(17, 20));
        assert_eq!(progress.state, RunState::Running);
    }

    #[test]
    fn a_step_that_was_left_out_does_not_count() {
        let run = RunUpdate::undo_step(at_the_break(), step_id(2));
        let progress = RunSchedule::build(&run, clock(18, 40));
        assert_eq!(states(&progress), [Done, LeftOut, Current, Ahead, Ahead]);
        assert_eq!(progress.forecast, RunForecast::OnTime);
        assert_eq!(progress.steps[1].begins, clock(17, 50));
    }

    #[test]
    fn the_longest_extension_of_this_plan_counts() {
        let mut run = extend(extend(at_the_break(), 3, 30), 3, 10);
        run.extensions.push(StepExtension {
            step_id: step_id(3),
            minutes: 200,
            plan_id: OTHER_PLAN,
        });
        let progress = RunSchedule::build(&run, clock(18, 40));
        assert_eq!(progress.steps[2].extra_minutes, 30);
        assert_eq!(progress.steps[1].extra_minutes, 0);
    }

    #[test]
    fn a_wrong_clock_changes_times_but_never_the_step() {
        let now = clock(18, 40);
        let too_early = add(clock(20, 0), -DAY_MILLIS - 1);
        for (at, expected) in [
            (add(now, CLOCK_DIFFERENCE), clock(18, 45)),
            (add(now, CLOCK_DIFFERENCE + 1), clock(18, 30)),
            (
                Timestamp {
                    unix_millis: i64::MAX,
                },
                clock(18, 30),
            ),
            (
                add(clock(20, 0), -DAY_MILLIS),
                add(clock(20, 0), -DAY_MILLIS),
            ),
            (too_early, clock(18, 30)),
        ] {
            let progress = RunSchedule::build(&start(planned(), 3, at), now);
            assert_eq!(progress.steps[2].state, Current);
            assert_eq!(progress.steps[2].begins, expected);
        }
        let run = start(planned(), 5, now);
        let run = RunUpdate::finish(
            run,
            Timestamp {
                unix_millis: i64::MAX,
            },
        )
        .unwrap();
        let progress = RunSchedule::build(&run, now);
        assert_eq!(progress.state, RunState::Finished);
        assert_eq!(progress.hold_until, clock(20, 0));
    }
}
