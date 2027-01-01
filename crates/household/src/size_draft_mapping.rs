//! Turns what the page of the sizes sends into a draft.

use mentalibra_core::{
    household::MemberId,
    size::{SizeDraft, SizeKind},
};

use crate::dialog::SizeInput;

/// `None` if it names nobody. Spaces around the texts are left out.
impl From<SizeInput> for Option<SizeDraft> {
    fn from(input: SizeInput) -> Self {
        Some(SizeDraft {
            person_id: MemberId::parse(&input.person_id)?,
            kind: trim_kind(input.kind),
            value: input.value.trim().to_owned(),
            measured_on: input.measured_on,
        })
    }
}

pub(crate) fn trim_kind(kind: SizeKind) -> SizeKind {
    match kind {
        SizeKind::Other(label) => SizeKind::Other(label.trim().to_owned()),
        kind => kind,
    }
}
