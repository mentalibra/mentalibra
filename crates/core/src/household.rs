//! Data types of a household: plain data without behaviour.

use std::fmt;

use automerge::AutoCommit;
use serde::{Deserialize, Serialize};

use crate::device_log::{EntryId, Signature};

/// Defines a random 128-bit identifier, written as 32 lowercase hex digits.
macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
        )]
        pub struct $name([u8; 16]);

        impl $name {
            pub const fn from_bytes(bytes: [u8; 16]) -> Self {
                Self(bytes)
            }

            pub const fn to_bytes(self) -> [u8; 16] {
                self.0
            }

            /// Reads the form written by [`fmt::Display`], nothing else.
            pub fn parse(text: &str) -> Option<Self> {
                let id = Self(u128::from_str_radix(text, 16).ok()?.to_be_bytes());
                (id.to_string() == text).then_some(id)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{:032x}", u128::from_be_bytes(self.0))
            }
        }
    };
}

id_type!(
    /// Identifies a household.
    HouseholdId
);
id_type!(
    /// Identifies a person in the household.
    MemberId
);
id_type!(
    /// Identifies a phone or computer of the household.
    DeviceId
);
id_type!(
    /// Identifies an area: everything the same people may read.
    AreaId
);

id_type!(
    /// Identifies a printed recovery sheet.
    SheetId
);
id_type!(
    /// Identifies a task.
    TaskId
);
id_type!(
    /// Identifies an event.
    EventId
);
id_type!(
    /// Identifies a block that says only that somebody is busy.
    BusyId
);
id_type!(
    /// Identifies a list.
    ListId
);
id_type!(
    /// Identifies an entry of a list.
    ItemId
);
id_type!(
    /// Identifies one time at which a list was reset.
    ResetId
);
id_type!(
    /// Identifies a routine.
    RoutineId
);
id_type!(
    /// Identifies a step of a routine.
    StepId
);
id_type!(
    /// Identifies the plan of a run. It is calculated from its content, so that
    /// two devices give the same plan the same one.
    PlanId
);
id_type!(
    /// Identifies a size somebody had.
    SizeId
);
id_type!(
    /// Identifies what follows once a task is done.
    NextStepId
);
id_type!(
    /// Identifies a responsibility.
    ResponsibilityId
);
id_type!(
    /// Identifies who owns the parts of a responsibility from one change of
    /// that to the next.
    AssignmentId
);
id_type!(
    /// Identifies who does it, from one change of that to the next.
    DoingId
);
id_type!(
    /// Identifies an offer to take something over.
    OfferId
);
id_type!(
    /// Identifies work in the background.
    JobId
);
id_type!(
    /// Identifies a calendar the household subscribed to.
    FeedId
);
id_type!(
    /// Identifies what waits in the inbox for one file of a server.
    InboxEntryId
);

/// A point in time in milliseconds since 1970-01-01 UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Timestamp {
    pub unix_millis: i64,
}

/// What the user typed to found a household. Never stored.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct HouseholdDraft {
    pub household_name: String,
    pub member_name: String,
    pub device_name: String,
}

/// The identifiers drawn when a household is founded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewHouseholdIds {
    pub member_id: MemberId,
    pub device_id: DeviceId,
    pub family_area_id: AreaId,
    pub private_area_id: AreaId,
    pub device_public_keys: DevicePublicKeys,
}

/// The public halves of a device's two key pairs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevicePublicKeys {
    /// Identifies the device when it connects (iroh).
    pub endpoint: [u8; 32],
    /// Others wrap area keys for the device with it (X25519).
    pub sealing: [u8; 32],
}

/// What a new device sends to the one that invited it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinRequest {
    pub device_name: String,
    pub public_keys: DevicePublicKeys,
    /// Agrees to the offer, see `JoinConsent`.
    pub consent: Signature,
}

/// What a device that holds the recovery sheet sends to a device of the
/// household that called it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryRequest {
    pub person_name: String,
    pub device_name: String,
    pub public_keys: DevicePublicKeys,
    pub requested_at: Timestamp,
    /// Agrees to the offer, see `JoinConsent`. Every device of the household
    /// can check it, unlike the signature.
    pub consent: Signature,
    /// Ed25519 with the future endpoint key, over the caller and the sheet
    /// (see `RecoveryRequestCodec`).
    pub signature: [u8; 64],
}

/// The readable state of a household, taken from its family document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Household {
    pub household_id: HouseholdId,
    pub name: String,
    pub founded_at: Timestamp,
    pub members: Vec<Member>,
    /// Names that devices chose after they joined with a recovery sheet. All
    /// others have their name in the device log.
    pub device_names: Vec<(DeviceId, String)>,
    /// The private area of each member. The family area is not listed.
    pub areas: Vec<Area>,
    /// Relays that help the devices reach each other. Empty means the
    /// default ones.
    pub relay_urls: Vec<String>,
}

/// The secret printed on a recovery sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryCode {
    pub lines: Vec<CodeLine>,
}

/// A numbered line of a recovery code.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct CodeLine {
    pub line_number: u8,
    pub digits: String,
}

/// A line the user copied from the sheet.
#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct TestLine {
    pub line_number: u8,
    pub digits: String,
}

impl fmt::Debug for CodeLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CodeLine({}, hidden)", self.line_number)
    }
}

impl fmt::Debug for TestLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TestLine({}, hidden)", self.line_number)
    }
}

/// An area key sealed for a recipient.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WrappedKey {
    pub area_id: AreaId,
    pub version: u32,
    pub ephemeral_public: [u8; 32],
    pub nonce: [u8; 24],
    pub ciphertext: Vec<u8>,
}

/// A change of the family key, distributed through the family document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FamilyKeyUpdate {
    pub household_anchor: EntryId,
    /// The endpoint key of the device that issued the key.
    pub author: [u8; 32],
    /// The last entries of the device log the author knew.
    pub parents: Vec<EntryId>,
    /// How many entries the author knew. Counted, never chosen.
    pub version: u32,
    pub devices: Vec<(DeviceId, WrappedKey)>,
    pub recovery: Option<(SheetId, WrappedKey)>,
}

/// An update as it was signed, byte for byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedKeyUpdate {
    pub bytes: Vec<u8>,
    pub signature: Signature,
}

/// An update whose signature was checked. Whether it counts is decided
/// elsewhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedKeyUpdate {
    /// The hash of the signed bytes.
    pub update_id: [u8; 32],
    pub update: FamilyKeyUpdate,
}

/// A person with access to the household.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub member_id: MemberId,
    pub name: String,
}

/// The name a restoring device asks under, instead of the person's own:
/// whoever knows the address of the sheet hears the request.
pub const RESTORED_PERSON_NAME: &str = "New person";
/// The name a restoring device asks under, instead of its own.
pub const RESTORED_DEVICE_NAME: &str = "New device";

/// Which recovery sheet let a device in, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SheetJoin {
    pub sheet_id: SheetId,
    pub joined_at: Timestamp,
}

/// The record of when a device was removed and by whom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceRemoval {
    pub removed_at: Timestamp,
    pub removed_by: MemberId,
}

/// A private area and its owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Area {
    pub area_id: AreaId,
    pub member_id: MemberId,
}

/// The Automerge document that holds everything in one area.
///
/// Every area document is created exactly once, by the founding device. Other
/// devices receive it through sync: two documents that were created
/// independently would each bring their own lists, and Automerge would show
/// only one of them.
#[derive(Debug, Clone)]
pub struct AreaDocument {
    pub area_id: AreaId,
    pub document: AutoCommit,
}

/// Why the stored household cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "area_id")]
pub enum StoreProblem {
    KeystoreUnavailable,
    KeyringDamaged,
    AreaMissing(AreaId),
    AreaDamaged(AreaId),
    /// The file is there, but reading it failed. That may pass.
    AreaUnreadable(AreaId),
    DeviceLogMissing,
    DeviceLogDamaged,
    UnknownFormat,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_hides_the_code() {
        let line = CodeLine {
            line_number: 2,
            digits: "123".into(),
        };
        let typed = TestLine {
            line_number: 3,
            digits: "123".into(),
        };
        assert_eq!(format!("{line:?}"), "CodeLine(2, hidden)");
        assert_eq!(format!("{typed:?}"), "TestLine(3, hidden)");
    }

    #[test]
    fn id_survives_text_form() {
        let mut bytes = [0; 16];
        bytes[0] = 0x0a;
        bytes[15] = 0xff;
        let id = AreaId::from_bytes(bytes);
        assert_eq!(id.to_string(), "0a0000000000000000000000000000ff");
        assert_eq!(AreaId::parse(&id.to_string()), Some(id));
        assert_eq!(id.to_bytes(), bytes);
    }

    #[test]
    fn only_the_written_form_is_an_id() {
        for text in [
            "",
            "0a",
            "0A0000000000000000000000000000FF",
            "+a0000000000000000000000000000ff",
            "0a0000000000000000000000000000ff0",
            "xa0000000000000000000000000000ff",
        ] {
            assert_eq!(AreaId::parse(text), None, "{text:?}");
        }
    }
}
