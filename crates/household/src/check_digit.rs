//! The check digit of a line on the recovery sheet.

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

/// The digit that brings the checksum to zero. Starts with the line number, so
/// that a line is only valid in its own place.
pub fn check_digit(line_number: u8, digits: &[u8]) -> u8 {
    digits
        .iter()
        .fold(DAMM[0][usize::from(line_number)], |checksum, &digit| {
            DAMM[usize::from(checksum)][usize::from(digit)]
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Guards sheets already printed: "572" has the check digit 4 in Damm's own
    /// example, so line 0 of it would end in 4.
    #[test]
    fn check_digit_follows_damm() {
        assert_eq!(check_digit(0, &[5, 7, 2]), 4);
        assert_eq!(check_digit(0, &[5, 7, 2, 4]), 0);
    }
}
