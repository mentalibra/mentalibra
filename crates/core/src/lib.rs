//! Mentalibra-Kern: Datenmodell, Regel-Engine und Fairness.
//!
//! Dieser Crate enthält keine Ein-/Ausgabe und keine KI. Alles hier muss
//! deterministisch und auf jedem Gerät (auch günstigen Handys) lauffähig sein.

pub mod load;

/// Version des Kerns, wie sie in der App angezeigt wird.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
