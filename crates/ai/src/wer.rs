//! Word error rate (WER) for German speech recognition.

/// Splits text into comparable words: lower case, punctuation removed,
/// umlauts and ß kept. Hyphenated words are joined ("Eltern-Sprechstunde" =
/// "Elternsprechstunde") and German number words up to 31, cardinal or
/// ordinal, become digits ("zwölften" = "12"), because Whisper writes them
/// either way and both are right.
pub fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace('-', "")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| number(word).map_or_else(|| word.to_owned(), |n| n.to_string()))
        .collect()
}

/// Cardinal number words 0..=31 (without "ein"/"eine", which are articles).
const CARDINALS: [&str; 32] = [
    "null",
    "eins",
    "zwei",
    "drei",
    "vier",
    "fünf",
    "sechs",
    "sieben",
    "acht",
    "neun",
    "zehn",
    "elf",
    "zwölf",
    "dreizehn",
    "vierzehn",
    "fünfzehn",
    "sechzehn",
    "siebzehn",
    "achtzehn",
    "neunzehn",
    "zwanzig",
    "einundzwanzig",
    "zweiundzwanzig",
    "dreiundzwanzig",
    "vierundzwanzig",
    "fünfundzwanzig",
    "sechsundzwanzig",
    "siebenundzwanzig",
    "achtundzwanzig",
    "neunundzwanzig",
    "dreißig",
    "einunddreißig",
];

/// Ordinal stem of `n` (1..=31): "erst", "zweit", "dritt", …, "zwanzigst".
fn ordinal_stem(n: usize) -> String {
    match n {
        1 => "erst".into(),
        3 => "dritt".into(),
        7 => "siebt".into(),
        8 => "acht".into(),
        _ if n < 20 => format!("{}t", CARDINALS[n]),
        _ => format!("{}st", CARDINALS[n]),
    }
}

/// The number a German number word stands for, if it is one.
pub fn number(word: &str) -> Option<usize> {
    if let Some(n) = CARDINALS.iter().position(|c| *c == word) {
        return Some(n);
    }
    (1..CARDINALS.len()).find(|&n| {
        word.strip_prefix(ordinal_stem(n).as_str())
            .is_some_and(|ending| ["e", "en", "er", "es", "em"].contains(&ending))
    })
}

/// Removes sentences that repeat the sentence before them. Whisper
/// sometimes emits the same sentence several times when the audio window is
/// shortened; a household note never needs the same sentence twice in a row.
pub fn drop_repeated_sentences(text: &str) -> String {
    let mut kept: Vec<&str> = Vec::new();
    let mut start = 0;
    for (index, c) in text.char_indices() {
        if matches!(c, '.' | '!' | '?') {
            let end = index + c.len_utf8();
            let next_is_space_or_end = text[end..].chars().next().is_none_or(char::is_whitespace);
            if next_is_space_or_end {
                push_sentence(&mut kept, &text[start..end]);
                start = end;
            }
        }
    }
    push_sentence(&mut kept, &text[start..]);
    kept.join(" ")
}

fn push_sentence<'a>(kept: &mut Vec<&'a str>, sentence: &'a str) {
    let sentence = sentence.trim();
    if !sentence.is_empty() && kept.last() != Some(&sentence) {
        kept.push(sentence);
    }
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
        assert_eq!(w("  Kita  am 3. Mai "), vec!["kita", "am", "3", "mai"]);
    }

    #[test]
    fn hyphenated_words_are_joined() {
        assert_eq!(w("Eltern-Sprechstunde"), w("Elternsprechstunde"));
        assert_eq!(w("Kita-Fest"), vec!["kitafest"]);
    }

    #[test]
    fn cardinal_number_words_become_digits() {
        assert_eq!(w("um neun Uhr"), vec!["um", "9", "uhr"]);
        assert_eq!(w("zwanzig Luftballons"), vec!["20", "luftballons"]);
        assert_eq!(number("null"), Some(0));
        assert_eq!(number("eins"), Some(1));
        assert_eq!(number("zwölf"), Some(12));
        assert_eq!(number("siebzehn"), Some(17));
        assert_eq!(number("einunddreißig"), Some(31));
    }

    #[test]
    fn articles_and_other_words_stay() {
        assert_eq!(number("ein"), None);
        assert_eq!(number("eine"), None);
        assert_eq!(number("achten"), Some(8));
        assert_eq!(number("achtung"), None);
        assert_eq!(number("erstaunlich"), None);
        assert_eq!(number("zweitens"), None);
        assert_eq!(number(""), None);
    }

    #[test]
    fn ordinal_number_words_become_digits() {
        assert_eq!(w("am zwölften März"), w("am 12. März"));
        assert_eq!(number("erste"), Some(1));
        assert_eq!(number("ersten"), Some(1));
        assert_eq!(number("zweiter"), Some(2));
        assert_eq!(number("dritten"), Some(3));
        assert_eq!(number("viertes"), Some(4));
        assert_eq!(number("siebtem"), Some(7));
        assert_eq!(number("achte"), Some(8));
        assert_eq!(number("neunzehnten"), Some(19));
        assert_eq!(number("zwanzigsten"), Some(20));
        assert_eq!(number("einundzwanzigste"), Some(21));
        assert_eq!(number("dreißigsten"), Some(30));
        assert_eq!(number("einunddreißigsten"), Some(31));
        assert_eq!(number("zwanzigten"), None);
    }

    #[test]
    fn repeated_sentences_are_dropped() {
        let once = "Wir sollten die Winterreifen wechseln lassen.";
        let nine = [once; 9].join("  ");
        assert_eq!(drop_repeated_sentences(&nine), once);
        assert_eq!(drop_repeated_sentences(&format!("{once} {once}")), once);
    }

    #[test]
    fn different_sentences_and_numbers_stay() {
        assert_eq!(drop_repeated_sentences("Ja. Nein. Ja."), "Ja. Nein. Ja.");
        assert_eq!(
            drop_repeated_sentences("Am 12. März um 9 Uhr!  Gut?"),
            "Am 12. März um 9 Uhr! Gut?"
        );
        assert_eq!(drop_repeated_sentences("ohne Punkt"), "ohne Punkt");
        assert_eq!(drop_repeated_sentences("Hallo. Hallo"), "Hallo. Hallo");
        assert_eq!(drop_repeated_sentences("   "), "");
        assert_eq!(drop_repeated_sentences("3.5 Liter."), "3.5 Liter.");
    }

    #[test]
    fn field_test_sentences_score_zero() {
        // Transcripts from the real-device test (#6): only spelling differs.
        let cases = [
            (
                "Die Elternsprechstunde in der Grundschule ist am zwölften März.",
                "Die Eltern-Sprechstunde in der Grundschule ist am 12. März.",
            ),
            (
                "Der Zahnarzttermin wurde auf Donnerstag um neun Uhr verschoben.",
                "Der Zahnarzttermin wurde auf Donnerstag um 9 Uhr verschoben.",
            ),
            (
                "Ich hole Jonas heute um fünf Uhr von der Kita ab.",
                "Ich hole Jonas heute um 5 Uhr von der Kita ab.",
            ),
        ];
        for (reference, heard) in cases {
            assert_eq!(word_error_rate(reference, heard), 0.0, "{heard}");
        }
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
