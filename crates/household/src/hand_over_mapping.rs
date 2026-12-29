//! Turns what a page sends about handing over into core types, and back.

use mentalibra_core::{
    hand_over::HandOver, household::MemberId, offer_rules::OfferRules, responsibility::PartOwner,
};

use crate::dialog::{HandOverInput, PartOwnerInput};

/// Spaces around the note are left out.
impl From<HandOverInput> for HandOver {
    fn from(input: HandOverInput) -> Self {
        Self {
            parts: input.parts.into_iter().collect(),
            to: (&input.to).into(),
            note: input.note.trim().to_owned(),
        }
    }
}

/// As much of a note as can be kept. The page does not take more, but another
/// device can send any text.
pub fn shorten_note(note: &str) -> String {
    note.chars().take(OfferRules::MAX_NOTE_CHARS).collect()
}

/// The page hands back identifiers it was given. Anything else names nobody.
impl From<&PartOwnerInput> for PartOwner {
    fn from(input: &PartOwnerInput) -> Self {
        match input {
            PartOwnerInput::Member(member_id) => {
                MemberId::parse(member_id).map_or(Self::Nobody, Self::Member)
            }
            PartOwnerInput::Mentalibra => Self::Mentalibra,
            PartOwnerInput::Nobody => Self::Nobody,
        }
    }
}

impl From<PartOwner> for PartOwnerInput {
    fn from(owner: PartOwner) -> Self {
        match owner {
            PartOwner::Member(member_id) => Self::Member(member_id.to_string()),
            PartOwner::Mentalibra => Self::Mentalibra,
            PartOwner::Nobody => Self::Nobody,
        }
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::responsibility::OwnerPart::{Doing, Remembering};

    use super::*;

    const ALEX: MemberId = MemberId::from_bytes([2; 16]);

    #[test]
    fn everybody_comes_back_as_who_they_were() {
        for owner in [
            PartOwner::Member(ALEX),
            PartOwner::Mentalibra,
            PartOwner::Nobody,
        ] {
            assert_eq!(PartOwner::from(&PartOwnerInput::from(owner)), owner);
        }
        let odd = PartOwnerInput::Member("Alex".into());
        assert_eq!(PartOwner::from(&odd), PartOwner::Nobody);
    }

    #[test]
    fn a_hand_over_names_each_part_once() {
        let input = HandOverInput {
            responsibility_id: String::new(),
            parts: vec![Doing, Remembering, Doing],
            to: PartOwnerInput::Mentalibra,
            note: " Please ".into(),
        };
        let expected = HandOver {
            parts: [Remembering, Doing].into(),
            to: PartOwner::Mentalibra,
            note: "Please".into(),
        };
        assert_eq!(HandOver::from(input), expected);
    }

    #[test]
    fn a_note_is_cut_off_after_whole_characters() {
        assert_eq!(shorten_note(&"ü".repeat(501)), "ü".repeat(500));
    }
}
