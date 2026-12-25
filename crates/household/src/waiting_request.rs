//! The one join request that waits for a decision.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mentalibra_core::household::JoinRequest;

use crate::household_invitation_rules::HouseholdInvitationPurpose;

/// A join request with the invitation it answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingJoin {
    /// Tells this request from earlier ones, so that a late tap on a button
    /// never decides about somebody else.
    pub request_id: u32,
    pub request: JoinRequest,
    pub purpose: HouseholdInvitationPurpose,
}

/// Another request waits already.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Busy;

#[derive(Debug, Default)]
struct State {
    last_id: u32,
    waiting: Option<WaitingJoin>,
}

/// Holds the waiting request, only in memory. Clones share it.
#[derive(Debug, Clone, Default)]
pub struct WaitingRequest {
    state: Arc<Mutex<State>>,
}

impl WaitingRequest {
    /// Keeps the request until somebody decides.
    pub fn hold(
        &self,
        request: JoinRequest,
        purpose: HouseholdInvitationPurpose,
    ) -> Result<WaitingJoin, Busy> {
        let mut state = self.state();
        if state.waiting.is_some() {
            return Err(Busy);
        }
        state.last_id += 1;
        let waiting = WaitingJoin {
            request_id: state.last_id,
            request,
            purpose,
        };
        state.waiting = Some(waiting.clone());
        Ok(waiting)
    }

    /// The request with this identifier, if it still waits.
    pub fn read(&self, request_id: u32) -> Option<WaitingJoin> {
        self.state()
            .waiting
            .clone()
            .filter(|waiting| waiting.request_id == request_id)
    }

    /// Forgets the request, so that another one may come.
    pub fn clear(&self) {
        self.state().waiting = None;
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::household::DevicePublicKeys;

    use super::*;

    fn request(name: &str) -> JoinRequest {
        JoinRequest {
            device_name: name.into(),
            public_keys: DevicePublicKeys {
                endpoint: [1; 32],
                sealing: [2; 32],
            },
            consent: [0; 64],
        }
    }

    #[test]
    fn only_one_request_waits_at_a_time() {
        let waiting = WaitingRequest::default();
        let hold = |name| waiting.hold(request(name), HouseholdInvitationPurpose::OwnDevice);
        let first = hold("Laptop").unwrap();
        assert_eq!(hold("Tablet"), Err(Busy));
        assert_eq!(waiting.read(first.request_id), Some(first.clone()));

        waiting.clear();
        assert_eq!(waiting.read(first.request_id), None);
        let second = hold("Tablet").unwrap();
        assert_eq!(second.request.device_name, "Tablet");
        assert_eq!(waiting.clone().read(second.request_id), Some(second));
        assert_eq!(waiting.read(first.request_id), None, "an old button");
    }
}
