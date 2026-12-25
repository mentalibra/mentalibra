//! Peer-to-peer sync over iroh and the Automerge sync protocol; pairing via QR or invite code.
//!
//! Layers, from the inside out:
//!
//! - [`frame`]: the wire format, one length-prefixed Automerge sync message per frame.
//! - [`session`]: the I/O-free sync loop that decides what to send and when both
//!   peers agree that they are in sync.
//! - `sync_message_rules`: bounds for the messages of another device.
//! - [`stream`]: runs a session over any ordered byte stream.
//! - [`peer`]: an iroh endpoint that serves and starts sync sessions.
//! - `network`: how two devices find each other.
//! - [`rendezvous_provider`]: where an invited device meets the inviting one.
//! - `entry_exchange`: brings the device logs of two devices into line.
//! - [`sync_peer_provider`]: syncs the devices of a household, first the device
//!   log and then the areas.
//! - [`spike`]: the single shared entry of the M0 feasibility spike (issue #1),
//!   see `docs/spikes/sync-android-windows.md`.

mod entry_exchange;
pub mod error;
pub mod frame;
mod network;
pub mod peer;
pub mod rendezvous_provider;
pub mod session;
pub mod spike;
pub mod stream;
mod sync_message_rules;
pub mod sync_peer_provider;

pub use error::SyncError;
