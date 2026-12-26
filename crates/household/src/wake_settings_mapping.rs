//! Turns the push service into what the page shows.

use mentalibra_core::wake_endpoint::CurrentWakeEndpoint;

use crate::{
    dialog::{DistributorSummary, WakeSettings},
    push_provider::{Distributor, PushState},
    wake_rules::WakeRules,
};

impl From<(PushState, Option<CurrentWakeEndpoint>)> for WakeSettings {
    fn from((push, own): (PushState, Option<CurrentWakeEndpoint>)) -> Self {
        Self {
            state: WakeRules::decide_state(&push, own.as_ref()),
            distributors: push.distributors.into_iter().map(Into::into).collect(),
            chosen_distributor_id: push.chosen_distributor_id,
        }
    }
}

impl From<Distributor> for DistributorSummary {
    fn from(distributor: Distributor) -> Self {
        Self {
            distributor_id: distributor.distributor_id,
            name: distributor.name,
        }
    }
}
