//! Checks what somebody typed from a recovery sheet.

use mentalibra_core::household::{CodeLine, RecoveryCode, TestLine};

use crate::{check_digit::check_digit, recovery_code_factory::RANDOM_DIGITS_PER_LINE};

const DIGITS_PER_LINE: usize = RANDOM_DIGITS_PER_LINE + 1;
const LINES: u8 = 5;

/// A line that cannot have been copied correctly from any sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Typo {
    pub line_number: u8,
}

/// Finds typos in recovery codes.
#[derive(Debug)]
pub struct RecoveryCodeRules;

impl RecoveryCodeRules {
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

    /// The whole code, if it has all its lines and none has a typo.
    pub fn check_lines(lines: &[String]) -> Option<RecoveryCode> {
        if lines.len() != usize::from(LINES) {
            return None;
        }
        let lines = (1..=LINES)
            .zip(lines)
            .map(|(line_number, digits)| {
                let digits = digits.clone();
                let checked = Self::check_line(&TestLine {
                    line_number,
                    digits,
                })
                .ok()?;
                Some(CodeLine {
                    line_number,
                    digits: checked.digits,
                })
            })
            .collect::<Option<_>>()?;
        Some(RecoveryCode { lines })
    }
}

fn digit(character: char) -> Option<u8> {
    character.to_digit(10)?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use mentalibra_store::secret_provider::SecretProvider;

    use super::*;
    use crate::recovery_code_factory::RecoveryCodeFactory;

    fn lines() -> Vec<TestLine> {
        RecoveryCodeFactory::create(&SecretProvider::draw_recovery_digits())
            .lines
            .into_iter()
            .map(|line| TestLine {
                line_number: line.line_number,
                digits: line.digits,
            })
            .collect()
    }

    #[test]
    fn a_whole_code_needs_all_five_lines_in_order() {
        let mut typed: Vec<String> = lines().into_iter().map(|line| line.digits).collect();
        let code = RecoveryCodeRules::check_lines(&typed).unwrap();
        let digits: Vec<&String> = code.lines.iter().map(|line| &line.digits).collect();
        assert_eq!(digits, typed.iter().collect::<Vec<_>>());
        assert!(RecoveryCodeRules::check_lines(&typed[..4]).is_none());
        typed[0] = "0123".into();
        assert!(RecoveryCodeRules::check_lines(&typed).is_none());
    }

    fn is_typo(line_number: u8, digits: String) -> bool {
        let line = TestLine {
            line_number,
            digits,
        };
        RecoveryCodeRules::check_line(&line) == Err(Typo { line_number })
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
