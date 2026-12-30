//! Translates between busy blocks and the document of the family area.

use std::collections::{BTreeMap, BTreeSet};

use automerge::{ROOT, ScalarValue};
use jiff::civil::Date;

use crate::{
    area_schema as schema,
    busy_reason_codec::BusyReasonCodec,
    document_fields::values,
    entry_fields::{EntryFields, Fields},
    event::{BusyBlock, BusyLabel, BusyTime},
    event_time_codec::EventTimeCodec,
    household::{AreaDocument, BusyId, MemberId},
};

/// Writes and reads busy blocks, each field on its own like those of an event.
#[derive(Debug)]
pub struct BusyBlockDocumentMapper;

impl BusyBlockDocumentMapper {
    /// Writes only what differs, so that nothing changes if the event has
    /// only another title.
    pub fn write(mut area: AreaDocument, block: &BusyBlock) -> AreaDocument {
        let prefix = schema::busy_prefix(block.busy_id);
        let stored = EntryFields::read(&area.document, &prefix);
        let wanted = encode(block);
        let removed = excluded_fields(&stored).filter(|field| !wanted.contains_key(*field));
        let mut changes: Vec<_> = removed.map(|field| (field.clone(), None)).collect();
        for (field, value) in wanted {
            if stored.get(&field) != Some(&value) {
                changes.push((field, Some(value)));
            }
        }
        if read_label(&area, block.busy_id) != block.label {
            // Emptied, never removed: a title written elsewhere at the same
            // time would win against a removal.
            let label = BusyReasonCodec::encode_label(block.label.as_ref());
            changes.push((schema::LABEL.into(), Some(label.into())));
        }
        EntryFields::write(&mut area.document, &prefix, changes);
        area
    }

    /// Every block that says who is busy and when, ordered by identifier.
    pub fn list(area: &AreaDocument) -> Vec<BusyBlock> {
        EntryFields::list_ids(&area.document, schema::BUSY)
            .iter()
            .filter_map(|id| Self::find(area, BusyId::parse(id)?))
            .collect()
    }

    /// `None` if it does not say who is busy and when.
    pub fn find(area: &AreaDocument, busy_id: BusyId) -> Option<BusyBlock> {
        let fields = EntryFields::read(&area.document, &schema::busy_prefix(busy_id));
        decode(busy_id, &fields, read_label(area, busy_id))
    }

    /// Also if there is none.
    pub fn remove(mut area: AreaDocument, busy_id: BusyId) -> AreaDocument {
        EntryFields::remove(&mut area.document, &schema::busy_prefix(busy_id));
        area
    }
}

/// Nothing if two own devices wrote different ones at the same time: one of
/// them may have wanted to tell less.
fn read_label(area: &AreaDocument, busy_id: BusyId) -> Option<BusyLabel> {
    let key = format!("{}{}", schema::busy_prefix(busy_id), schema::LABEL);
    values(&area.document, &ROOT, &key)
        .map(|(value, _)| BusyReasonCodec::decode_label(value.as_str()?))
        .reduce(|one, other| one.filter(|one| Some(one) == other.as_ref()))
        .flatten()
}

fn encode(block: &BusyBlock) -> BTreeMap<String, ScalarValue> {
    let mut fields = BTreeMap::from([
        (
            schema::MEMBER_ID.to_owned(),
            block.member_id.to_string().into(),
        ),
        (
            schema::TIME.to_owned(),
            EventTimeCodec::encode_busy(&block.time).into(),
        ),
    ]);
    if let BusyTime::Recurring { excluded_days, .. } = &block.time {
        let days = excluded_days.iter();
        fields.extend(days.map(|day| (format!("{}{day}", schema::EXCLUDED), true.into())));
    }
    fields
}

fn decode(busy_id: BusyId, fields: &Fields, label: Option<BusyLabel>) -> Option<BusyBlock> {
    let text = |field: &str| fields.get(field)?.as_str();
    let days = excluded_fields(fields);
    let excluded_days: BTreeSet<Date> = days
        .filter(|field| fields[*field].as_bool() == Some(true))
        .filter_map(|field| field[schema::EXCLUDED.len()..].parse().ok())
        .collect();
    Some(BusyBlock {
        busy_id,
        member_id: MemberId::parse(text(schema::MEMBER_ID)?)?,
        time: EventTimeCodec::decode_busy(text(schema::TIME)?, excluded_days)?,
        label,
    })
}

fn excluded_fields(fields: &Fields) -> impl Iterator<Item = &String> {
    let fields = fields.keys();
    fields.filter(|field| field.starts_with(schema::EXCLUDED))
}

#[cfg(test)]
mod tests {
    use automerge::{AutoCommit, ROOT, ReadDoc};

    use super::*;
    use crate::{
        event::{BusyCategory, test_data::*},
        household::{AreaId, Timestamp},
    };

    fn area() -> AreaDocument {
        AreaDocument {
            area_id: AreaId::from_bytes([1; 16]),
            document: AutoCommit::new(),
        }
    }

    fn block(time: BusyTime) -> BusyBlock {
        BusyBlock {
            busy_id: BusyId::from_bytes([9; 16]),
            member_id: MemberId::from_bytes([1; 16]),
            time,
            label: None,
        }
    }

    fn weekly(excluded_days: &[Date]) -> BusyBlock {
        block(BusyTime::Recurring {
            time: afternoon(DAY),
            recurrence: every_tuesday(None),
            excluded_days: excluded_days.iter().copied().collect(),
        })
    }

    #[test]
    fn a_block_comes_back_after_every_change_and_can_be_removed() {
        let at = |unix_millis| Timestamp { unix_millis };
        let span = block(BusyTime::Span {
            from: at(5),
            until: at(6),
        });
        let next = DAY.tomorrow().unwrap();
        let mut area = area();
        for block in [span.clone(), weekly(&[DAY, next]), weekly(&[next]), span] {
            area = BusyBlockDocumentMapper::write(area, &block);
            assert_eq!(
                BusyBlockDocumentMapper::list(&area),
                std::slice::from_ref(&block)
            );
        }
        let other = BusyId::from_bytes([8; 16]);
        let area = BusyBlockDocumentMapper::remove(area, other);
        assert_eq!(BusyBlockDocumentMapper::list(&area).len(), 1);
        let area = BusyBlockDocumentMapper::remove(area, BusyId::from_bytes([9; 16]));
        assert_eq!(area.document.keys(ROOT).count(), 0);
    }

    fn labelled(label: Option<BusyLabel>) -> BusyBlock {
        BusyBlock {
            label,
            ..weekly(&[])
        }
    }

    fn title(text: &str) -> Option<BusyLabel> {
        Some(BusyLabel::Text(text.into()))
    }

    #[test]
    fn a_label_comes_back_after_every_change() {
        let doctor = Some(BusyLabel::Category(BusyCategory::Doctor));
        let mut area = area();
        for label in [title("Judo"), doctor, None, title("Judo"), title("Chess")] {
            let block = labelled(label);
            area = BusyBlockDocumentMapper::write(area, &block);
            assert_eq!(BusyBlockDocumentMapper::list(&area), [block]);
        }
    }

    /// Two own devices change the block without knowing of each other.
    #[test]
    fn a_label_that_is_in_doubt_is_not_shown() {
        let merge = |labels: [Option<BusyLabel>; 2]| {
            let mut one = BusyBlockDocumentMapper::write(area(), &labelled(title("Judo")));
            one.document.commit();
            let other = AreaDocument {
                document: one.document.fork(),
                ..one
            };
            let [first, second] = labels.map(labelled);
            let mut one = BusyBlockDocumentMapper::write(one, &first);
            let mut other = BusyBlockDocumentMapper::write(other, &second);
            one.document.merge(&mut other.document).unwrap();
            let label = BusyBlockDocumentMapper::list(&one).remove(0).label;
            // Whoever decides again is heard.
            let one = BusyBlockDocumentMapper::write(one, &labelled(title("Chess")));
            assert_eq!(
                BusyBlockDocumentMapper::list(&one),
                [labelled(title("Chess"))]
            );
            label
        };
        for labels in [
            [None, title("Secret")],
            [title("Secret"), None],
            [title("Secret"), title("Other")],
        ] {
            assert_eq!(merge(labels), None);
        }
        assert_eq!(merge([title("Go"), title("Go")]), title("Go"));
    }

    #[test]
    fn a_label_of_a_newer_app_is_left_alone() {
        let prefix = schema::busy_prefix(weekly(&[]).busy_id);
        for (stored, label) in [
            (
                "category:music",
                Some(BusyLabel::Category(BusyCategory::Unknown)),
            ),
            ("place:Gym", None),
        ] {
            let mut area = BusyBlockDocumentMapper::write(area(), &weekly(&[]));
            let newer = [(schema::LABEL.to_owned(), Some(stored.into()))];
            EntryFields::write(&mut area.document, &prefix, newer);
            assert_eq!(
                BusyBlockDocumentMapper::list(&area),
                [labelled(label.clone())]
            );
            let area = BusyBlockDocumentMapper::write(area, &labelled(label));
            let fields = EntryFields::read(&area.document, &prefix);
            assert_eq!(fields[schema::LABEL].as_str(), Some(stored));
        }
    }

    #[test]
    fn writing_the_same_block_again_changes_nothing() {
        let block = weekly(&[DAY]);
        let mut area = BusyBlockDocumentMapper::write(area(), &block);
        let heads = area.document.get_heads();
        let mut area = BusyBlockDocumentMapper::write(area, &block);
        assert_eq!(area.document.get_heads(), heads);
    }

    #[test]
    fn a_block_that_cannot_be_read_is_left_out() {
        let written = BusyBlockDocumentMapper::write(area(), &weekly(&[]));
        for field in [schema::MEMBER_ID, schema::TIME] {
            for value in [None, Some(1.into()), Some("moon".into())] {
                let mut area = written.clone();
                let prefix = schema::busy_prefix(BusyId::from_bytes([9; 16]));
                EntryFields::write(&mut area.document, &prefix, [(field.into(), value)]);
                assert_eq!(BusyBlockDocumentMapper::list(&area), []);
            }
        }
    }

    #[test]
    fn a_day_that_is_not_marked_takes_place() {
        let mut area = BusyBlockDocumentMapper::write(area(), &weekly(&[]));
        let prefix = schema::busy_prefix(weekly(&[]).busy_id);
        let mark = [(
            format!("{}2027-01-12", schema::EXCLUDED),
            Some(false.into()),
        )];
        EntryFields::write(&mut area.document, &prefix, mark);
        assert_eq!(BusyBlockDocumentMapper::list(&area), [weekly(&[])]);
    }
}
