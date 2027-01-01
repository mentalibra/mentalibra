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
        Self::check_kind(&draft.kind)?;
        Self::check_value(&draft.value)?;
        if draft.measured_on > local_time.today {
            return Err(SizeProblem::DateInFuture);
        }
        Ok(())
    }

    pub fn check_kind(kind: &SizeKind) -> Result<(), SizeProblem> {
        match kind {
            SizeKind::Other(label) if label.trim().is_empty() => Err(SizeProblem::LabelMissing),
            SizeKind::Other(label) if label.chars().count() > MAX_LABEL_CHARS => {
                Err(SizeProblem::LabelTooLong)
            }
            _ => Ok(()),
        }
    }

    pub fn check_value(value: &str) -> Result<(), SizeProblem> {
        if value.trim().is_empty() {
            Err(SizeProblem::ValueMissing)
        } else if value.chars().count() > MAX_VALUE_CHARS {
            Err(SizeProblem::ValueTooLong)
        } else {
            Ok(())
        }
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
