//! Gewichtung von Aufgaben nach Aufwand und Denkarbeit.
//!
//! Grundlage der Fairness-Anzeige (Entscheidung „B mit C als Darstellung“):
//! Aufgaben werden nach Aufwand *und* Denkarbeit gewichtet. Die App zeigt
//! keine Punktestände, sondern nur sanfte Hinweise bei Einseitigkeit.

use serde::{Deserialize, Serialize};

/// Stufe von 0 (keine) bis 3 (hoch).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Level {
    None = 0,
    Low = 1,
    Medium = 2,
    High = 3,
}

/// Last einer Aufgabe: Aufwand (Zeit/Kraft) und Denkarbeit (planen, daran denken).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Load {
    pub effort: Level,
    pub mental: Level,
}

impl Load {
    pub const fn new(effort: Level, mental: Level) -> Self {
        Self { effort, mental }
    }

    /// Gewicht einer Aufgabe. Denkarbeit zählt bewusst gleich viel wie Aufwand,
    /// weil sie im Alltag sonst unsichtbar bleibt.
    pub const fn weight(self) -> u32 {
        self.effort as u32 + self.mental as u32
    }
}

/// Anteil der getragenen Last je Person (Werte summieren sich zu 1.0).
///
/// Gibt `None` zurück, wenn insgesamt keine Last verteilt ist.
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

/// `true`, wenn eine Person deutlich mehr trägt als bei Gleichverteilung
/// (Schwelle relativ zum fairen Anteil, z. B. 0.25 = 25 % darüber).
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
        // fairer Anteil 0.5, Schwelle 50 % → Grenze 0.75; 3 von 4 liegt genau darauf.
        assert!(!is_one_sided(&[3, 1], 0.5));
    }
}
