//! While which routines a member is not to be disturbed.

use crate::{
    household::Timestamp,
    reminder::TimeSpan,
    run::{RoutineDay, RunState},
};

const MINUTE: i64 = 60_000;

/// If nobody says that a routine is over, it holds nothing back for longer
/// than this after its goal.
const LONGEST_DELAY: i64 = 2 * 60 * MINUTE;

/// Finds the times of the routines that hold reminders back.
#[derive(Debug)]
pub(crate) struct RoutineSpans;

impl RoutineSpans {
    /// In order. Routines that overlap or follow each other are one span.
    pub fn list(routines: &[RoutineDay], now: Timestamp) -> Vec<TimeSpan> {
        let mut spans: Vec<_> = routines
            .iter()
            .filter_map(|day| find_span(day, now))
            .collect();
        spans.sort_by_key(|span| span.begins);
        let mut joined: Vec<TimeSpan> = Vec::new();
        for span in spans {
            match joined.last_mut().filter(|last| span.begins <= last.ends) {
                Some(last) => last.ends = last.ends.max(span.ends),
                None => joined.push(span),
            }
        }
        joined
    }
}

fn find_span(day: &RoutineDay, now: Timestamp) -> Option<TimeSpan> {
    let progress = &day.progress;
    // Beginning late does not let go what is held back since the planned time.
    let begins = progress.steps.first()?.begins;
    // The goal and the steps are those of the run: the routine may have
    // another time by now.
    let steps = progress.steps.iter();
    let minutes: i64 = steps.map(|step| i64::from(step.step.minutes)).sum();
    let planned = Timestamp {
        unix_millis: progress.goal.unix_millis.saturating_sub(minutes * MINUTE),
    };
    let begins = begins.min(planned);
    let latest = Timestamp {
        unix_millis: progress.goal.unix_millis.saturating_add(LONGEST_DELAY),
    };
    let ends = match progress.state {
        RunState::Planned | RunState::Running => progress.hold_until,
        // The clock it was finished with may be wrong.
        RunState::Finished => progress.hold_until.min(now),
        RunState::Skipped => return None,
    };
    let ends = ends.min(latest);
    (day.planned.routine.holds_back && begins < ends).then_some(TimeSpan { begins, ends })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        household::StepId,
        routine::{PlannedRoutine, RoutineTimes, test_data::evening},
        routine_schedule::RoutineSchedule,
        run::{
            RoutineRun,
            test_data::{DAY, clock, planned, step_id},
        },
        run_schedule::RunSchedule,
        run_update::RunUpdate,
    };

    /// The evening of the design, from 17:20 to 20:00.
    fn day(run: &RoutineRun, now: Timestamp) -> RoutineDay {
        let routine = evening();
        let times = RoutineTimes {
            goal_time: routine.goal_time,
            time_zone: routine.time_zone.clone(),
            steps: routine.steps.clone(),
        };
        RoutineDay {
            planned: PlannedRoutine {
                routine,
                day: DAY,
                steps: RoutineSchedule::plan(&times, DAY).unwrap(),
            },
            progress: RunSchedule::build(run, now),
        }
    }

    fn list(run: &RoutineRun, now: Timestamp) -> Vec<TimeSpan> {
        RoutineSpans::list(&[day(run, now)], now)
    }

    fn span(begins: Timestamp, ends: Timestamp) -> TimeSpan {
        TimeSpan { begins, ends }
    }

    fn start(run: RoutineRun, step: StepId, at: Timestamp) -> RoutineRun {
        RunUpdate::start_step(run, step, at).unwrap()
    }

    #[test]
    fn without_a_tap_it_lasts_as_planned() {
        let expected = [span(clock(17, 20), clock(20, 0))];
        for now in [clock(12, 0), clock(19, 0), clock(23, 0)] {
            assert_eq!(list(&planned(), now), expected);
        }
    }

    #[test]
    fn it_begins_early_but_never_late() {
        for (at, expected) in [
            (clock(17, 0), span(clock(17, 0), clock(19, 40))),
            (clock(17, 50), span(clock(17, 20), clock(20, 30))),
        ] {
            let run = start(planned(), step_id(1), at);
            assert_eq!(list(&run, clock(18, 0)), [expected]);
        }
    }

    #[test]
    fn a_run_with_another_goal_lasts_no_longer() {
        let mut run = planned();
        run.plan.goal = clock(23, 30);
        assert_eq!(
            list(&run, clock(18, 0)),
            [span(clock(20, 50), clock(23, 30))]
        );
    }

    #[test]
    fn two_hours_after_the_goal_it_lets_go() {
        for (minutes, expected) in [(119, clock(21, 59)), (180, clock(22, 0))] {
            let run = RunUpdate::extend_step(planned(), step_id(3), minutes).unwrap();
            let spans = list(&run, clock(18, 0));
            assert_eq!(spans, [span(clock(17, 20), expected)]);
        }
    }

    #[test]
    fn it_ends_when_somebody_finishes_and_never_begins_if_it_is_skipped() {
        let run = start(planned(), step_id(1), clock(17, 20));
        let finished = RunUpdate::finish(run.clone(), clock(18, 30)).unwrap();
        let spans = list(&finished, clock(19, 0));
        assert_eq!(spans, [span(clock(17, 20), clock(18, 30))]);
        // The clock of the other phone is far off.
        let finished = RunUpdate::finish(run, clock(23, 0)).unwrap();
        let spans = list(&finished, clock(19, 0));
        assert_eq!(spans, [span(clock(17, 20), clock(19, 0))]);
        assert_eq!(list(&finished, clock(17, 20)), []);
        assert_eq!(list(&RunUpdate::skip(planned()), clock(18, 0)), []);
    }

    #[test]
    fn only_routines_that_are_to_be_quiet_count() {
        let mut day = day(&planned(), clock(12, 0));
        day.planned.routine.holds_back = false;
        assert_eq!(RoutineSpans::list(&[day], clock(12, 0)), []);
    }

    #[test]
    fn routines_that_touch_are_one_span() {
        let now = clock(12, 0);
        let moved = |minutes: i64| {
            let mut day = day(&planned(), now);
            let move_by = |at: &mut Timestamp| at.unix_millis += minutes * 60_000;
            move_by(&mut day.planned.steps[0].begins);
            move_by(&mut day.progress.steps[0].begins);
            move_by(&mut day.progress.goal);
            move_by(&mut day.progress.hold_until);
            day
        };
        let usual = moved(0);
        for (minutes, expected) in [
            (160, vec![span(clock(17, 20), clock(22, 40))]),
            (
                161,
                vec![
                    span(clock(17, 20), clock(20, 0)),
                    span(clock(20, 1), clock(22, 41)),
                ],
            ),
        ] {
            let days = [moved(minutes), usual.clone()];
            assert_eq!(RoutineSpans::list(&days, now), expected);
        }
        // One lies within the other.
        let mut within = moved(60);
        within.progress.hold_until = clock(19, 0);
        let expected = [span(clock(17, 20), clock(20, 0))];
        assert_eq!(RoutineSpans::list(&[usual, within], now), expected);
    }
}
