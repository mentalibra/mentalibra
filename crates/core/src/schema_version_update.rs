//! Moves an area to the layout that its next entry needs.

use automerge::{AutoCommit, ROOT};

use crate::{
    area_schema::{SCHEMA, SCHEMA_VERSION},
    document_fields::{number, put},
};

/// Raises the version, which `SchemaVersionRules` allows every device.
#[derive(Debug)]
pub(crate) struct SchemaVersionUpdate;

impl SchemaVersionUpdate {
    /// To the highest version of this app. After that, older apps neither take
    /// the area over nor misread it.
    pub fn raise(document: &mut AutoCommit) {
        if number(document, &ROOT, SCHEMA) != Some(SCHEMA_VERSION) {
            put(document, &ROOT, SCHEMA, SCHEMA_VERSION);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        household_document_mapper::test_data::founding_documents,
        schema_version_rules::SchemaVersionRules,
    };

    #[test]
    fn every_device_accepts_the_higher_version() {
        let start = founding_documents().remove(0).document;
        let mut raised = start.clone();
        SchemaVersionUpdate::raise(&mut raised);
        assert_eq!(number(&raised, &ROOT, SCHEMA), Some(SCHEMA_VERSION));
        assert!(SchemaVersionRules::is_known(&raised));
        assert!(SchemaVersionRules::may_follow(&start, &raised));
        let before = raised.get_heads();
        SchemaVersionUpdate::raise(&mut raised);
        assert_eq!(raised.get_heads(), before, "once is enough");
    }
}
