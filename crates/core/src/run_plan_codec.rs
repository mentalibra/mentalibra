//! The stored form of the plan of a run.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    event_time_codec::{from_json, to_json},
    household::{PlanId, Timestamp},
    routine::RoutineStep,
    routine_steps_codec::RoutineStepsCodec,
    run::RunPlan,
};

/// Writes a plan as one JSON text and names it after what it says.
#[derive(Debug)]
pub(crate) struct RunPlanCodec;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredPlan {
    /// As the routine stores them.
    steps: String,
    goal: i64,
}

impl RunPlanCodec {
    pub fn encode(plan: &RunPlan) -> String {
        write(&plan.steps, plan.goal)
    }

    pub fn decode(text: &str) -> Option<RunPlan> {
        let stored: StoredPlan = from_json(text)?;
        let steps = RoutineStepsCodec::decode(&stored.steps)?;
        let goal = Timestamp {
            unix_millis: stored.goal,
        };
        Some(RunPlan {
            plan_id: Self::identify(&steps, goal),
            steps,
            goal,
        })
    }

    pub fn identify(steps: &[RoutineStep], goal: Timestamp) -> PlanId {
        let hash = Sha256::digest(write(steps, goal));
        let mut plan_id = [0; 16];
        plan_id.copy_from_slice(&hash[..16]);
        PlanId::from_bytes(plan_id)
    }
}

fn write(steps: &[RoutineStep], goal: Timestamp) -> String {
    to_json(&StoredPlan {
        steps: RoutineStepsCodec::encode(steps),
        goal: goal.unix_millis,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::test_data::planned;

    #[test]
    fn a_plan_is_read_as_it_was_written() {
        let plan = planned().plan;
        assert_eq!(
            RunPlanCodec::decode(&RunPlanCodec::encode(&plan)),
            Some(plan)
        );
        assert_eq!(RunPlanCodec::decode(r#"{"steps":"?","goal":1}"#), None);
    }

    #[test]
    fn only_the_same_plan_has_the_same_name() {
        let plan = planned().plan;
        let identify = RunPlanCodec::identify;
        assert_eq!(identify(&plan.steps, plan.goal), plan.plan_id);
        assert_ne!(identify(&plan.steps[1..], plan.goal), plan.plan_id);
        let other_goal = Timestamp { unix_millis: 0 };
        assert_ne!(identify(&plan.steps, other_goal), plan.plan_id);
    }
}
