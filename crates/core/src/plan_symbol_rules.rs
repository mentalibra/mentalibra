//! What the name of a picture may look like.

/// More than any picture of this app needs.
const LONGEST_NAME: usize = 40;

/// Checks names, whoever wrote them.
#[derive(Debug)]
pub struct PlanSymbolRules;

impl PlanSymbolRules {
    /// Whether the picture is known is another question: a newer app may have
    /// more of them.
    pub fn is_possible(name: &str) -> bool {
        let is_plain = |letter: u8| letter.is_ascii_lowercase() || letter == b'-';
        !name.is_empty() && name.len() <= LONGEST_NAME && name.bytes().all(is_plain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_a_plain_word() {
        for (name, expected) in [
            ("school", true),
            ("bed-time", true),
            ("", false),
            ("School", false),
            ("../x", false),
            ("<b>", false),
        ] {
            assert_eq!(PlanSymbolRules::is_possible(name), expected, "{name}");
        }
        assert!(PlanSymbolRules::is_possible(&"a".repeat(40)));
        assert!(!PlanSymbolRules::is_possible(&"a".repeat(41)));
    }
}
