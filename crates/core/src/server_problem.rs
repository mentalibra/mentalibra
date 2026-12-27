//! Why something could not be fetched from a server.

use serde::{Deserialize, Serialize};

/// Never says which address or password was used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "status")]
pub enum ServerProblem {
    NotReachable,
    WrongPassword,
    NotSecure,
    AddressNotAllowed,
    TooLarge,
    /// The server answered with this status.
    Refused(u16),
    Unreadable,
}
