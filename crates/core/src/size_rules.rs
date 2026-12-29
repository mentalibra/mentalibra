//! Rules for sizes.

use crate::{
    local_time::LocalTime,
    size::{SizeDraft, SizeKind, SizeProblem},
};

const MAX_LABEL_CHARS: usize = 40;
const MAX_VALUE_CHARS: usize = 20;

/// Decides whether a size can be saved.
#[derive(Debug)]
pub struct SizeRules;

impl SizeRules {
    /// Finds the first problem of a draft without spaces around its texts.
    pub fn check(draft: &SizeDraft, local_time: &LocalTime) -> Result<(), SizeProblem> {
        if let SizeKind::Other(label) = &draft.kind {
            if label.is_empty() {
                return Err(SizeProblem::LabelMissing);
            }
            if label.chars().count() > MAX_LABEL_CHARS {
                return Err(SizeProblem::LabelTooLong);
            }
        }
        if draft.value.is_empty() {
            return Err(SizeProblem::ValueMissing);
        }
        if draft.value.chars().count() > MAX_VALUE_CHARS {
            return Err(SizeProblem::ValueTooLong);
        }
        if draft.measured_on > local_time.today {
            return Err(SizeProblem::DateInFuture);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::size::test_data::{draft, today};

    fn check(change: impl FnOnce(&mut SizeDraft)) -> Result<(), SizeProblem> {
        let mut draft = draft();
        change(&mut draft);
        SizeRules::check(&draft, &today())
    }

    #[test]
    fn a_size_needs_a_value_and_a_day_that_was() {
        assert_eq!(check(|_| ()), Ok(()));
        assert_eq!(check(|it| it.measured_on = today().today), Ok(()));
        let tomorrow = date(2026, 12, 30);
        assert_eq!(
            check(|it| it.measured_on = tomorrow),
            Err(SizeProblem::DateInFuture)
        );
        assert_eq!(check(|it| it.value.clear()), Err(SizeProblem::ValueMissing));
        assert_eq!(check(|it| it.value = "ß".repeat(20)), Ok(()));
        assert_eq!(
            check(|it| it.value = "ß".repeat(21)),
            Err(SizeProblem::ValueTooLong)
        );
    }

    #[test]
    fn another_kind_needs_a_label() {
        let label = |label: String| check(|it| it.kind = SizeKind::Other(label));
        assert_eq!(label("ß".repeat(40)), Ok(()));
        assert_eq!(label(String::new()), Err(SizeProblem::LabelMissing));
        assert_eq!(label("ß".repeat(41)), Err(SizeProblem::LabelTooLong));
    }
}
