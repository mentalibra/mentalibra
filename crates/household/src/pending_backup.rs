//! The backup somebody is about to restore.

use mentalibra_store::backup::OpenedFamily;

/// Holds an opened backup until the household is restored. Only in memory.
#[derive(Debug, Default)]
pub struct PendingBackup {
    family: Option<OpenedFamily>,
}

impl PendingBackup {
    /// Replaces one that was opened before.
    pub fn hold_family_part(&mut self, family: OpenedFamily) {
        self.family = Some(family);
    }

    pub const fn read(&self) -> Option<&OpenedFamily> {
        self.family.as_ref()
    }

    pub fn discard(&mut self) {
        self.family = None;
    }
}
