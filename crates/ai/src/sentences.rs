//! German test sentences for the speech recognition spike (issue #6).
//!
//! Everyday household phrases with names, times, numbers and compound words.
//! All names and details are made up.

/// Ten sentences read aloud and compared with the transcript.
pub const GERMAN_TEST_SENTENCES: [&str; 10] = [
    "Am Dienstag um halb vier hat Mia einen Termin beim Kinderarzt.",
    "Bitte denk daran, Milch, Haferflocken und Windeln einzukaufen.",
    "Die Elternsprechstunde in der Grundschule ist am zwölften März.",
    "Kannst du morgen früh den Müll rausbringen?",
    "Der Zahnarzttermin wurde auf Donnerstag um neun Uhr verschoben.",
    "Für den Kindergeburtstag brauchen wir noch zwanzig Luftballons.",
    "Die Steuererklärung muss bis Ende Juli beim Finanzamt sein.",
    "Ich hole Jonas heute um fünf Uhr von der Kita ab.",
    "Wir sollten die Winterreifen vor dem ersten Schnee wechseln lassen.",
    "Oma kommt am Wochenende zu Besuch und bleibt bis Sonntagabend.",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wer::words;

    #[test]
    fn there_are_ten_distinct_non_trivial_sentences() {
        let mut seen = std::collections::HashSet::new();
        for sentence in GERMAN_TEST_SENTENCES {
            assert!(words(sentence).len() >= 6, "{sentence}");
            assert!(seen.insert(sentence));
        }
    }
}
