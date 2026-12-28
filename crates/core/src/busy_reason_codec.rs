//! What a document says about why somebody is busy.

use crate::{
    event::{BusyCategory, BusyLabel, BusyReason},
    event_rules::MAX_TEXT_CHARS,
};

/// Translates the reason at the event and the label at the block. An app that
/// does not know a value shows less, never more.
#[derive(Debug)]
pub(crate) struct BusyReasonCodec;

const BUSY_ONLY: &str = "busy_only";
const TITLE: &str = "title";
const NO_LABEL: &str = "";
const CATEGORY: &str = "category:";
const TEXT: &str = "text:";

const CATEGORIES: [(BusyCategory, &str); 6] = [
    (BusyCategory::Work, "work"),
    (BusyCategory::Doctor, "doctor"),
    (BusyCategory::Sport, "sport"),
    (BusyCategory::Travel, "travel"),
    (BusyCategory::Meeting, "meeting"),
    (BusyCategory::Unknown, "unknown"),
];

impl BusyReasonCodec {
    pub fn encode_reason(reason: BusyReason) -> String {
        match reason {
            BusyReason::BusyOnly => BUSY_ONLY.into(),
            BusyReason::Category(category) => encode_category(category),
            BusyReason::Title => TITLE.into(),
        }
    }

    pub fn decode_reason(stored: &str) -> BusyReason {
        if stored == TITLE {
            return BusyReason::Title;
        }
        decode_category(stored).map_or(BusyReason::BusyOnly, BusyReason::Category)
    }

    pub fn encode_label(label: Option<&BusyLabel>) -> String {
        match label {
            None => NO_LABEL.into(),
            Some(BusyLabel::Category(category)) => encode_category(*category),
            Some(BusyLabel::Text(text)) => format!("{TEXT}{text}"),
        }
    }

    /// A text is never longer than a title: another device can write anything.
    pub fn decode_label(stored: &str) -> Option<BusyLabel> {
        if let Some(text) = stored.strip_prefix(TEXT) {
            return Some(BusyLabel::Text(text.chars().take(MAX_TEXT_CHARS).collect()));
        }
        decode_category(stored).map(BusyLabel::Category)
    }
}

fn encode_category(category: BusyCategory) -> String {
    let mut words = CATEGORIES.iter();
    let known = words.find(|(known, _)| *known == category);
    format!("{CATEGORY}{}", known.map_or("", |(_, word)| *word))
}

fn decode_category(stored: &str) -> Option<BusyCategory> {
    let stored = stored.strip_prefix(CATEGORY)?;
    let mut words = CATEGORIES.iter();
    let known = words.find(|(_, word)| *word == stored);
    Some(known.map_or(BusyCategory::Unknown, |(category, _)| *category))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reason_and_every_label_comes_back() {
        let text = BusyLabel::Text("category:Judo".into());
        assert_eq!(decode_encoded(Some(text.clone())), Some(text));
        assert_eq!(decode_encoded(None), None);
        for reason in [BusyReason::BusyOnly, BusyReason::Title] {
            let stored = BusyReasonCodec::encode_reason(reason);
            assert_eq!(BusyReasonCodec::decode_reason(&stored), reason);
        }
        for (category, _) in CATEGORIES {
            let stored = BusyReasonCodec::encode_reason(BusyReason::Category(category));
            let reason = BusyReasonCodec::decode_reason(&stored);
            assert_eq!(reason, BusyReason::Category(category));
            let label = Some(BusyLabel::Category(category));
            assert_eq!(decode_encoded(label.clone()), label);
        }
    }

    fn decode_encoded(label: Option<BusyLabel>) -> Option<BusyLabel> {
        BusyReasonCodec::decode_label(&BusyReasonCodec::encode_label(label.as_ref()))
    }

    /// Other versions read the same words.
    #[test]
    fn the_words_in_the_document_stay() {
        let doctor = BusyReason::Category(BusyCategory::Doctor);
        let reasons = [BusyReason::BusyOnly, doctor, BusyReason::Title];
        assert_eq!(
            reasons.map(BusyReasonCodec::encode_reason),
            ["busy_only", "category:doctor", "title"]
        );
        let text = BusyLabel::Text("Judo".into());
        assert_eq!(BusyReasonCodec::encode_label(Some(&text)), "text:Judo");
    }

    #[test]
    fn what_a_newer_app_wrote_shows_less_and_never_more() {
        let unknown = BusyReason::Category(BusyCategory::Unknown);
        assert_eq!(BusyReasonCodec::decode_reason("category:music"), unknown);
        assert_eq!(
            BusyReasonCodec::decode_reason("place"),
            BusyReason::BusyOnly
        );
        assert_eq!(
            BusyReasonCodec::decode_label("category:music"),
            Some(BusyLabel::Category(BusyCategory::Unknown))
        );
        assert_eq!(BusyReasonCodec::decode_label("place:Gym"), None);
    }

    #[test]
    fn a_text_of_another_device_is_cut_off() {
        let stored = format!("text:{}", "ü".repeat(1_000_000));
        let label = BusyReasonCodec::decode_label(&stored);
        assert_eq!(label, Some(BusyLabel::Text("ü".repeat(200))));
    }
}
