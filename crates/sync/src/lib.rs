//! Peer-to-peer sync over iroh and the Automerge sync protocol; pairing via QR or invite code.
//!
//! Layers, from the inside out:
//!
//! - [`frame`]: the wire format, one length-prefixed Automerge sync message per frame.
//! - [`session`]: the I/O-free sync loop that decides what to send and when both
//!   peers agree that they are in sync.
//! - [`stream`]: runs a session over any ordered byte stream.
//! - [`peer`]: an iroh endpoint that serves and starts sync sessions.
//! - [`rendezvous_provider`]: where an invited device meets the inviting one.
//! - [`spike`]: the single shared entry of the M0 feasibility spike (issue #1),
//!   see `docs/spikes/sync-android-windows.md`.

pub mod error;
pub mod frame;
pub mod peer;
pub mod rendezvous_provider;
pub mod session;
pub mod spike;
pub mod stream;

pub use error::SyncError;
