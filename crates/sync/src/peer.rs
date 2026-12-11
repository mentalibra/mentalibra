//! An iroh endpoint that serves sync sessions and starts them on request.
//!
//! Connections are end-to-end encrypted by iroh (QUIC + TLS with the
//! endpoints' keys). Who may connect is not checked yet: pairing and access
//! rules come in M1 (issues #13 and #14).

use std::{
    fmt,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use automerge::AutoCommit;
use iroh::{
    Endpoint, EndpointAddr, EndpointId,
    endpoint::Connection,
    protocol::{AcceptError, ProtocolHandler, Router},
};

use crate::{
    SyncError,
    session::{Role, SyncSession},
    stream::{SyncOutcome, sync_over},
};

/// Protocol name negotiated in the QUIC handshake. Bump the version suffix
/// whenever the wire format changes.
pub const ALPN: &[u8] = b"mentalibra/sync-spike/0";

/// Called after a peer-initiated sync changed the local document.
pub type ChangeListener = Arc<dyn Fn() + Send + Sync>;

/// How the data travelled at the end of a sync.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathKind {
    /// Directly between the devices (same network or hole punching worked).
    Direct,
    /// Through a relay server, still end-to-end encrypted.
    Relay,
    /// No path was selected (connection already closed).
    Unknown,
}

impl PathKind {
    /// Classifies a path from iroh's flags.
    pub fn from_flags(is_ip: bool, is_relay: bool) -> Self {
        match (is_ip, is_relay) {
            (true, _) => PathKind::Direct,
            (false, true) => PathKind::Relay,
            (false, false) => PathKind::Unknown,
        }
    }

    /// Path currently selected for application data on `connection`.
    pub fn of(connection: &Connection) -> Self {
        connection
            .paths()
            .iter()
            .find(|path| path.is_selected())
            .map(|path| Self::from_flags(path.is_ip(), path.is_relay()))
            .unwrap_or(PathKind::Unknown)
    }
}

/// Measurements of one sync started by this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncReport {
    /// Time until the encrypted connection stood.
    pub connect: Duration,
    /// Time from start until both sides were in sync.
    pub total: Duration,
    /// Path in use when the sync finished.
    pub path: PathKind,
    /// What the sync session did.
    pub outcome: SyncOutcome,
}

/// Accepts sync sessions from other devices.
#[derive(Clone)]
struct SyncProtocol {
    doc: Arc<Mutex<AutoCommit>>,
    on_change: ChangeListener,
}

impl fmt::Debug for SyncProtocol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SyncProtocol").finish_non_exhaustive()
    }
}

impl ProtocolHandler for SyncProtocol {
    async fn accept(&self, connection: Connection) -> Result<(), AcceptError> {
        let (mut send, mut recv) = connection.accept_bi().await?;
        let outcome = sync_over(
            &self.doc,
            Role::Responder,
            SyncSession::new(),
            &mut recv,
            &mut send,
        )
        .await
        .map_err(AcceptError::from_err)?;
        send.finish().map_err(AcceptError::from_err)?;
        if outcome.changed {
            (self.on_change)();
        }
        // The initiator closes the connection once it has read our finish.
        connection.closed().await;
        Ok(())
    }
}

/// One device's sync service on an iroh endpoint.
#[derive(Debug)]
pub struct SyncNode {
    router: Router,
    doc: Arc<Mutex<AutoCommit>>,
}

impl SyncNode {
    /// Starts serving `doc` on `endpoint`. `on_change` runs whenever a peer
    /// that connected to us brought new changes.
    pub fn spawn(
        endpoint: Endpoint,
        doc: Arc<Mutex<AutoCommit>>,
        on_change: ChangeListener,
    ) -> Self {
        let protocol = SyncProtocol {
            doc: doc.clone(),
            on_change,
        };
        let router = Router::builder(endpoint).accept(ALPN, protocol).spawn();
        Self { router, doc }
    }

    /// The endpoint, e.g. to read its address.
    pub fn endpoint(&self) -> &Endpoint {
        self.router.endpoint()
    }

    /// This device's public key, which is also its address.
    pub fn id(&self) -> EndpointId {
        self.endpoint().id()
    }

    /// Connects to a peer and syncs until both sides are equal.
    pub async fn sync_with(&self, peer: impl Into<EndpointAddr>) -> Result<SyncReport, SyncError> {
        let started = Instant::now();
        let connection = self
            .endpoint()
            .connect(peer, ALPN)
            .await
            .map_err(connection_error)?;
        let connect = started.elapsed();
        let (mut send, mut recv) = connection.open_bi().await.map_err(connection_error)?;
        let outcome = sync_over(
            &self.doc,
            Role::Initiator,
            SyncSession::new(),
            &mut recv,
            &mut send,
        )
        .await?;
        send.finish().map_err(connection_error)?;
        // Wait for the responder's finish so our last frame is not cut off.
        recv.read_to_end(0).await.map_err(connection_error)?;
        let path = PathKind::of(&connection);
        connection.close(0u32.into(), b"synced");
        Ok(SyncReport {
            connect,
            total: started.elapsed(),
            path,
            outcome,
        })
    }

    /// Stops accepting connections and closes the endpoint gracefully.
    pub async fn shutdown(self) -> Result<(), SyncError> {
        self.router.shutdown().await.map_err(connection_error)
    }
}

fn connection_error(error: impl fmt::Display) -> SyncError {
    SyncError::Connection(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ip_path_is_direct() {
        assert_eq!(PathKind::from_flags(true, false), PathKind::Direct);
    }

    #[test]
    fn relay_path_is_relay() {
        assert_eq!(PathKind::from_flags(false, true), PathKind::Relay);
    }

    #[test]
    fn neither_is_unknown() {
        assert_eq!(PathKind::from_flags(false, false), PathKind::Unknown);
    }

    #[test]
    fn protocol_debug_names_the_type() {
        let protocol = SyncProtocol {
            doc: Arc::new(Mutex::new(AutoCommit::new())),
            on_change: Arc::new(|| {}),
        };
        assert!(format!("{protocol:?}").starts_with("SyncProtocol"));
    }

    #[test]
    fn connection_error_keeps_the_message() {
        let error = connection_error("no route");
        assert!(matches!(error, SyncError::Connection(m) if m == "no route"));
    }
}
