//! Finding routines among those of the family.

use crate::{household::RoutineId, routine::Routine};

/// Looks through routines.
#[derive(Debug)]
pub struct RoutineEntries;

impl RoutineEntries {
    pub fn find(routines: Vec<Routine>, routine_id: RoutineId) -> Option<Routine> {
        let mut routines = routines.into_iter();
        routines.find(|routine| routine.routine_id == routine_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::routine::test_data::evening;

    #[test]
    fn a_routine_is_found_by_its_identifier() {
        let other = Routine {
            routine_id: RoutineId::from_bytes([41; 16]),
            ..evening()
        };
        let both = vec![evening(), other.clone()];
        let found = RoutineEntries::find(both.clone(), other.routine_id);
        assert_eq!(found, Some(other));
        let missing = RoutineId::from_bytes([42; 16]);
        assert_eq!(RoutineEntries::find(both, missing), None);
    }
}
