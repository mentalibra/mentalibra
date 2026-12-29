//! Which routines a member has around today.

use jiff::{ToSpan, civil::Date};

use crate::{
    household::MemberId,
    local_time::LocalTime,
    routine::{PlannedRoutine, Routine, RoutineTimes},
    routine_schedule::RoutineSchedule,
    time_zone_conversion::TimeZoneConversion,
};

/// Weekdays come back after so many days.
const WEEK: i32 = 7;

/// Collects the days on which routines take place, with their plan.
#[derive(Debug)]
pub struct RoutineDays;

impl RoutineDays {
    /// Those of yesterday, today and tomorrow, and the next one after that:
    /// otherwise no alarm would be set for Monday on a Friday evening.
    pub fn list(
        routines: &[Routine],
        member_id: MemberId,
        local_time: &LocalTime,
    ) -> Vec<PlannedRoutine> {
        let mine = routines.iter();
        let mine = mine.filter(|routine| routine.member_ids.contains(&member_id));
        mine.flat_map(|routine| {
            let days = list_days(routine, local_time).into_iter();
            days.filter_map(|day| plan_day(routine, day))
        })
        .collect()
    }
}

fn list_days(routine: &Routine, local_time: &LocalTime) -> Vec<Date> {
    // It may be another day already where the routine belongs.
    let Ok(today) = TimeZoneConversion::to_date(local_time.now, &routine.time_zone) else {
        return Vec::new();
    };
    let takes_place = |day: &Date| RoutineSchedule::takes_place(routine, *day);
    let tomorrow = today.saturating_add(1.day());
    let around = [today.saturating_sub(1.day()), today, tomorrow];
    let after = routine.paused_until.unwrap_or(tomorrow).max(tomorrow);
    let later = (1..=WEEK).map(|days| after.saturating_add(days.days()));
    around
        .into_iter()
        .filter(takes_place)
        .chain(later.filter(takes_place).take(1))
        .collect()
}

fn plan_day(routine: &Routine, day: Date) -> Option<PlannedRoutine> {
    let times = RoutineTimes {
        goal_time: routine.goal_time,
        time_zone: routine.time_zone.clone(),
        steps: routine.steps.clone(),
    };
    Some(PlannedRoutine {
        routine: routine.clone(),
        day,
        steps: RoutineSchedule::plan(&times, day).ok()?,
    })
}

#[cfg(test)]
mod tests {
    use jiff::civil::{Weekday, date};

    use super::*;
    use crate::{household::Timestamp, routine::test_data::evening};

    const ME: MemberId = MemberId::from_bytes([1; 16]);

    /// Friday, January 8, 2027.
    fn friday() -> LocalTime {
        local("2027-01-08T12:00Z")
    }

    fn local(now: &str) -> LocalTime {
        let now: jiff::Timestamp = now.parse().unwrap();
        LocalTime {
            now: Timestamp {
                unix_millis: now.as_millisecond(),
            },
            today: date(2027, 1, 8),
            time_zone: "Europe/Berlin".into(),
        }
    }

    fn days(routine: Routine, local_time: &LocalTime) -> Vec<Date> {
        let planned = RoutineDays::list(&[routine], ME, local_time).into_iter();
        planned.map(|planned| planned.day).collect()
    }

    #[test]
    fn the_days_around_today_and_the_next_one_are_planned() {
        let expected = [7, 8, 9, 10].map(|day| date(2027, 1, day));
        assert_eq!(days(evening(), &friday()), expected);
        let planned = RoutineDays::list(&[evening()], ME, &friday());
        assert_eq!(planned[0].routine, evening());
        assert_eq!(planned[0].steps.len(), 5);
    }

    #[test]
    fn on_friday_the_next_one_on_monday_is_known() {
        let on = |weekdays: &[Weekday]| Routine {
            weekdays: weekdays.into(),
            ..evening()
        };
        let school = [Weekday::Monday, Weekday::Thursday, Weekday::Friday];
        let expected = [7, 8, 11].map(|day| date(2027, 1, day));
        assert_eq!(days(on(&school), &friday()), expected);
        // Once a week, a week after tomorrow.
        let expected = [date(2027, 1, 9), date(2027, 1, 16)];
        assert_eq!(days(on(&[Weekday::Saturday]), &friday()), expected);
    }

    #[test]
    fn the_first_one_after_a_long_pause_is_known() {
        let paused = |last_day| Routine {
            paused_until: Some(last_day),
            ..evening()
        };
        let long = paused(date(2027, 2, 10));
        assert_eq!(days(long, &friday()), [date(2027, 2, 11)]);
        let over = paused(date(2027, 1, 7));
        let expected = [8, 9, 10].map(|day| date(2027, 1, day));
        assert_eq!(days(over, &friday()), expected);
    }

    #[test]
    fn the_day_is_the_one_where_the_routine_belongs() {
        let far = Routine {
            time_zone: "Pacific/Auckland".into(),
            ..evening()
        };
        let expected = [8, 9, 10, 11].map(|day| date(2027, 1, day));
        assert_eq!(days(far, &friday()), expected);
    }

    #[test]
    fn what_is_not_mine_or_cannot_be_calculated_is_left_out() {
        let others = MemberId::from_bytes([2; 16]);
        assert_eq!(RoutineDays::list(&[evening()], others, &friday()), []);
        let lost = Routine {
            time_zone: "Nowhere/Land".into(),
            ..evening()
        };
        assert_eq!(days(lost, &friday()), []);
    }
}
