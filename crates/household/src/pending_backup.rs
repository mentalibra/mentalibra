//! The backup somebody is about to restore.

use mentalibra_store::backup::{OpenedFamily, OpenedPrivate, SealedPart};

/// Holds an opened backup until the household is restored. Only in memory.
#[derive(Debug, Default)]
pub struct PendingBackup {
    family: Option<OpenedFamily>,
    sealed_private: Option<SealedPart>,
    private: Option<OpenedPrivate>,
}

impl PendingBackup {
    /// Replaces a backup that was opened before. `sealed_private` is from the
    /// same file and still closed.
    pub fn hold_family_part(&mut self, family: OpenedFamily, sealed_private: Option<SealedPart>) {
        *self = Self {
            family: Some(family),
            sealed_private,
            private: None,
        };
    }

    pub fn hold_private_part(&mut self, private: OpenedPrivate) {
        self.private = Some(private);
    }

    pub const fn read(&self) -> Option<&OpenedFamily> {
        self.family.as_ref()
    }

    /// The private part as it is in the file, if there is one.
    pub const fn read_sealed_private_part(&self) -> Option<&SealedPart> {
        self.sealed_private.as_ref()
    }

    /// The private part, once it was opened.
    pub const fn read_private_part(&self) -> Option<&OpenedPrivate> {
        self.private.as_ref()
    }

    pub fn discard(&mut self) {
        *self = Self::default();
    }
}
