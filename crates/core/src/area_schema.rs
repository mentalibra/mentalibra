//! Keys of the area documents, version 0 of the household data model.
//!
//! Everything that several devices may add at the same time is a map keyed by
//! its identifier, so that Automerge keeps every addition.
//!
//! ```text
//! family area                         private area
//!   schema, area_id, kind               schema, area_id, kind
//!   household  { id, name, founded_at } member_id
//!   members    { <id>: { name } }       created_at
//!   devices    { <id>: { member_id, name, endpoint_key, sealing_key,
//!                         removal { removed_at, removed_by } } }
//!   areas      { <id>: { member_id } }
//!   relays     { <url>: true }
//!   recovery   { id, area_id, key_version, salt, nonce, wrapped_key,
//!                proof_key, sealing_key, rotated_key <wrapped>, created_at }
//!   family_key_update:<author>
//!              { key_version, devices { <id>: <wrapped> },
//!                recovery { id, <wrapped> } }
//!
//! <wrapped>    area_id, key_version, ephemeral_key, nonce, wrapped_key
//! ```

/// Version of this layout. Raise it only for changes older apps cannot read.
pub(crate) const SCHEMA_VERSION: i64 = 0;

pub(crate) const SCHEMA: &str = "schema";
pub(crate) const AREA_ID: &str = "area_id";
pub(crate) const KIND: &str = "kind";
pub(crate) const KIND_FAMILY: &str = "family";
pub(crate) const KIND_PRIVATE: &str = "private";
pub(crate) const KIND_VAULT: &str = "vault";

pub(crate) const HOUSEHOLD: &str = "household";
pub(crate) const MEMBERS: &str = "members";
pub(crate) const DEVICES: &str = "devices";
pub(crate) const AREAS: &str = "areas";

pub(crate) const RELAYS: &str = "relays";

pub(crate) const RECOVERY: &str = "recovery";

pub(crate) const ID: &str = "id";
pub(crate) const NAME: &str = "name";
pub(crate) const FOUNDED_AT: &str = "founded_at";
pub(crate) const CREATED_AT: &str = "created_at";
pub(crate) const MEMBER_ID: &str = "member_id";
pub(crate) const ENDPOINT_KEY: &str = "endpoint_key";
pub(crate) const SEALING_KEY: &str = "sealing_key";
pub(crate) const KEY_VERSION: &str = "key_version";
pub(crate) const SALT: &str = "salt";
pub(crate) const NONCE: &str = "nonce";
pub(crate) const WRAPPED_KEY: &str = "wrapped_key";
pub(crate) const PROOF_KEY: &str = "proof_key";

pub(crate) const REMOVAL: &str = "removal";
pub(crate) const JOINED_WITH_SHEET: &str = "joined_with_sheet";
pub(crate) const JOINED_AT: &str = "joined_at";
pub(crate) const CREATED_BY: &str = "created_by";
pub(crate) const REMOVED_AT: &str = "removed_at";
pub(crate) const REMOVED_BY: &str = "removed_by";

pub(crate) const FAMILY_KEY_UPDATE_OF: &str = "family_key_update:";
pub(crate) const EPHEMERAL_KEY: &str = "ephemeral_key";
pub(crate) const ROTATED_KEY: &str = "rotated_key";
