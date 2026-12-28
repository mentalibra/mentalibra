//! The short number two devices compare while one lets the other in.

use std::fmt;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    device_log::{JoinOffer, Ownership},
    household::JoinRequest,
};

/// Keep the two hashes apart from each other and from anything else.
const COMMITMENT_CONTEXT: &[u8] = b"mentalibra number commitment 1";
const NUMBER_CONTEXT: &[u8] = b"mentalibra comparison number 1";

/// One more than the largest number of six digits.
const NUMBER_COUNT: u64 = 1_000_000;

/// The random share of one device in the number.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComparisonNonce(pub [u8; 32]);

/// The shares of both devices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoncePair {
    pub inviting: ComparisonNonce,
    pub joining: ComparisonNonce,
}

/// Binds the inviting device to its share before it hears the other one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NonceCommitment(pub [u8; 32]);

/// Six digits that are the same on both devices only if they talk to each
/// other.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct ComparisonNumber {
    pub digits: String,
}

/// The inviting device showed another share than the one it was bound to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Broken;

/// The typed number is another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wrong;

impl fmt::Debug for ComparisonNonce {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ComparisonNonce(hidden)")
    }
}

impl fmt::Debug for ComparisonNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ComparisonNumber(hidden)")
    }
}

/// Works out the number and checks what was typed.
///
/// The inviting device commits to its share first and shows it only once it
/// has the share of the other device. So nobody in between can try shares
/// until both numbers are the same.
#[derive(Debug)]
pub struct NumberComparison;

impl NumberComparison {
    pub fn commit(offer: &JoinOffer, inviting: &ComparisonNonce) -> NonceCommitment {
        let mut hash = Sha256::new();
        put_field(&mut hash, COMMITMENT_CONTEXT);
        put_offer(&mut hash, offer);
        put_field(&mut hash, &inviting.0);
        NonceCommitment(hash.finalize().into())
    }

    /// Whether the inviting device kept to its commitment.
    pub fn check_commitment(
        offer: &JoinOffer,
        commitment: &NonceCommitment,
        inviting: &ComparisonNonce,
    ) -> Result<(), Broken> {
        if Self::commit(offer, inviting) == *commitment {
            Ok(())
        } else {
            Err(Broken)
        }
    }

    /// Covers everything both devices have to agree about.
    pub fn calculate(
        offer: &JoinOffer,
        request: &JoinRequest,
        nonces: &NoncePair,
    ) -> ComparisonNumber {
        let mut hash = Sha256::new();
        put_field(&mut hash, NUMBER_CONTEXT);
        put_offer(&mut hash, offer);
        put_field(&mut hash, &request.public_keys.endpoint);
        put_field(&mut hash, &request.public_keys.sealing);
        put_field(&mut hash, request.device_name.as_bytes());
        put_field(&mut hash, &nonces.inviting.0);
        put_field(&mut hash, &nonces.joining.0);
        let digest: [u8; 32] = hash.finalize().into();
        let (start, _) = digest.split_first_chunk().expect("32 bytes hold 8");
        ComparisonNumber {
            digits: format!("{:06}", u64::from_be_bytes(*start) % NUMBER_COUNT),
        }
    }

    /// Spaces and hyphens do not count, as people write them between groups.
    pub fn check_typed_number(number: &ComparisonNumber, typed_number: &str) -> Result<(), Wrong> {
        let is_gap = |c: &char| c.is_whitespace() || *c == '-';
        let digits: String = typed_number.chars().filter(|c| !is_gap(c)).collect();
        if digits == number.digits {
            Ok(())
        } else {
            Err(Wrong)
        }
    }
}

fn put_offer(hash: &mut Sha256, offer: &JoinOffer) {
    put_field(hash, &offer.household_anchor.0);
    put_field(hash, &offer.added_by);
    match offer.ownership {
        Ownership::OwnDevice => put_field(hash, &[0]),
        Ownership::NewPerson => put_field(hash, &[1]),
        Ownership::WithSheet(sheet_id) => {
            put_field(hash, &[2]);
            put_field(hash, &sheet_id.to_bytes());
        }
    }
}

/// With its length in front, so that no two inputs give the same bytes.
fn put_field(hash: &mut Sha256, field: &[u8]) {
    let length = u64::try_from(field.len()).expect("a field fits in memory");
    hash.update(length.to_be_bytes());
    hash.update(field);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        device_log::EntryId,
        household::{DevicePublicKeys, SheetId},
    };

    fn offer() -> JoinOffer {
        JoinOffer {
            household_anchor: EntryId([1; 32]),
            added_by: [2; 32],
            ownership: Ownership::OwnDevice,
        }
    }

    fn request() -> JoinRequest {
        JoinRequest {
            device_name: "Laptop".into(),
            public_keys: DevicePublicKeys {
                endpoint: [3; 32],
                sealing: [4; 32],
            },
            consent: [5; 64],
        }
    }

    fn nonces() -> NoncePair {
        NoncePair {
            inviting: ComparisonNonce([6; 32]),
            joining: ComparisonNonce([7; 32]),
        }
    }

    fn other_offers() -> [JoinOffer; 4] {
        [
            JoinOffer {
                household_anchor: EntryId([9; 32]),
                ..offer()
            },
            JoinOffer {
                added_by: [9; 32],
                ..offer()
            },
            JoinOffer {
                ownership: Ownership::NewPerson,
                ..offer()
            },
            JoinOffer {
                ownership: Ownership::WithSheet(SheetId::from_bytes([9; 16])),
                ..offer()
            },
        ]
    }

    #[test]
    fn everything_both_devices_agree_about_changes_the_number() {
        let number = NumberComparison::calculate(&offer(), &request(), &nonces());
        let mut others: Vec<ComparisonNumber> = other_offers()
            .iter()
            .map(|offer| NumberComparison::calculate(offer, &request(), &nonces()))
            .collect();
        let changes: [fn(&mut JoinRequest, &mut NoncePair); 5] = [
            |request, _| request.device_name.push('s'),
            |request, _| request.public_keys.endpoint[0] ^= 1,
            |request, _| request.public_keys.sealing[0] ^= 1,
            |_, nonces| nonces.inviting.0[31] ^= 1,
            |_, nonces| nonces.joining.0[31] ^= 1,
        ];
        for change in changes {
            let (mut request, mut nonces) = (request(), nonces());
            change(&mut request, &mut nonces);
            others.push(NumberComparison::calculate(&offer(), &request, &nonces));
        }
        let swapped = NoncePair {
            inviting: nonces().joining,
            joining: nonces().inviting,
        };
        others.push(NumberComparison::calculate(&offer(), &request(), &swapped));
        assert!(others.iter().all(|other| *other != number));
        others.sort_by(|a, b| a.digits.cmp(&b.digits));
        others.dedup();
        assert_eq!(others.len(), 10, "and from each other");
    }

    #[test]
    fn a_number_always_has_six_digits() {
        let numbers = (0..200).map(|i| {
            let mut nonces = nonces();
            nonces.joining.0[0] = i;
            NumberComparison::calculate(&offer(), &request(), &nonces).digits
        });
        let numbers: Vec<String> = numbers.collect();
        for number in &numbers {
            assert_eq!(number.len(), 6);
            assert!(number.bytes().all(|byte| byte.is_ascii_digit()));
        }
        assert!(numbers.iter().any(|number| number.starts_with('0')));
        assert!(numbers.iter().any(|number| number.starts_with('9')));
    }

    /// Devices with different versions of the app must see the same number.
    #[test]
    fn number_and_commitment_stay_the_same_across_versions() {
        let number = NumberComparison::calculate(&offer(), &request(), &nonces());
        assert_eq!(number.digits, "964617");
        let NonceCommitment(digest) = NumberComparison::commit(&offer(), &nonces().inviting);
        assert_eq!(digest[..4], [200, 183, 167, 217]);
    }

    #[test]
    fn a_commitment_fits_only_its_share_and_offer() {
        let share = nonces().inviting;
        let commitment = NumberComparison::commit(&offer(), &share);
        let check = |offer, share| NumberComparison::check_commitment(&offer, &commitment, &share);
        assert_eq!(check(offer(), share), Ok(()));
        assert_eq!(check(offer(), nonces().joining), Err(Broken));
        for other in other_offers() {
            assert_eq!(check(other, share), Err(Broken));
        }
    }

    #[test]
    fn a_typed_number_may_have_gaps_but_no_other_digits() {
        let number = ComparisonNumber {
            digits: "012345".into(),
        };
        for typed in ["012345", "012 345", " 012-345\n", "0 1 2 3 4 5"] {
            assert_eq!(NumberComparison::check_typed_number(&number, typed), Ok(()));
        }
        for typed in ["", "12345", "0123456", "012346", "012.345", "٠١٢٣٤٥"] {
            let checked = NumberComparison::check_typed_number(&number, typed);
            assert_eq!(checked, Err(Wrong), "{typed}");
        }
    }

    #[test]
    fn logs_never_show_a_share_or_a_number() {
        let number = ComparisonNumber {
            digits: "012345".into(),
        };
        assert_eq!(format!("{number:?}"), "ComparisonNumber(hidden)");
        assert_eq!(
            format!("{:?}", nonces().inviting),
            "ComparisonNonce(hidden)"
        );
    }
}
