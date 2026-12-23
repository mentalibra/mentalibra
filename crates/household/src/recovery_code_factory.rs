//! Creates the code that is printed on a recovery sheet.

use mentalibra_core::household::{CodeLine, RecoveryCode};

use crate::check_digit::check_digit;

/// Random digits of a line. One check digit follows.
pub const RANDOM_DIGITS_PER_LINE: usize = 15;

#[derive(Debug)]
pub struct RecoveryCodeFactory;

impl RecoveryCodeFactory {
    /// Splits random digits into numbered lines, each with a check digit.
    pub fn create(digits: &[u8]) -> RecoveryCode {
        let lines = (1..)
            .zip(digits.chunks(RANDOM_DIGITS_PER_LINE))
            .map(|(line_number, digits)| {
                let check = check_digit(line_number, digits);
                CodeLine {
                    line_number,
                    digits: digits
                        .iter()
                        .chain([&check])
                        .map(|&digit| char::from(b'0' + digit))
                        .collect(),
                }
            })
            .collect();
        RecoveryCode { lines }
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_store::secret_provider::SecretProvider;

    use super::*;

    #[test]
    fn code_has_five_numbered_lines_with_the_drawn_digits() {
        let drawn = SecretProvider::draw_recovery_digits();
        let code = RecoveryCodeFactory::create(&drawn);
        let numbers: Vec<_> = code.lines.iter().map(|line| line.line_number).collect();
        assert_eq!(numbers, [1, 2, 3, 4, 5]);
        let digits: String = code.lines.iter().map(|line| &line.digits[..15]).collect();
        let expected: String = drawn.iter().map(ToString::to_string).collect();
        assert_eq!(digits, expected);
        assert!(code.lines.iter().all(|line| line.digits.len() == 16));
    }
}
