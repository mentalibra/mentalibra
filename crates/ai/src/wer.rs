//! Word error rate (WER) for German speech recognition.

/// Splits text into comparable words: lower case, punctuation removed,
/// umlauts and ß kept. Digits stay as they are ("15" ≠ "fünfzehn").
pub fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Word-level edit distance: substitutions, deletions and insertions needed
/// to turn `reference` into `hypothesis`.
pub fn edit_distance(reference: &[String], hypothesis: &[String]) -> usize {
    let mut previous: Vec<usize> = (0..=hypothesis.len()).collect();
    for (i, expected) in reference.iter().enumerate() {
        let mut current = vec![i + 1; hypothesis.len() + 1];
        for (j, heard) in hypothesis.iter().enumerate() {
            let substitution = previous[j] + usize::from(expected != heard);
            let deletion = previous[j + 1] + 1;
            let insertion = current[j] + 1;
            current[j + 1] = substitution.min(deletion).min(insertion);
        }
        previous = current;
    }
    previous[hypothesis.len()]
}

/// Word error rate of `hypothesis` against `reference`: edit distance divided
/// by the number of reference words. 0.0 is perfect; it can exceed 1.0 when
/// the recognizer adds many words. An empty reference counts every
/// hypothesis word as an error.
pub fn word_error_rate(reference: &str, hypothesis: &str) -> f64 {
    let reference = words(reference);
    let hypothesis = words(hypothesis);
    let errors = edit_distance(&reference, &hypothesis);
    errors as f64 / reference.len().max(1) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(text: &str) -> Vec<String> {
        words(text)
    }

    #[test]
    fn words_ignores_case_and_punctuation() {
        assert_eq!(w("Hallo, Welt!"), vec!["hallo", "welt"]);
        assert_eq!(
            w("  Kita-Fest  am 3. Mai "),
            vec!["kita", "fest", "am", "3", "mai"]
        );
    }

    #[test]
    fn words_keeps_umlauts_and_sharp_s() {
        assert_eq!(w("Größe ÜBER Straße"), vec!["größe", "über", "straße"]);
    }

    #[test]
    fn words_of_empty_text_is_empty() {
        assert!(w("").is_empty());
        assert!(w(" .,! ").is_empty());
    }

    #[test]
    fn identical_texts_have_no_errors() {
        assert_eq!(
            word_error_rate("Wir gehen heute schwimmen.", "wir gehen heute schwimmen"),
            0.0
        );
    }

    #[test]
    fn one_substitution_in_four_words() {
        assert_eq!(
            word_error_rate("wir gehen heute schwimmen", "wir gehen morgen schwimmen"),
            0.25
        );
    }

    #[test]
    fn deletion_and_insertion_count_once_each() {
        assert_eq!(edit_distance(&w("a b c"), &w("a c")), 1);
        assert_eq!(edit_distance(&w("a b c"), &w("a b x c")), 1);
        assert_eq!(edit_distance(&w("a b c d"), &w("x b c")), 2);
    }

    #[test]
    fn distance_to_nothing_is_the_length() {
        assert_eq!(edit_distance(&w("a b c"), &[]), 3);
        assert_eq!(edit_distance(&[], &w("a b")), 2);
        assert_eq!(edit_distance(&[], &[]), 0);
    }

    #[test]
    fn distance_takes_the_cheapest_path() {
        // "kitten" → "sitting" on words: k→s, e→i, +g = 3.
        assert_eq!(edit_distance(&w("k i t t e n"), &w("s i t t i n g")), 3);
        assert_eq!(edit_distance(&w("x y z"), &w("y z x")), 2);
    }

    #[test]
    fn many_extra_words_exceed_one() {
        assert_eq!(word_error_rate("ja", "ja ja ja"), 2.0);
    }

    #[test]
    fn empty_reference_counts_every_heard_word() {
        assert_eq!(word_error_rate("", "hallo du"), 2.0);
        assert_eq!(word_error_rate("", ""), 0.0);
    }

    #[test]
    fn nothing_heard_is_a_full_error() {
        assert_eq!(word_error_rate("hallo du", ""), 1.0);
    }
}
