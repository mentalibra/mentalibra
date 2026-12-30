//! Translates between successions of members and the family document.

use automerge::{ROOT, ReadDoc};

use crate::{
    area_schema as schema,
    document_fields::{put, text},
    household::{AreaDocument, MemberId},
    member_succession::MemberSuccession,
};

/// Writes and reads who a former member is today. The entry stays: a device
/// that was offline may name the former one again.
#[derive(Debug)]
pub struct MemberSuccessionDocumentMapper;

impl MemberSuccessionDocumentMapper {
    pub fn write(mut area: AreaDocument, succession: &MemberSuccession) -> AreaDocument {
        let key = format!("{}{}", schema::SUCCESSOR, succession.former_member_id);
        let member_id = succession.member_id.to_string();
        put(&mut area.document, &ROOT, &key, member_id);
        area
    }

    /// Everything readable, ordered by the former identifier. Nothing is
    /// checked yet: any device can write here.
    pub fn list(area: &AreaDocument) -> Vec<MemberSuccession> {
        area.document
            .keys(ROOT)
            .filter_map(|key| {
                let former = MemberId::parse(key.strip_prefix(schema::SUCCESSOR)?)?;
                let member_id = MemberId::parse(&text(&area.document, &ROOT, &key)?)?;
                Some(MemberSuccession {
                    former_member_id: former,
                    member_id,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::household_document_mapper::test_data::founding_documents;

    type Mapper = MemberSuccessionDocumentMapper;

    fn succession(former: u8, member: u8) -> MemberSuccession {
        MemberSuccession {
            former_member_id: MemberId::from_bytes([former; 16]),
            member_id: MemberId::from_bytes([member; 16]),
        }
    }

    #[test]
    fn lists_what_was_written() {
        let family = founding_documents().remove(0);
        assert_eq!(Mapper::list(&family), []);
        let family = Mapper::write(family, &succession(2, 3));
        let family = Mapper::write(family, &succession(1, 3));
        assert_eq!(Mapper::list(&family), [succession(1, 3), succession(2, 3)]);
    }

    #[test]
    fn leaves_out_what_nobody_can_read() {
        let mut family = founding_documents().remove(0);
        let former = MemberId::from_bytes([1; 16]);
        put(
            &mut family.document,
            &ROOT,
            "successor:Alex",
            former.to_string(),
        );
        put(
            &mut family.document,
            &ROOT,
            &format!("successor:{former}"),
            "Alex",
        );
        assert_eq!(Mapper::list(&family), []);
    }
}
