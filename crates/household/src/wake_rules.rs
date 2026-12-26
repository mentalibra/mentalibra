//! Decides how a phone is woken.

use mentalibra_core::wake_endpoint::CurrentWakeEndpoint;

use crate::{dialog::WakeState, push_provider::PushState};

/// Decides about the push service of this phone.
#[derive(Debug)]
pub struct WakeRules;

impl WakeRules {
    /// Whether the chosen app is still installed.
    pub fn has_distributor(push: &PushState, distributor_id: &str) -> bool {
        let mut distributors = push.distributors.iter();
        distributors.any(|distributor| distributor.distributor_id == distributor_id)
    }

    /// `own` is what the other devices know.
    pub fn decide_state(push: &PushState, own: Option<&CurrentWakeEndpoint>) -> WakeState {
        let Some(chosen) = &push.chosen_distributor_id else {
            return WakeState::PeriodicOnly;
        };
        if !Self::has_distributor(push, chosen) {
            WakeState::DistributorMissing
        } else if own.is_some_and(|endpoint| endpoint.url.is_some()) {
            WakeState::On
        } else {
            WakeState::Registering
        }
    }

    /// Whether the others know an address that does not work any more.
    pub fn is_abandoned(push: &PushState, own: Option<&CurrentWakeEndpoint>) -> bool {
        let is_known = own.is_some_and(|endpoint| endpoint.url.is_some());
        let state = Self::decide_state(push, own);
        is_known
            && matches!(
                state,
                WakeState::PeriodicOnly | WakeState::DistributorMissing
            )
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::household::DeviceId;

    use super::*;
    use crate::push_provider::Distributor;

    fn push(chosen: Option<&str>) -> PushState {
        PushState {
            chosen_distributor_id: chosen.map(str::to_owned),
            distributors: vec![Distributor {
                distributor_id: "ntfy".into(),
                name: "ntfy".into(),
            }],
        }
    }

    fn endpoint(url: Option<&str>) -> CurrentWakeEndpoint {
        CurrentWakeEndpoint {
            device_id: DeviceId::from_bytes([1; 16]),
            url: url.map(str::to_owned),
            number: 1,
        }
    }

    #[test]
    fn the_state_follows_from_the_app_and_the_address() {
        use WakeState::*;
        let known = endpoint(Some("https://push.example/"));
        let taken_back = endpoint(None);
        for (chosen, own, state, is_abandoned) in [
            (None, None, PeriodicOnly, false),
            (None, Some(&taken_back), PeriodicOnly, false),
            (None, Some(&known), PeriodicOnly, true),
            (Some("ntfy"), None, Registering, false),
            (Some("ntfy"), Some(&taken_back), Registering, false),
            (Some("ntfy"), Some(&known), On, false),
            (Some("gone"), Some(&known), DistributorMissing, true),
            (Some("gone"), None, DistributorMissing, false),
        ] {
            let push = push(chosen);
            assert_eq!(WakeRules::decide_state(&push, own), state);
            assert_eq!(WakeRules::is_abandoned(&push, own), is_abandoned);
        }
    }
}
