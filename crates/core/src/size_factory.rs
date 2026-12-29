//! Creating a size.

use crate::{
    household::SizeId,
    local_time::LocalTime,
    size::{SizeDraft, SizeEntry},
};

/// Creates a size from a checked draft.
#[derive(Debug)]
pub struct SizeFactory;

impl SizeFactory {
    pub fn create(draft: SizeDraft, size_id: SizeId, local_time: &LocalTime) -> SizeEntry {
        SizeEntry {
            size_id,
            person_id: draft.person_id,
            kind: draft.kind,
            value: draft.value,
            measured_on: draft.measured_on,
            created_at: local_time.now,
            is_from_answer: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::size::test_data::{draft, entry, today};

    #[test]
    fn a_new_size_is_as_typed() {
        let expected = entry(1);
        let created = SizeFactory::create(draft(), expected.size_id, &today());
        assert_eq!(created, expected);
    }
}
