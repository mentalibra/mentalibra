//! Translates between reminder preferences and the family document.

use automerge::ROOT;

use crate::{
    area_schema::reminders_key,
    document_fields::{put, text},
    household::{AreaDocument, MemberId},
    reminder::ReminderPreferences,
};

/// Writes and reads the preferences of a member as one JSON text. Times make
/// sense only together, so that two devices must not mix them.
#[derive(Debug)]
pub struct ReminderDocumentMapper;

impl ReminderDocumentMapper {
    pub fn write(
        mut area: AreaDocument,
        member_id: MemberId,
        preferences: &ReminderPreferences,
    ) -> AreaDocument {
        let json = serde_json::to_string(preferences).expect("plain data can always be written");
        put(&mut area.document, &ROOT, &reminders_key(member_id), json);
        area
    }

    /// `None` if there are none, or if this app cannot read them.
    pub fn find(area: &AreaDocument, member_id: MemberId) -> Option<ReminderPreferences> {
        let json = text(&area.document, &ROOT, &reminders_key(member_id))?;
        serde_json::from_str(&json).ok()
    }
}

#[cfg(test)]
mod tests {
    use automerge::AutoCommit;

    use super::*;
    use crate::{household::AreaId, reminder::USUAL_PREFERENCES};

    const ME: MemberId = MemberId::from_bytes([1; 16]);
    const PARTNER: MemberId = MemberId::from_bytes([2; 16]);

    fn empty_area() -> AreaDocument {
        AreaDocument {
            area_id: AreaId::from_bytes([1; 16]),
            document: AutoCommit::new(),
        }
    }

    #[test]
    fn every_member_has_own_preferences() {
        let mine = ReminderPreferences {
            is_push_on: false,
            morning_summary_at: None,
            event_lead_minutes: 10,
            ..USUAL_PREFERENCES
        };
        let area = ReminderDocumentMapper::write(empty_area(), ME, &mine);
        assert_eq!(ReminderDocumentMapper::find(&area, ME), Some(mine));
        assert_eq!(ReminderDocumentMapper::find(&area, PARTNER), None);
    }

    #[test]
    fn what_makes_no_sense_counts_as_missing() {
        for json in [
            "",
            "{}",
            r#"{"is_push_on":true,"morning_summary_at":"25:00","quiet_from":"21:00","quiet_until":"07:00","event_lead_minutes":30}"#,
        ] {
            let mut area = empty_area();
            put(&mut area.document, &ROOT, &reminders_key(ME), json);
            assert_eq!(ReminderDocumentMapper::find(&area, ME), None);
        }
    }
}
