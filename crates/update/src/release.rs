//! Data types of releases: plain data without behaviour.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Every app stays with the channel it came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReleaseChannel {
    Nightly,
    Stable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Platform {
    Android,
    Windows,
}

/// The app that is running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppBuild {
    pub version: String,
    /// Missing if it was not built by the release pipeline. Such an app does
    /// not update itself.
    pub channel: Option<ReleaseChannel>,
    pub platform: Platform,
}

/// As it was downloaded. Nothing in it may be trusted yet. Both parts come in
/// one file, so they always belong together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedRelease {
    pub content: String,
    pub signature: String,
}

/// A version somebody can install. Written by `scripts/release-file.mjs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    pub channel: ReleaseChannel,
    pub packages: Vec<ReleasePackage>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleasePackage {
    pub platform: Platform,
    pub file_name: String,
    pub size: u64,
    /// In lower case hexadecimal digits.
    pub sha256: String,
}

/// What really lies on the disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadedPackage {
    pub path: PathBuf,
    pub size: u64,
    pub sha256: String,
}

/// How an offered release compares with what this device knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseAge {
    Newer,
    /// It is what is running.
    Running,
    /// Behind something that was found before, or not meant for this app.
    /// Whoever sends it may be holding back the newest one.
    Outdated,
}
