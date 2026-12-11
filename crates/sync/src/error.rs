//! Errors of the sync layer.

use std::io;

/// Everything that can go wrong while two peers sync.
#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    /// Reading from or writing to the peer failed.
    #[error("transport error: {0}")]
    Io(#[from] io::Error),
    /// The peer announced a frame larger than we accept.
    #[error("frame of {size} bytes exceeds the limit of {limit} bytes")]
    FrameTooLarge { size: usize, limit: usize },
    /// The peer sent bytes that are not an Automerge sync message.
    #[error("invalid sync message: {0}")]
    InvalidMessage(String),
    /// Applying a message or changing the document failed.
    #[error("document error: {0}")]
    Document(#[from] automerge::AutomergeError),
    /// The peers kept talking without converging.
    #[error("sync did not converge within {0} frames")]
    TooManyFrames(usize),
    /// Setting up or using the iroh connection failed.
    #[error("connection error: {0}")]
    Connection(String),
}
