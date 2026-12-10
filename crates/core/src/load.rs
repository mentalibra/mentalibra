//! Weighting tasks by effort and mental load.
//!
//! Basis of the fairness view: tasks are weighted by both effort *and*
//! mental load (planning, remembering). The app shows no scores, only gentle
//! hints when the load is one-sided.

use serde::{Deserialize, Serialize};

/// Level from 0 (none) to 3 (high).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Level {
    None = 0,
    Low = 1,
    Medium = 2,
    High = 3,
}

/// Load of a task: effort (time, energy) and mental load (planning, remembering).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Load {
    pub effort: Level,
    pub mental: Level,
}

impl Load {
    pub const fn new(effort: Level, mental: Level) -> Self {
        Self { effort, mental }
    }

    /// Weight of a task. Mental load deliberately counts as much as effort,
    /// because otherwise it stays invisible in everyday life.
    pub const fn weight(self) -> u32 {
        self.effort as u32 + self.mental as u32
    }
}

/// Share of the total load carried by each person (values sum to 1.0).
///
/// Returns `None` if no load is distributed at all.
pub fn shares(loads_per_person: &[u32]) -> Option<Vec<f64>> {
    let total: u32 = loads_per_person.iter().sum();
    if total == 0 {
        return None;
    }
    Some(
        loads_per_person
            .iter()
            .map(|&l| f64::from(l) / f64::from(total))
            .collect(),
    )
}

/// `true` if one person carries clearly more than an equal share
/// (threshold relative to the fair share, e.g. 0.25 = 25 % above it).
pub fn is_one_sided(loads_per_person: &[u32], threshold: f64) -> bool {
    let Some(shares) = shares(loads_per_person) else {
        return false;
    };
    let fair = 1.0 / shares.len() as f64;
    shares.iter().any(|&s| s > fair * (1.0 + threshold))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weight_counts_effort_and_mental_load() {
        assert_eq!(Load::new(Level::Low, Level::High).weight(), 4);
        assert_eq!(Load::new(Level::None, Level::None).weight(), 0);
    }

    #[test]
    fn shares_sum_to_one_for_any_number_of_people() {
        let s = shares(&[3, 1, 4, 2]).unwrap();
        assert!((s.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        assert_eq!(shares(&[0, 0]), None);
    }

    #[test]
    fn detects_one_sided_distribution() {
        assert!(!is_one_sided(&[5, 5], 0.25));
        assert!(is_one_sided(&[8, 2], 0.25));
        assert!(!is_one_sided(&[4, 3, 3], 0.25));
        assert!(!is_one_sided(&[], 0.25));
    }

    #[test]
    fn exactly_at_threshold_is_not_one_sided() {
        // Fair share 0.5, threshold 50 % → limit 0.75; 3 out of 4 sits exactly on it.
        assert!(!is_one_sided(&[3, 1], 0.5));
    }
}
