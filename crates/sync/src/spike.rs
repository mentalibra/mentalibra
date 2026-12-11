//! The single shared entry of the M0 sync spike (issue #1).
//!
//! The whole household data model comes in M1 (issue #9). Until then the
//! spike syncs one text value under one key of an Automerge document.

use automerge::{AutoCommit, ROOT, ReadDoc, transaction::Transactable};

use crate::SyncError;

/// Key of the entry in the document root.
pub const ENTRY_KEY: &str = "entry";

/// Current text of the entry, empty if nobody has written it yet.
///
/// If two devices change the entry while apart, Automerge picks the same
/// winner on both sides once they have synced.
pub fn entry_text(doc: &AutoCommit) -> String {
    doc.get(ROOT, ENTRY_KEY)
        .ok()
        .flatten()
        .and_then(|(value, _)| value.into_string().ok())
        .unwrap_or_default()
}

/// Replaces the text of the entry.
pub fn set_entry_text(doc: &mut AutoCommit, text: &str) -> Result<(), SyncError> {
    doc.put(ROOT, ENTRY_KEY, text)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use automerge::sync::{self, SyncDoc};

    use super::*;

    fn sync_docs(a: &mut AutoCommit, b: &mut AutoCommit) {
        let (mut sa, mut sb) = (sync::State::new(), sync::State::new());
        loop {
            let ab = a.sync().generate_sync_message(&mut sa);
            if let Some(m) = ab.clone() {
                b.sync().receive_sync_message(&mut sb, m).unwrap();
            }
            let ba = b.sync().generate_sync_message(&mut sb);
            if let Some(m) = ba.clone() {
                a.sync().receive_sync_message(&mut sa, m).unwrap();
            }
            if ab.is_none() && ba.is_none() {
                break;
            }
        }
    }

    #[test]
    fn new_document_has_empty_entry() {
        assert_eq!(entry_text(&AutoCommit::new()), "");
    }

    #[test]
    fn set_text_is_read_back() {
        let mut doc = AutoCommit::new();
        set_entry_text(&mut doc, "Buy milk").unwrap();
        assert_eq!(entry_text(&doc), "Buy milk");
        set_entry_text(&mut doc, "Buy bread").unwrap();
        assert_eq!(entry_text(&doc), "Buy bread");
    }

    #[test]
    fn non_text_value_reads_as_empty() {
        let mut doc = AutoCommit::new();
        doc.put(ROOT, ENTRY_KEY, 42).unwrap();
        assert_eq!(entry_text(&doc), "");
    }

    #[test]
    fn concurrent_edits_converge_to_the_same_text() {
        let mut a = AutoCommit::new();
        let mut b = AutoCommit::new();
        set_entry_text(&mut a, "from phone").unwrap();
        set_entry_text(&mut b, "from laptop").unwrap();
        sync_docs(&mut a, &mut b);
        assert_eq!(entry_text(&a), entry_text(&b));
        assert!(["from phone", "from laptop"].contains(&entry_text(&a).as_str()));
    }
}
