//! The signed list of the devices of a household: plain data without
//! behaviour.
//!
//! The log only grows. Every entry names the last entries its author knew, so
//! that everybody can tell what the author knew when writing it.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use serde::{Deserialize, Serialize};

use crate::household::{
    DeviceId, DevicePublicKeys, DeviceRemoval, MemberId, SheetId, SheetJoin, Timestamp,
};

/// Names an entry by the hash of its bytes.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct EntryId(pub [u8; 32]);

impl EntryId {
    /// Reads what [`fmt::Display`] wrote, and nothing else.
    pub fn parse(text: &str) -> Option<Self> {
        let bytes: Option<Vec<u8>> = text
            .as_bytes()
            .chunks(2)
            .map(|digits| u8::from_str_radix(str::from_utf8(digits).ok()?, 16).ok())
            .collect();
        let entry_id = Self(bytes?.try_into().ok()?);
        (entry_id.to_string() == text).then_some(entry_id)
    }
}

impl fmt::Display for EntryId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

impl fmt::Debug for EntryId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "EntryId({self})")
    }
}

/// An Ed25519 signature.
pub type Signature = [u8; 64];

/// One entry of the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    /// The founding entry of the household; missing only in that entry itself.
    pub household_anchor: Option<EntryId>,
    /// The endpoint key of the device that wrote the entry.
    pub author: [u8; 32],
    /// The last entries the author knew, in ascending order.
    pub parents: Vec<EntryId>,
    /// Whether an app that does not know this kind of change must stop sharing.
    pub affects_access: bool,
    pub change: LogChange,
    /// Only for display: a clock can be set to anything.
    pub written_at: Timestamp,
}

/// What an entry says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogChange {
    /// The household begins with this device.
    Founded {
        device_name: String,
        public_keys: DevicePublicKeys,
        nonce: [u8; 32],
    },
    DeviceAdded {
        device_name: String,
        public_keys: DevicePublicKeys,
        ownership: Ownership,
        /// The new device signed a [`JoinConsent`] with these values.
        consent: Signature,
    },
    DevicesRemoved {
        device_ids: Vec<DeviceId>,
    },
    SheetReplaced(LogSheet),
    /// Says nothing new. It turns many last entries into one.
    EntriesCombined,
    /// Written by a newer app.
    Unknown {
        kind: u32,
    },
}

/// Whose a new device is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ownership {
    /// It belongs to the person whose device added it.
    OwnDevice,
    /// It is the first device of somebody new.
    NewPerson,
    /// Like somebody new, let in with the recovery sheet.
    WithSheet(SheetId),
}

/// The public part of a recovery sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogSheet {
    pub sheet_id: SheetId,
    pub salt: [u8; 32],
    pub proof_public_key: [u8; 32],
    pub sealing_public_key: [u8; 32],
}

/// What a device of the household offers a new one before that agrees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoinOffer {
    pub household_anchor: EntryId,
    /// The endpoint key of the device that adds the new one.
    pub added_by: [u8; 32],
    pub ownership: Ownership,
}

/// What a new device signs before it is added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinConsent {
    pub household_anchor: EntryId,
    /// The endpoint key of the device that adds the new one.
    pub added_by: [u8; 32],
    pub sealing_public_key: [u8; 32],
    pub ownership: Ownership,
}

/// An entry exactly as it was signed. It is kept and passed on in this form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedEntry {
    pub bytes: Vec<u8>,
    pub signature: Signature,
}

/// An entry whose signatures were checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedEntry {
    pub entry_id: EntryId,
    pub entry: LogEntry,
    pub signed: SignedEntry,
}

/// All entries of a household. For each one, its parents are there too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceLog {
    pub household_anchor: EntryId,
    pub entries: BTreeMap<EntryId, VerifiedEntry>,
}

/// What the person on this device answered about disputed removals. Never
/// synced; only a new device gets a copy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemovalDecisions {
    /// Whether the removal with this entry counts.
    pub decisions: BTreeMap<EntryId, bool>,
}

/// Who may do what, worked out from the log and the decisions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HouseholdAccess {
    /// Every device that was ever added rightfully, in ascending order.
    pub devices: Vec<DeviceAccess>,
    pub valid_sheet: Option<ValidSheet>,
    /// Every disputed removal, also those the person already decided on.
    pub disputed: Vec<DisputedRemoval>,
    /// Devices that wrote something about access this app does not know. While
    /// there is one, no area is shared.
    pub blocked_by: BTreeSet<DeviceId>,
}

/// Ties a recovery sheet to the household, by its code. The device that
/// replaced the sheet signs it, so that no other one can put a wrong one there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignedSeal {
    pub seal: [u8; 32],
    pub signature: Signature,
}

/// The recovery sheet that counts, in [`HouseholdAccess`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidSheet {
    pub sheet: LogSheet,
    /// The device that confirmed it.
    pub created_by: DeviceId,
    /// The clock of that device. Only shown, never trusted.
    pub created_at: Timestamp,
}

/// One device in [`HouseholdAccess`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceAccess {
    pub device_id: DeviceId,
    pub member_id: MemberId,
    pub name: String,
    pub public_keys: DevicePublicKeys,
    /// Missing for the device that founded the household.
    pub added_by: Option<DeviceId>,
    /// Only for display, like every time in the log.
    pub added_at: Timestamp,
    pub joined_with_sheet: Option<SheetJoin>,
    pub state: DeviceState,
    /// Only for a device in the state [`DeviceState::Removed`].
    pub removal: Option<DeviceRemoval>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceState {
    Active,
    /// A dispute concerns it. Nothing is shared with it until the person
    /// decides.
    Suspended,
    Removed,
}

/// Two removals that did not know each other and cannot both be right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisputedRemoval {
    pub entry_id: EntryId,
    pub removed_devices: Vec<DeviceId>,
    pub removed_by_device: DeviceId,
    /// What the person decided, if they did.
    pub counts: Option<bool>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_id_reads_only_its_own_text() {
        let entry_id = EntryId([0xab; 32]);
        let text = entry_id.to_string();
        assert_eq!(EntryId::parse(&text), Some(entry_id));
        let signed = format!("+f{}", &text[2..]);
        for other in ["", "é", &text[1..], &text.to_uppercase(), &signed] {
            assert_eq!(EntryId::parse(other), None, "{other}");
        }
    }
}
