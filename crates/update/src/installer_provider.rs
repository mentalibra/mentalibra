//! Hands packages to the system.

use std::{fmt, path::Path};

use crate::update::{InstallAccess, InstallOutcome};

/// Installs what it is given. Whoever calls it has checked the package.
pub trait InstallerProvider: fmt::Debug + Send + Sync {
    fn read_access(&self) -> InstallAccess;
    /// `may_ask` tells that somebody is there to answer the system. Without
    /// that, nothing may open.
    ///
    /// If it works, the system usually ends this app before it returns.
    fn install(&self, package: &Path, may_ask: bool) -> InstallOutcome;
}
