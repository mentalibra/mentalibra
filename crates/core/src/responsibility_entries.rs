//! Finding responsibilities among those of the family.

use crate::{household::ResponsibilityId, responsibility::Responsibility};

/// Looks through responsibilities.
#[derive(Debug)]
pub struct ResponsibilityEntries;

impl ResponsibilityEntries {
    pub fn find(
        responsibilities: Vec<Responsibility>,
        responsibility_id: ResponsibilityId,
    ) -> Option<Responsibility> {
        let mut responsibilities = responsibilities.into_iter();
        responsibilities.find(|one| one.responsibility_id == responsibility_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::responsibility::test_data::shoes;

    #[test]
    fn a_responsibility_is_found_by_its_identifier() {
        let car = Responsibility {
            responsibility_id: ResponsibilityId::from_bytes([2; 16]),
            ..shoes()
        };
        let all = vec![shoes(), car.clone()];
        let find = |number| {
            let responsibility_id = ResponsibilityId::from_bytes([number; 16]);
            ResponsibilityEntries::find(all.clone(), responsibility_id)
        };
        assert_eq!(find(2), Some(car));
        assert_eq!(find(3), None);
    }
}
