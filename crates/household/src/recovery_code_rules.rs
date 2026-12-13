//! How the code on a recovery sheet is built and checked.

use mentalibra_core::household::{CodeLine, RecoveryCode, TestLine};

/// Random digits of a line. One check digit follows.
const RANDOM_DIGITS_PER_LINE: usize = 15;
const DIGITS_PER_LINE: usize = RANDOM_DIGITS_PER_LINE + 1;
const LINES: u8 = 5;

/// The quasigroup by H. Michael Damm. It detects every single wrong digit and
/// every swap of two neighbours.
const DAMM: [[u8; 10]; 10] = [
    [0, 3, 1, 7, 5, 9, 8, 6, 4, 2],
    [7, 0, 9, 2, 1, 5, 4, 8, 6, 3],
    [4, 2, 0, 6, 8, 7, 1, 3, 5, 9],
    [1, 7, 5, 0, 9, 8, 3, 4, 2, 6],
    [6, 1, 2, 3, 0, 4, 5, 9, 7, 8],
    [3, 6, 7, 4, 2, 0, 9, 5, 8, 1],
    [5, 8, 6, 9, 7, 2, 0, 1, 3, 4],
    [8, 9, 4, 5, 3, 6, 2, 0, 1, 7],
    [9, 4, 3, 8, 6, 1, 7, 2, 0, 5],
    [2, 5, 8, 1, 4, 3, 6, 7, 9, 0],
];

/// A line that cannot have been copied correctly from any sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Typo {
    pub line_number: u8,
}

/// Builds recovery codes and finds typos in them.
#[derive(Debug)]
pub struct RecoveryCodeRules;

impl RecoveryCodeRules {
    /// Splits random digits into numbered lines, each with a check digit.
    pub fn build_recovery_code(digits: &[u8]) -> RecoveryCode {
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

    /// The line without spaces, if its check digit fits its digits and number.
    pub fn check_line(line: &TestLine) -> Result<TestLine, Typo> {
        let line_number = line.line_number;
        let typed = line.digits.chars().filter(|c| !c.is_whitespace());
        let digits: Option<Vec<u8>> = typed.clone().map(digit).collect();
        match digits {
            Some(digits)
                if (1..=LINES).contains(&line_number)
                    && digits.len() == DIGITS_PER_LINE
                    && check_digit(line_number, &digits) == 0 =>
            {
                Ok(TestLine {
                    line_number,
                    digits: typed.collect(),
                })
            }
            _ => Err(Typo { line_number }),
        }
    }
}

/// The digit that brings the checksum to zero. Starts with the line number, so
/// that a line is only valid in its own place.
fn check_digit(line_number: u8, digits: &[u8]) -> u8 {
    digits
        .iter()
        .fold(DAMM[0][usize::from(line_number)], |checksum, &digit| {
            DAMM[usize::from(checksum)][usize::from(digit)]
        })
}

fn digit(character: char) -> Option<u8> {
    character.to_digit(10)?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use mentalibra_store::secret_provider::SecretProvider;

    use super::*;

    fn lines() -> Vec<TestLine> {
        RecoveryCodeRules::build_recovery_code(&SecretProvider::draw_recovery_digits())
            .lines
            .into_iter()
            .map(|line| TestLine {
                line_number: line.line_number,
                digits: line.digits,
            })
            .collect()
    }

    fn is_typo(line_number: u8, digits: String) -> bool {
        let line = TestLine {
            line_number,
            digits,
        };
        RecoveryCodeRules::check_line(&line) == Err(Typo { line_number })
    }

    #[test]
    fn code_has_five_numbered_lines_with_the_drawn_digits() {
        let drawn = SecretProvider::draw_recovery_digits();
        let code = RecoveryCodeRules::build_recovery_code(&drawn);
        let numbers: Vec<_> = code.lines.iter().map(|line| line.line_number).collect();
        assert_eq!(numbers, [1, 2, 3, 4, 5]);
        let digits: String = code.lines.iter().map(|line| &line.digits[..15]).collect();
        let expected: String = drawn.iter().map(ToString::to_string).collect();
        assert_eq!(digits, expected);
        assert!(code.lines.iter().all(|line| line.digits.len() == 16));
    }

    /// Guards sheets already printed: "572" has the check digit 4 in Damm's own
    /// example, so line 0 of it would end in 4.
    #[test]
    fn check_digit_follows_damm() {
        assert_eq!(check_digit(0, &[5, 7, 2]), 4);
        assert_eq!(check_digit(0, &[5, 7, 2, 4]), 0);
    }

    #[test]
    fn copied_lines_are_well_formed_with_and_without_spaces() {
        for line in lines() {
            assert_eq!(RecoveryCodeRules::check_line(&line).as_ref(), Ok(&line));
            let (one, other) = line.digits.split_at(4);
            let spaced = TestLine {
                line_number: line.line_number,
                digits: format!(" {one} {other}\t"),
            };
            assert_eq!(RecoveryCodeRules::check_line(&spaced), Ok(line));
        }
    }

    #[test]
    fn every_wrong_digit_is_found() {
        for line in lines() {
            for position in 0..line.digits.len() {
                for wrong in '0'..='9' {
                    let mut digits: Vec<char> = line.digits.chars().collect();
                    if digits[position] == wrong {
                        continue;
                    }
                    digits[position] = wrong;
                    assert!(is_typo(line.line_number, digits.into_iter().collect()));
                }
            }
        }
    }

    #[test]
    fn every_swap_of_neighbours_is_found() {
        for line in lines() {
            for position in 1..line.digits.len() {
                let mut digits: Vec<char> = line.digits.chars().collect();
                if digits[position - 1] == digits[position] {
                    continue;
                }
                digits.swap(position - 1, position);
                assert!(is_typo(line.line_number, digits.into_iter().collect()));
            }
        }
    }

    #[test]
    fn line_in_another_place_is_found() {
        for line in lines() {
            for other in (0..=u8::MAX).filter(|&number| number != line.line_number) {
                assert!(is_typo(other, line.digits.clone()), "line {other}");
            }
        }
    }

    #[test]
    fn anything_but_sixteen_digits_is_a_typo() {
        let digits = lines().remove(0).digits;
        assert!(is_typo(1, String::new()));
        // The checksum of an empty line 1 is not zero, but that of a lone
        // check digit is: only its length gives it away.
        assert!(is_typo(1, check_digit(1, &[]).to_string()));
        assert!(is_typo(1, digits[..15].to_owned()));
        // Damm's table has zeros on its diagonal: this keeps the checksum.
        assert!(is_typo(1, format!("{digits}0")));
        assert!(is_typo(1, format!("{}x", &digits[..15])));
    }
}
