//! The one invitation that is open right now, and the request it belongs to.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mentalibra_core::{
    household::{JoinRequest, Timestamp},
    number_comparison::ComparisonNumber,
};

use crate::household_invitation_rules::{
    Expired, HouseholdInvitation, HouseholdInvitationPurpose, HouseholdInvitationRules,
};

/// How often somebody may mistype the number.
const TRIES: u8 = 3;

/// A join request with the invitation it answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingJoin {
    /// Tells this request from earlier ones, so that a late tap on a button
    /// never decides about somebody else.
    pub request_id: u32,
    pub invitation_id: u64,
    pub request: JoinRequest,
    pub purpose: HouseholdInvitationPurpose,
    /// What the other device has to show. Never leaves this device.
    pub number: ComparisonNumber,
    pub tries_left: u8,
    pub expires_at: Timestamp,
}

/// The invitation belongs to another request already, or it has ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Busy;

/// Why a request cannot be taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TakeProblem {
    /// The invitation is too old. It has ended now.
    Expired { invitation_id: u64 },
    /// The request does not wait any more.
    NotWaiting,
}

/// No try is left. The invitation has ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoneLeft;

#[derive(Debug)]
struct OpenInvitation {
    invitation_id: u64,
    invitation: HouseholdInvitation,
    /// Stays set for good: every further request would be another try to hit
    /// the number.
    is_taken: bool,
    waiting: Option<WaitingJoin>,
}

#[derive(Debug, Default)]
struct State {
    last_invitation_id: u64,
    last_request_id: u32,
    open: Option<OpenInvitation>,
}

impl State {
    fn waiting(&mut self, request_id: u32) -> Option<&mut WaitingJoin> {
        let waiting = self.open.as_mut()?.waiting.as_mut()?;
        (waiting.request_id == request_id).then_some(waiting)
    }

    /// Ends the invitation if it is too old.
    fn check_waiting(
        &mut self,
        request_id: u32,
        now: Timestamp,
    ) -> Result<WaitingJoin, TakeProblem> {
        let waiting = self.waiting(request_id).cloned();
        let (Some(waiting), Some(open)) = (waiting, &self.open) else {
            return Err(TakeProblem::NotWaiting);
        };
        if HouseholdInvitationRules::check_invitation(&open.invitation, now) == Err(Expired) {
            self.open = None;
            return Err(TakeProblem::Expired {
                invitation_id: waiting.invitation_id,
            });
        }
        Ok(waiting)
    }
}

/// Holds the open invitation and its request, only in memory and under one
/// lock. Clones share them.
#[derive(Debug, Clone, Default)]
pub struct OpenHouseholdInvitations {
    state: Arc<Mutex<State>>,
}

impl OpenHouseholdInvitations {
    /// Replaces an earlier invitation, whose code is worthless from now on,
    /// together with its request. Returns the identifier of the new one.
    pub fn remember_invitation(&self, invitation: HouseholdInvitation) -> u64 {
        let mut state = self.state();
        state.last_invitation_id += 1;
        let invitation_id = state.last_invitation_id;
        state.open = Some(OpenInvitation {
            invitation_id,
            invitation,
            is_taken: false,
            waiting: None,
        });
        invitation_id
    }

    /// Ends this invitation, but no newer one. Its code is worthless from now
    /// on.
    pub fn close_invitation(&self, invitation_id: u64) {
        let mut state = self.state();
        state.open = state
            .open
            .take()
            .filter(|open| open.invitation_id != invitation_id);
    }

    /// This invitation, if it is still open. It may have expired in the
    /// meantime.
    pub fn read_open_invitation(&self, invitation_id: u64) -> Option<HouseholdInvitation> {
        let state = self.state();
        let open = state.open.as_ref()?;
        (open.invitation_id == invitation_id).then(|| open.invitation.clone())
    }

    /// Gives the invitation to this request for good. An invitation takes one
    /// request, whatever becomes of it.
    pub fn hold_request(
        &self,
        invitation_id: u64,
        request: JoinRequest,
        number: ComparisonNumber,
    ) -> Result<WaitingJoin, Busy> {
        let mut state = self.state();
        let request_id = state.last_request_id + 1;
        let open = state
            .open
            .as_mut()
            .filter(|open| open.invitation_id == invitation_id && !open.is_taken)
            .ok_or(Busy)?;
        let waiting = WaitingJoin {
            request_id,
            invitation_id,
            request,
            purpose: open.invitation.purpose.clone(),
            number,
            tries_left: TRIES,
            expires_at: open.invitation.expires_at,
        };
        open.is_taken = true;
        open.waiting = Some(waiting.clone());
        state.last_request_id = request_id;
        Ok(waiting)
    }

    /// The request with this identifier, if it still waits.
    pub fn read_request(&self, request_id: u32) -> Option<WaitingJoin> {
        self.state().waiting(request_id).cloned()
    }

    /// The request, while it waits and its invitation is valid.
    pub fn check_request(
        &self,
        request_id: u32,
        now: Timestamp,
    ) -> Result<WaitingJoin, TakeProblem> {
        self.state().check_waiting(request_id, now)
    }

    /// Hands the request out, once, while its invitation is valid.
    pub fn take_request(
        &self,
        request_id: u32,
        now: Timestamp,
    ) -> Result<WaitingJoin, TakeProblem> {
        let mut state = self.state();
        let taken = state.check_waiting(request_id, now)?;
        if let Some(open) = &mut state.open {
            open.waiting = None;
        }
        Ok(taken)
    }

    /// Counts a mistyped number and returns how many tries are left. The last
    /// one ends the invitation.
    pub fn count_wrong_number(&self, request_id: u32) -> Result<u8, NoneLeft> {
        let mut state = self.state();
        let waiting = state.waiting(request_id).ok_or(NoneLeft)?;
        waiting.tries_left -= 1;
        let tries_left = waiting.tries_left;
        if tries_left == 0 {
            state.open = None;
            return Err(NoneLeft);
        }
        Ok(tries_left)
    }

    /// Lets the time of the open invitation run out.
    #[cfg(test)]
    pub fn expire(&self) {
        if let Some(open) = &mut self.state().open {
            open.invitation.expires_at = Timestamp { unix_millis: 0 };
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{device_log::EntryId, household::DevicePublicKeys};
    use mentalibra_store::secret_provider::SecretProvider;

    use super::*;
    use crate::household_invitation_factory::HouseholdInvitationFactory;

    const NOW: Timestamp = Timestamp { unix_millis: 0 };

    fn invitation() -> HouseholdInvitation {
        HouseholdInvitationFactory::create(
            HouseholdInvitationFactory::create_for_own_device(),
            EntryId([1; 32]),
            [2; 32],
            SecretProvider::draw_invitation_secret(),
            SecretProvider::draw_comparison_nonce(),
            NOW,
        )
    }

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

    fn hold(open: &OpenHouseholdInvitations, id: u64, name: &str) -> Result<WaitingJoin, Busy> {
        let number = ComparisonNumber {
            digits: "012345".into(),
        };
        open.hold_request(id, request(name), number)
    }

    #[test]
    fn second_invitation_replaces_the_first() {
        let (first, second) = (invitation(), invitation());
        let open = OpenHouseholdInvitations::default();
        assert_eq!(open.read_open_invitation(0), None);
        let first_id = open.remember_invitation(first.clone());
        assert_eq!(open.read_open_invitation(first_id), Some(first));
        let second_id = open.clone().remember_invitation(second.clone());
        assert_eq!(open.read_open_invitation(first_id), None);
        assert_eq!(open.read_open_invitation(second_id), Some(second.clone()));
        open.close_invitation(first_id);
        assert_eq!(open.read_open_invitation(second_id), Some(second));
        open.close_invitation(second_id);
        assert_eq!(open.read_open_invitation(second_id), None);
    }

    #[test]
    fn an_invitation_takes_one_request_for_good() {
        let open = OpenHouseholdInvitations::default();
        assert_eq!(hold(&open, 0, "Laptop"), Err(Busy), "no invitation");
        let id = open.remember_invitation(invitation());
        let laptop = hold(&open, id, "Laptop").unwrap();
        assert_eq!(laptop.purpose, HouseholdInvitationPurpose::OwnDevice);
        assert_eq!(hold(&open, id, "Tablet"), Err(Busy));
        let read = open.clone().read_request(laptop.request_id);
        assert_eq!(read, Some(laptop.clone()));
        assert_eq!(open.read_request(laptop.request_id + 1), None);

        assert_eq!(
            open.take_request(laptop.request_id + 1, NOW),
            Err(TakeProblem::NotWaiting)
        );
        let taken = open.take_request(laptop.request_id, NOW);
        assert_eq!(taken, Ok(laptop.clone()));
        assert_eq!(
            open.take_request(laptop.request_id, NOW),
            Err(TakeProblem::NotWaiting),
            "handed out once"
        );
        assert_eq!(hold(&open, id, "Tablet"), Err(Busy), "still used");
    }

    #[test]
    fn a_late_request_leaves_the_next_invitation_free() {
        let open = OpenHouseholdInvitations::default();
        let first = open.remember_invitation(invitation());
        let laptop = hold(&open, first, "Laptop").unwrap();
        let second = open.remember_invitation(invitation());
        assert_eq!(open.read_request(laptop.request_id), None);
        assert_eq!(hold(&open, first, "Late"), Err(Busy));
        let tablet = hold(&open, second, "Tablet").unwrap();
        assert_ne!(tablet.request_id, laptop.request_id);
        assert_eq!(open.read_request(laptop.request_id), None, "an old button");
    }

    #[test]
    fn an_expired_request_cannot_be_taken() {
        let open = OpenHouseholdInvitations::default();
        let invitation = invitation();
        let expires_at = invitation.expires_at;
        let id = open.remember_invitation(invitation);
        let laptop = hold(&open, id, "Laptop").unwrap();
        let checked = open.check_request(laptop.request_id, NOW);
        assert_eq!(checked, Ok(laptop.clone()));
        assert_eq!(
            open.check_request(laptop.request_id, expires_at),
            Err(TakeProblem::Expired { invitation_id: id })
        );
        assert_eq!(open.read_open_invitation(id), None);
        assert_eq!(
            open.take_request(laptop.request_id, NOW),
            Err(TakeProblem::NotWaiting)
        );
    }

    #[test]
    fn the_third_wrong_number_ends_the_invitation() {
        let open = OpenHouseholdInvitations::default();
        let id = open.remember_invitation(invitation());
        let laptop = hold(&open, id, "Laptop").unwrap().request_id;
        assert_eq!(open.count_wrong_number(laptop + 1), Err(NoneLeft));
        assert_eq!(open.count_wrong_number(laptop), Ok(2));
        assert_eq!(open.count_wrong_number(laptop), Ok(1));
        assert!(open.read_request(laptop).is_some());
        assert_eq!(open.count_wrong_number(laptop), Err(NoneLeft));
        assert_eq!(open.read_request(laptop), None);
        assert_eq!(open.read_open_invitation(id), None);
    }
}
