//! Creates the plan of a run.

use jiff::civil::Date;

use crate::{
    routine::Routine,
    run::RunPlan,
    run_plan_codec::RunPlanCodec,
    task::{DueTime, TimeZoneProblem},
    time_zone_conversion::TimeZoneConversion,
};

/// Creates a plan from what the routine says now.
#[derive(Debug)]
pub struct RunPlanFactory;

impl RunPlanFactory {
    pub fn create(routine: &Routine, day: Date) -> Result<RunPlan, TimeZoneProblem> {
        let goal = DueTime {
            time: routine.goal_time,
            time_zone: routine.time_zone.clone(),
        };
        let goal = TimeZoneConversion::to_timestamp(day, &goal)?;
        Ok(RunPlan {
            plan_id: RunPlanCodec::identify(&routine.steps, goal),
            steps: routine.steps.clone(),
            goal,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        routine::test_data::{evening, evening_steps},
        run::test_data::{DAY, clock},
    };

    #[test]
    fn the_plan_has_the_steps_and_the_goal_of_the_day() {
        let plan = RunPlanFactory::create(&evening(), DAY).unwrap();
        assert_eq!(plan.steps, evening_steps());
        assert_eq!(plan.goal, clock(20, 0));
        let nowhere = Routine {
            time_zone: "Nowhere".into(),
            ..evening()
        };
        assert!(RunPlanFactory::create(&nowhere, DAY).is_err());
    }
}
