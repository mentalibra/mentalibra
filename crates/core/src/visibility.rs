//! Who sees an entry.

use serde::{Deserialize, Serialize};

/// Who may see a task or an event. It follows from the area it is kept in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Visibility {
    /// Every member of the household.
    Shared,
    /// Only the member whose private area holds it.
    Private,
}
