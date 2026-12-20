//! The form of an invitation that people type.

use mentalibra_store::keys::{HouseholdInvitationSecret, INVITATION_SYMBOLS};

/// Crockford's Base32: no I, L, O or U, which are easily mistaken.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const GROUP: usize = 4;

/// The code has a typo or is no invitation code at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidCode;

/// Translates between an invitation secret and its code.
#[derive(Debug)]
pub struct HouseholdInvitationCodec;

impl HouseholdInvitationCodec {
    /// The code with its check character, such as `ABCD-EFGH-JKMN-PQRS`.
    pub fn encode_invitation_code(secret: &HouseholdInvitationSecret) -> String {
        let symbols = secret.expose();
        let code: Vec<u8> = symbols
            .iter()
            .chain([&times_two(checksum(symbols))])
            .map(|&symbol| ALPHABET[usize::from(symbol)])
            .collect();
        code.chunks(GROUP)
            .map(String::from_utf8_lossy)
            .collect::<Vec<_>>()
            .join("-")
    }

    /// The secret in a typed code. Ignores case, spaces and hyphens, and reads
    /// the letters I, L and O as the digits they look like.
    pub fn decode_invitation_code(code: &str) -> Result<HouseholdInvitationSecret, InvalidCode> {
        let symbols: Vec<u8> = code
            .chars()
            .filter(|character| !character.is_whitespace() && *character != '-')
            .map(symbol)
            .collect::<Option<_>>()
            .ok_or(InvalidCode)?;
        let (_, secret) = symbols.split_last().ok_or(InvalidCode)?;
        let secret: [u8; INVITATION_SYMBOLS] = secret.try_into().map_err(|_| InvalidCode)?;
        if checksum(&symbols) == 0 {
            Ok(HouseholdInvitationSecret::new(secret))
        } else {
            Err(InvalidCode)
        }
    }
}

fn symbol(character: char) -> Option<u8> {
    let character = match character.to_ascii_uppercase() {
        'I' | 'L' => '1',
        'O' => '0',
        other => other,
    };
    let position = ALPHABET
        .iter()
        .position(|&symbol| char::from(symbol) == character)?;
    u8::try_from(position).ok()
}

/// Each symbol counts with another power of two in the field with 32 elements.
/// So a single wrong symbol or two swapped ones always change the result.
fn checksum(symbols: &[u8]) -> u8 {
    symbols
        .iter()
        .fold(0, |checksum, symbol| times_two(checksum) ^ symbol)
}

/// Multiplies in the field with 32 elements, modulo x^5 + x^2 + 1.
const fn times_two(value: u8) -> u8 {
    let doubled = value << 1;
    if doubled < 32 {
        doubled
    } else {
        doubled ^ 0b10_0101
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_store::secret_provider::SecretProvider;

    use super::*;

    fn decode(code: &str) -> Result<HouseholdInvitationSecret, InvalidCode> {
        HouseholdInvitationCodec::decode_invitation_code(code)
    }

    fn code_of(secret: &HouseholdInvitationSecret) -> String {
        HouseholdInvitationCodec::encode_invitation_code(secret)
    }

    #[test]
    fn code_is_read_back_in_any_notation() {
        for _ in 0..50 {
            let secret = SecretProvider::draw_invitation_secret();
            let code = code_of(&secret);
            assert_eq!(code.len(), 19);
            assert_eq!(code.matches('-').count(), 3);
            assert_eq!(decode(&code).as_ref(), Ok(&secret));
            assert_eq!(decode(&code.to_lowercase()).as_ref(), Ok(&secret));
            assert_eq!(decode(&code.replace('-', "")).as_ref(), Ok(&secret));
            assert_eq!(decode(&code.replace('-', " ")).as_ref(), Ok(&secret));
        }
    }

    /// Devices with different app versions must agree on this.
    #[test]
    fn code_stays_the_same_across_versions() {
        let mut symbols = [0; INVITATION_SYMBOLS];
        for (symbol, value) in symbols.iter_mut().zip(16..) {
            *symbol = value;
        }
        assert_eq!(
            code_of(&HouseholdInvitationSecret::new(symbols)),
            "GHJK-MNPQ-RSTV-WXY3"
        );
    }

    #[test]
    fn similar_letters_count_as_digits() {
        let mut symbols = [0; INVITATION_SYMBOLS];
        symbols[0] = 1;
        symbols[1] = 1;
        let secret = HouseholdInvitationSecret::new(symbols);
        let code = code_of(&secret);
        assert!(code.starts_with("1100-"));
        let typed = format!("Il{}", code[2..].replace('0', "o"));
        assert_eq!(decode(&typed), Ok(secret));
    }

    #[test]
    fn every_wrong_character_is_found() {
        let code = code_of(&SecretProvider::draw_invitation_secret()).replace('-', "");
        for position in 0..code.len() {
            for &wrong in ALPHABET {
                let mut typed = code.clone().into_bytes();
                if typed[position] == wrong {
                    continue;
                }
                typed[position] = wrong;
                let typed = String::from_utf8(typed).unwrap();
                assert_eq!(decode(&typed), Err(InvalidCode), "{position}");
            }
        }
    }

    #[test]
    fn every_swap_is_found() {
        let code = code_of(&SecretProvider::draw_invitation_secret()).replace('-', "");
        for one in 0..code.len() {
            for other in 0..one {
                let mut typed = code.clone().into_bytes();
                if typed[one] == typed[other] {
                    continue;
                }
                typed.swap(one, other);
                let typed = String::from_utf8(typed).unwrap();
                assert_eq!(decode(&typed), Err(InvalidCode), "{one} and {other}");
            }
        }
    }

    #[test]
    fn anything_else_is_no_code() {
        for code in ["", "-", "0", "000000000000000", "00000000000000000"] {
            assert_eq!(decode(code), Err(InvalidCode), "{code:?}");
        }
        assert!(decode("0000000000000000").is_ok());
        assert_eq!(decode("U000000000000000"), Err(InvalidCode));
        assert_eq!(decode("0000000000000ö00"), Err(InvalidCode));
    }
}
