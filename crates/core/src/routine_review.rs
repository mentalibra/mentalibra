//! What several runs say about the plan of a routine.

use jiff::{ToSpan, civil::Date};

use crate::{
    household::Timestamp,
    local_time::LocalTime,
    routine::{Routine, RoutineStep, RoutineSuggestion, RoutineTimes},
    routine_rules::RoutineRules,
    routine_schedule::RoutineSchedule,
    run::{BegunStep, RoutineRun, RunState},
    run_rules::RunRules,
    run_schedule::RunSchedule,
};

const MINUTE: i64 = 60_000;

/// Fewer than that may be chance.
const FEWEST_RUNS: usize = 4;

/// Suggestions are given in steps of so many minutes.
const PRECISION: i64 = 5;

/// A longer step is worth a word above so many minutes.
const LONGER_MINUTES: i64 = 10;

/// A later start is worth a word from so many minutes on.
const LATER_MINUTES: i64 = 15;

/// How long nothing is suggested after somebody declined.
const QUIET_DAYS: i32 = 28;

/// Compares what happened with what the routine says now: whoever has already
/// adjusted it does not hear the same again. It counts nothing against anybody
/// and only looks at what usually happens.
#[derive(Debug)]
pub struct RoutineReview;

impl RoutineReview {
    /// The one change that would help most, if there is any. Runs of other
    /// routines are passed over.
    pub fn find(
        routine: &Routine,
        runs: &[RoutineRun],
        local_time: &LocalTime,
    ) -> Option<RoutineSuggestion> {
        // Two versions of the steps come first, they ask something already.
        let is_quiet = is_quiet(routine, local_time.today) || !routine.other_steps.is_empty();
        if is_quiet || !RoutineRules::is_readable(routine) {
            return None;
        }
        let runs = runs.iter();
        let runs: Vec<_> = runs
            .filter(|run| run.key.routine_id == routine.routine_id)
            .collect();
        let steps = routine.steps.iter();
        let longer = steps.filter_map(|step| find_longer(routine, step, &runs, local_time.now));
        let suggestions = longer.chain(find_later(routine, &runs, local_time.now));
        let (_, suggestion) = suggestions.max_by_key(|(minutes, _)| *minutes)?;
        Some(suggestion)
    }
}

/// Both ways, so that a clock that was wrong does not silence it for ever.
fn is_quiet(routine: &Routine, today: Date) -> bool {
    routine.declined_on.is_some_and(|declined_on| {
        let days = today.since(declined_on).map(|span| span.get_days());
        days.is_ok_and(|days| days.abs() < QUIET_DAYS)
    })
}

/// How much longer the step usually takes, and what to do about it.
fn find_longer(
    routine: &Routine,
    step: &RoutineStep,
    runs: &[&RoutineRun],
    now: Timestamp,
) -> Option<(i64, RoutineSuggestion)> {
    let measured = runs.iter().filter_map(|run| measure(run, step, now));
    let usual = find_median(measured.collect())?;
    let planned = i64::from(step.minutes);
    let is_longer = usual - planned > LONGER_MINUTES && usual * 4 > planned * 5;
    let minutes = u16::try_from(round(usual)).ok()?;
    let mut steps = routine.steps.clone();
    for changed in steps.iter_mut().filter(|it| it.step_id == step.step_id) {
        changed.minutes = minutes;
    }
    // Nobody could save a step of half a day.
    let is_possible = is_longer && RoutineRules::check_times(&steps).is_ok();
    let step_id = step.step_id;
    let suggestion = RoutineSuggestion::LongerStep { step_id, minutes };
    is_possible.then_some((usual - planned, suggestion))
}

/// How much later it usually begins, and what to do about it.
fn find_later(
    routine: &Routine,
    runs: &[&RoutineRun],
    now: Timestamp,
) -> Option<(i64, RoutineSuggestion)> {
    let times = RoutineTimes {
        goal_time: routine.goal_time,
        time_zone: routine.time_zone.clone(),
        steps: routine.steps.clone(),
    };
    let delays = runs.iter().filter_map(|run| {
        let begun = find_begun(run, run.plan.steps.first()?, now)?;
        let planned = RoutineSchedule::plan(&times, run.key.day).ok()?;
        Some(minutes_between(planned.first()?.begins, begun))
    });
    let usual = find_median(delays.collect())?;
    let minutes = round(usual);
    // On the next day it would be another routine.
    let goal_time = routine.goal_time.checked_add(minutes.minutes()).ok()?;
    let suggestion = RoutineSuggestion::LaterStart { minutes, goal_time };
    (usual >= LATER_MINUTES).then_some((usual, suggestion))
}

/// How many minutes the step took. Only known if somebody tapped at its
/// beginning and at its end.
fn measure(run: &RoutineRun, step: &RoutineStep, now: Timestamp) -> Option<i64> {
    let mut steps = run.plan.steps.iter();
    let step = steps.find(|it| it.step_id == step.step_id)?;
    let begun = find_begun(run, step, now)?;
    let next = steps.next().and_then(|next| find_begun(run, next, now));
    let ends = next.or_else(|| find_finish(run, step, now))?;
    Some(minutes_between(begun, ends)).filter(|minutes| *minutes > 0)
}

fn find_begun(run: &RoutineRun, step: &RoutineStep, now: Timestamp) -> Option<Timestamp> {
    let mut begun = run.begun.iter();
    let begun = begun.find(|begun| begun.step_id == step.step_id)?;
    read_clock(run, begun, now)
}

/// When it was over during this step.
fn find_finish(run: &RoutineRun, step: &RoutineStep, now: Timestamp) -> Option<Timestamp> {
    let is_finished = RunSchedule::build(run, now).state == RunState::Finished;
    let finished = run.finished.as_ref().filter(|_| is_finished)?;
    (finished.step_id == step.step_id).then(|| read_clock(run, finished, now))?
}

/// With another plan in view, another step came next.
fn read_clock(run: &RoutineRun, begun: &BegunStep, now: Timestamp) -> Option<Timestamp> {
    let is_known = begun.plan_id == run.plan.plan_id;
    (is_known && RunRules::is_possible_tap(&run.plan, begun.at, now)).then_some(begun.at)
}

fn minutes_between(from: Timestamp, until: Timestamp) -> i64 {
    until.unix_millis.saturating_sub(from.unix_millis) / MINUTE
}

/// A single evening on which everything went differently does not change it.
fn find_median(mut values: Vec<i64>) -> Option<i64> {
    values.sort_unstable();
    let middle = values.len() / 2;
    let upper = *values.get(middle)?;
    let lower = if values.len().is_multiple_of(2) {
        values[middle - 1]
    } else {
        upper
    };
    let is_enough = values.len() >= FEWEST_RUNS;
    is_enough.then(|| i64::midpoint(lower, upper))
}

fn round(minutes: i64) -> i64 {
    (minutes + PRECISION / 2).div_euclid(PRECISION) * PRECISION
}

#[cfg(test)]
mod tests {
    use jiff::civil::{Time, date, time};

    use super::*;
    use crate::{
        household::{PlanId, RoutineId},
        reminder::test_data::moment,
        routine::test_data::{ZONE, evening, step},
        run::{RunKey, test_data::step_id},
        run_plan_factory::RunPlanFactory,
        run_update::RunUpdate,
    };

    const TODAY: Date = date(2027, 1, 20);

    /// In the evening of the same days that `went` tells about.
    fn here() -> LocalTime {
        LocalTime {
            now: moment(TODAY, 23, 0),
            today: TODAY,
            time_zone: ZONE.into(),
        }
    }

    /// The run of one day with the times at which the steps began, and when it
    /// was over.
    fn went(
        routine: &Routine,
        day: i8,
        begun: &[(u8, i8, i8)],
        over: Option<(i8, i8)>,
    ) -> RoutineRun {
        let day = date(2027, 1, day);
        let mut run = RoutineRun {
            key: RunKey {
                routine_id: routine.routine_id,
                day,
            },
            plan: RunPlanFactory::create(routine, day).unwrap(),
            begun: Vec::new(),
            extensions: Vec::new(),
            finished: None,
            is_skipped: false,
        };
        for (number, hour, minute) in begun {
            let at = moment(day, *hour, *minute);
            run = RunUpdate::start_step(run, step_id(*number), at).unwrap();
        }
        match over {
            Some((hour, minute)) => RunUpdate::finish(run, moment(day, hour, minute)).unwrap(),
            None => run,
        }
    }

    /// Dinner began at 17:50 as planned and took so many minutes.
    fn dinner(day: i8, minutes: i8) -> RoutineRun {
        // From ten to six on, without counting further than a byte.
        let later = minutes - 10;
        let (hour, minute) = (18 + later.div_euclid(60), later.rem_euclid(60));
        went(
            &evening(),
            day,
            &[(1, 17, 20), (2, 17, 50), (3, hour, minute)],
            None,
        )
    }

    fn dinners(minutes: &[i8]) -> Vec<RoutineRun> {
        let runs = (1..).zip(minutes);
        runs.map(|(day, minutes)| dinner(day, *minutes)).collect()
    }

    fn find(runs: &[RoutineRun]) -> Option<RoutineSuggestion> {
        RoutineReview::find(&evening(), runs, &here())
    }

    const fn longer(number: u8, minutes: u16) -> Option<RoutineSuggestion> {
        let step_id = step_id(number);
        Some(RoutineSuggestion::LongerStep { step_id, minutes })
    }

    const fn later(minutes: i64, goal_time: Time) -> Option<RoutineSuggestion> {
        Some(RoutineSuggestion::LaterStart { minutes, goal_time })
    }

    #[test]
    fn a_step_that_usually_takes_longer_gets_more_time() {
        assert_eq!(find(&dinners(&[55, 55, 55, 55])), longer(2, 55));
        assert_eq!(find(&dinners(&[55, 55, 55])), None);
        let mut runs = dinners(&[55; 4]);
        runs[0].key.routine_id = RoutineId::from_bytes([41; 16]);
        assert_eq!(find(&runs), None, "that was another routine");
        assert_eq!(find(&[]), None);
    }

    #[test]
    fn one_odd_evening_changes_nothing() {
        assert_eq!(find(&dinners(&[40, 40, 41, 120])), None);
        assert_eq!(find(&dinners(&[120, 40, 40, 40, 120])), None);
        // Between 50 and 58 there is 54.
        assert_eq!(find(&dinners(&[58, 40, 120, 50])), longer(2, 55));
        assert_eq!(find(&dinners(&[58, 40, 120, 40, 63])), longer(2, 60));
    }

    #[test]
    fn a_few_minutes_more_are_not_worth_a_word() {
        assert_eq!(find(&dinners(&[50; 4])), None);
        assert_eq!(find(&dinners(&[51; 4])), longer(2, 50));
        // A long step has to take a quarter longer.
        let mut routine = evening();
        routine.steps = vec![step(1, "Hike", 60), step(2, "Rest", 10)];
        let hikes = |minute| {
            let begun = [(1, 18, 50), (2, 20, minute)];
            let runs = (1..5).map(|day| went(&routine, day, &begun, None));
            RoutineReview::find(&routine, &runs.collect::<Vec<_>>(), &here())
        };
        assert_eq!(hikes(5), None);
        assert_eq!(hikes(6), longer(1, 75));
        // Twice as long, but only by ten minutes.
        routine.steps = vec![step(1, "Set the table", 10), step(2, "Eat", 40)];
        let begun = |minute| [(1, 19, 10), (2, 19, minute)];
        let meals = |minute| {
            let runs = (1..5).map(|day| went(&routine, day, &begun(minute), None));
            RoutineReview::find(&routine, &runs.collect::<Vec<_>>(), &here())
        };
        assert_eq!(meals(30), None);
        assert_eq!(meals(31), longer(1, 20));
    }

    #[test]
    fn only_the_step_itself_gets_more_time() {
        let mut routine = evening();
        // If all of them took as long as the hike, it would be too much.
        let rests = (2..8).map(|number| step(number, "Rest", 10));
        routine.steps = [step(1, "Hike", 60)].into_iter().chain(rests).collect();
        let begun = [(1, 18, 0), (2, 20, 0)];
        let runs = (1..5).map(|day| went(&routine, day, &begun, None));
        let found = RoutineReview::find(&routine, &runs.collect::<Vec<_>>(), &here());
        assert_eq!(found, longer(1, 120));
    }

    #[test]
    fn the_last_step_ends_when_somebody_finishes() {
        let begun = [(5, 19, 30)];
        let read = |over| (1..5).map(move |day| went(&evening(), day, &begun, over));
        let runs: Vec<_> = read(Some((20, 20))).collect();
        assert_eq!(find(&runs), longer(5, 50));
        assert_eq!(find(&read(None).collect::<Vec<_>>()), None);
        // Somebody went on after that, so it was not over yet.
        let begun = [(4, 19, 0)];
        let runs = (1..5).map(|day| {
            let run = went(&evening(), day, &begun, Some((20, 0)));
            RunUpdate::start_step(run, step_id(5), moment(date(2027, 1, day), 19, 30)).unwrap()
        });
        assert_eq!(find(&runs.collect::<Vec<_>>()), None);
        // Finished in the next step, and that one never began.
        let runs = (1..5).map(|day| {
            let mut run = went(&evening(), day, &begun, Some((20, 0)));
            run.finished.as_mut().unwrap().step_id = step_id(5);
            run
        });
        assert_eq!(find(&runs.collect::<Vec<_>>()), None);
    }

    #[test]
    fn only_what_was_tapped_at_both_ends_is_measured() {
        // Nobody knows when dinner was over.
        let begun = [(1, 17, 20), (2, 17, 50), (4, 19, 30)];
        let runs: Vec<_> = (1..5)
            .map(|day| went(&evening(), day, &begun, None))
            .collect();
        assert_eq!(find(&runs), None);
        // The clocks of two phones do not fit together.
        let begun = [(2, 18, 0), (3, 17, 0)];
        let runs: Vec<_> = (1..5)
            .map(|day| went(&evening(), day, &begun, None))
            .collect();
        assert_eq!(find(&runs), None);
        // Tapped twice at once, because nobody had tapped in time.
        let runs = dinners(&[55, 55, 55, 55, 0, 0, 0, 0]);
        assert_eq!(find(&runs), longer(2, 55));
    }

    #[test]
    fn what_a_strange_device_wrote_does_not_count() {
        let runs = dinners(&[55; 4]);
        for change in [
            |run: &mut RoutineRun| {
                run.begun[2].at = Timestamp {
                    unix_millis: i64::MAX,
                }
            },
            |run: &mut RoutineRun| {
                run.begun[1].at = Timestamp {
                    unix_millis: i64::MIN,
                }
            },
            |run: &mut RoutineRun| run.begun[1].plan_id = PlanId::from_bytes([8; 16]),
        ] {
            let mut runs = runs.clone();
            change(&mut runs[0]);
            assert_eq!(find(&runs), None);
        }
        // More than a step can have.
        let begun = [(1, 0, 10), (2, 17, 50)];
        let runs: Vec<_> = (1..5)
            .map(|day| went(&evening(), day, &begun, None))
            .collect();
        assert_eq!(find(&runs), None);
    }

    #[test]
    fn a_later_start_moves_the_goal() {
        let start = |hour, minute| {
            let runs = (1..5).map(|day| went(&evening(), day, &[(1, hour, minute)], None));
            find(&runs.collect::<Vec<_>>())
        };
        assert_eq!(start(17, 45), later(25, time(20, 25, 0, 0)));
        assert_eq!(start(17, 47), later(25, time(20, 25, 0, 0)));
        assert_eq!(start(17, 48), later(30, time(20, 30, 0, 0)));
        assert_eq!(start(17, 35), later(15, time(20, 15, 0, 0)));
        assert_eq!(start(17, 34), None);
        assert_eq!(start(16, 20), None);
        assert_eq!(start(21, 20), None, "that would be after midnight");
        // Whoever leaves out the first step does not begin later.
        let runs = (1..5).map(|day| went(&evening(), day, &[(2, 18, 30)], None));
        assert_eq!(find(&runs.collect::<Vec<_>>()), None);
    }

    #[test]
    fn whatever_helps_most_comes_first() {
        let evenings = |end: i8| {
            let begun = [(1, 17, 40), (2, 18, 0), (3, 19, end)];
            let runs = (1..5).map(|day| went(&evening(), day, &begun, None));
            find(&runs.collect::<Vec<_>>())
        };
        assert_eq!(evenings(10), longer(2, 70));
        assert_eq!(evenings(0), later(20, time(20, 20, 0, 0)));
    }

    #[test]
    fn a_routine_that_was_adjusted_is_left_alone() {
        let runs = dinners(&[55; 4]);
        let mut routine = evening();
        routine.steps[1].minutes = 55;
        // Everything begins earlier now, so on those days it was late.
        routine.goal_time = time(20, 15, 0, 0);
        assert_eq!(RoutineReview::find(&routine, &runs, &here()), None);
        routine.steps.remove(1);
        routine.goal_time = time(19, 20, 0, 0);
        assert_eq!(RoutineReview::find(&routine, &runs, &here()), None);
    }

    #[test]
    fn nothing_is_said_for_four_weeks_after_no() {
        let runs = dinners(&[55; 4]);
        let ask = |declined_on| {
            let routine = Routine {
                declined_on: Some(declined_on),
                ..evening()
            };
            RoutineReview::find(&routine, &runs, &here()).is_some()
        };
        assert!(!ask(TODAY));
        assert!(!ask(date(2026, 12, 24)));
        assert!(ask(date(2026, 12, 23)));
        // Of a clock that is wrong.
        assert!(!ask(date(2027, 2, 16)));
        assert!(ask(date(2027, 2, 17)));
        assert!(ask(date(2090, 1, 1)));
    }

    #[test]
    fn nothing_is_said_about_a_routine_with_an_open_question() {
        let runs = dinners(&[55; 4]);
        let mut routine = evening();
        routine.other_steps = vec![step(1, "Cook", 20)];
        assert_eq!(RoutineReview::find(&routine, &runs, &here()), None);
        routine.other_steps.clear();
        routine.weekdays.clear();
        assert_eq!(RoutineReview::find(&routine, &runs, &here()), None);
    }
}
