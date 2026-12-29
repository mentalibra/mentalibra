//! When a routine takes place and when each step begins.

use jiff::civil::Date;

use crate::{
    household::Timestamp,
    routine::{PlannedStep, Routine, RoutineTimes},
    routine_rules::RoutineRules,
    task::{DueTime, TimeZoneProblem},
    time_zone_conversion::TimeZoneConversion,
};

const MINUTE: i64 = 60_000;

/// Calculates back from the goal.
#[derive(Debug)]
pub struct RoutineSchedule;

impl RoutineSchedule {
    /// The steps in their order. Durations are real time: in the night of a
    /// clock change the goal stays where it is on the wall clock, and no step
    /// gets longer or shorter.
    pub fn plan(times: &RoutineTimes, day: Date) -> Result<Vec<PlannedStep>, TimeZoneProblem> {
        let goal = DueTime {
            time: times.goal_time,
            time_zone: times.time_zone.clone(),
        };
        let mut ends = TimeZoneConversion::to_timestamp(day, &goal)?;
        let mut planned = Vec::new();
        for step in times.steps.iter().rev() {
            let begins = Timestamp {
                unix_millis: ends.unix_millis - i64::from(step.minutes) * MINUTE,
            };
            planned.push(PlannedStep {
                step: step.clone(),
                begins,
                ends,
            });
            ends = begins;
        }
        planned.reverse();
        Ok(planned)
    }

    /// Whether the routine has its goal on this day.
    pub fn takes_place(routine: &Routine, day: Date) -> bool {
        routine.trashed_at.is_none()
            && routine.paused_until.is_none_or(|last_day| last_day < day)
            && routine.weekdays.contains(&day.weekday())
            && RoutineRules::is_readable(routine)
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::{Time, Weekday, date, time};

    use super::*;
    use crate::routine::{
        RoutineStep,
        test_data::{ZONE, evening, evening_steps, step},
    };

    /// When each step begins and the last one ends, on the clock of the zone.
    fn plan_in(zone: &str, day: Date, goal_time: Time, steps: Vec<RoutineStep>) -> Vec<String> {
        let times = RoutineTimes {
            goal_time,
            time_zone: zone.into(),
            steps,
        };
        let planned = RoutineSchedule::plan(&times, day).unwrap();
        for (one, next) in planned.iter().zip(&planned[1..]) {
            assert_eq!(one.ends, next.begins);
        }
        let last = planned.last().unwrap().ends;
        let moments = planned.iter().map(|step| step.begins).chain([last]);
        moments
            .map(|at| {
                let local = TimeZoneConversion::to_datetime(at, zone).unwrap();
                local.strftime("%d %H:%M").to_string()
            })
            .collect()
    }

    #[test]
    fn the_evening_begins_early_enough_for_its_goal() {
        assert_eq!(
            plan_in(ZONE, date(2027, 1, 5), time(20, 0, 0, 0), evening_steps()),
            [
                "05 17:20", "05 17:50", "05 18:30", "05 19:00", "05 19:30", "05 20:00"
            ]
        );
    }

    #[test]
    fn a_routine_may_begin_on_the_evening_before() {
        let steps = vec![step(1, "Pack", 60), step(2, "Drive", 90)];
        assert_eq!(
            plan_in(ZONE, date(2027, 1, 5), time(1, 0, 0, 0), steps),
            ["04 22:30", "04 23:30", "05 01:00"]
        );
    }

    #[test]
    fn durations_stay_true_when_the_clock_changes() {
        let steps = || vec![step(1, "Pack", 60), step(2, "Drive", 60)];
        // The hour from two to three is missing.
        assert_eq!(
            plan_in(ZONE, date(2027, 3, 28), time(4, 0, 0, 0), steps()),
            ["28 01:00", "28 03:00", "28 04:00"]
        );
        // It is there twice.
        assert_eq!(
            plan_in(ZONE, date(2026, 10, 25), time(4, 0, 0, 0), steps()),
            ["25 02:00", "25 03:00", "25 04:00"]
        );
        // A goal in the missing hour moves on, in a doubled one the first counts.
        assert_eq!(
            plan_in(ZONE, date(2027, 3, 28), time(2, 30, 0, 0), steps()),
            ["28 00:30", "28 01:30", "28 03:30"]
        );
        assert_eq!(
            plan_in(ZONE, date(2026, 10, 25), time(2, 30, 0, 0), steps()),
            ["25 00:30", "25 01:30", "25 02:30"]
        );
    }

    #[test]
    fn an_unknown_time_zone_is_a_problem() {
        let times = RoutineTimes {
            goal_time: time(20, 0, 0, 0),
            time_zone: "Nowhere/Land".into(),
            steps: evening_steps(),
        };
        let planned = RoutineSchedule::plan(&times, date(2027, 1, 5));
        assert_eq!(planned, Err(TimeZoneProblem::UnknownTimeZone));
    }

    #[test]
    fn it_takes_place_on_its_weekdays_after_a_pause_and_out_of_the_trash() {
        // A Tuesday.
        let day = date(2027, 1, 5);
        let paused = |last_day| Routine {
            paused_until: Some(last_day),
            ..evening()
        };
        let takes_place = |routine: Routine| RoutineSchedule::takes_place(&routine, day);
        assert!(takes_place(evening()));
        assert!(takes_place(paused(date(2027, 1, 4))));
        assert!(!takes_place(paused(day)));
        assert!(!takes_place(Routine {
            weekdays: vec![Weekday::Monday, Weekday::Wednesday],
            ..evening()
        }));
        assert!(!takes_place(Routine {
            trashed_at: Some(Timestamp { unix_millis: 1 }),
            ..evening()
        }));
        assert!(!takes_place(Routine {
            steps: Vec::new(),
            ..evening()
        }));
    }
}
