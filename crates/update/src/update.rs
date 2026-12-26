//! Data types of updates: plain data without behaviour.

use mentalibra_core::household::Timestamp;
use serde::{Deserialize, Serialize};

use crate::release::{Release, SignedRelease};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdatePreferences {
    pub is_automatic: bool,
}

/// What counts until somebody chooses something else.
pub const USUAL_PREFERENCES: UpdatePreferences = UpdatePreferences { is_automatic: true };

/// Why there is no update.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdateProblem {
    /// No network, or the release is just being replaced.
    NotReachable,
    /// Not signed by the project, or changed on the way.
    NotGenuine,
    NotInstalled,
    NothingFound,
}

/// What this device remembers. It is not encrypted and says nothing about the
/// household.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateRecord {
    pub preferences: UpdatePreferences,
    pub last_check_at: Option<Timestamp>,
    pub last_success_at: Option<Timestamp>,
    /// The newest release that was found and is genuine.
    pub newest: Option<Release>,
    /// Where `newest` comes from. It is checked again before installing.
    pub signed: Option<SignedRelease>,
    /// Its package was downloaded and checked.
    pub is_ready: bool,
    /// Nobody is told twice about the same version.
    pub announced_version: Option<String>,
    /// An installation that fails must not start again and again by itself.
    pub attempted_version: Option<String>,
    /// Nobody was there when `attempted_version` was installed.
    pub is_unattended: bool,
    /// The system has taken over. If this app still runs later, it did not
    /// work.
    pub is_installing: bool,
    pub problem: Option<UpdateProblem>,
}

/// How far the newest version is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum UpdateProgress {
    /// This app was not built by the release pipeline.
    NotSupported,
    UpToDate,
    Available(String),
    Ready(String),
    Failed(UpdateProblem),
}

/// Everything the pages show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdateStatus {
    pub running_version: String,
    pub preferences: UpdatePreferences,
    pub progress: UpdateProgress,
    pub last_success_at: Option<Timestamp>,
}

/// What a download costs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Connection {
    Unmetered,
    Metered,
    Offline,
}

/// Whether this device lets the app install its updates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallAccess {
    Silent,
    WithQuestion,
    NotAllowed,
}

/// How to go on with an update that is ready.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallWay {
    Install(Release),
    Ask(Release),
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value")]
pub enum InstallOutcome {
    /// The system took over and ends this app.
    Installing,
    /// Somebody has to allow it in the settings of the system first.
    NotAllowed,
    /// The system has asked, and nobody has said yes so far.
    Asking,
    /// The system wants to ask, but nobody is there.
    NeedsAnswer,
    /// Another window of the app would be ended in the middle of its work.
    OpenTwice,
    Failed(UpdateProblem),
}

/// What there is to say about an update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateNews {
    /// Somebody has to install it.
    Waiting,
    /// The next start of the app installs it.
    ReadyForNextStart,
    /// It runs already.
    Installed,
}

/// What a run in the background has come to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookOutcome {
    Ready,
    Nothing,
    Failed(UpdateProblem),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinishOutcome {
    Installing,
    Asked,
    Nothing,
    Failed(UpdateProblem),
}
