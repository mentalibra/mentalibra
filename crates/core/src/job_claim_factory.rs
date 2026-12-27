//! Creating a claim on a job.

use crate::{
    household::{DeviceId, Timestamp},
    job::JobClaim,
    job_rules::CLAIM_MILLIS,
};

/// Creates the record that a device works on a job from now on.
#[derive(Debug)]
pub struct JobClaimFactory;

impl JobClaimFactory {
    pub const fn create(device_id: DeviceId, now: Timestamp) -> JobClaim {
        JobClaim {
            device_id,
            claimed_at: now,
            until: Timestamp {
                unix_millis: now.unix_millis.saturating_add(CLAIM_MILLIS),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::test_data::*;

    #[test]
    fn a_claim_lasts_ten_minutes() {
        assert_eq!(JobClaimFactory::create(device(1), NOON), claim(1, NOON));
    }
}
