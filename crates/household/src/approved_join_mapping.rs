//! Turns an approval into what the page shows about it.

use mentalibra_core::household::DevicePublicKeys;

use crate::{
    pairing_interactors::{ApprovedJoin, summarize},
    pending_join_approval::{ApprovedDevice, PendingJoinApproval},
};

/// Together with the keys this device drew for the attempt.
impl From<(&ApprovedDevice, &DevicePublicKeys)> for ApprovedJoin {
    fn from((approved, asked_as): (&ApprovedDevice, &DevicePublicKeys)) -> Self {
        Self {
            household: summarize(&approved.documents),
            approval_id: PendingJoinApproval::approval_id(asked_as),
        }
    }
}
