//! Finds the key that belongs to each area document.

use mentalibra_core::household::AreaDocument;

use crate::keys::{AreaKey, KeyedArea};

/// Matches keys to documents.
#[derive(Debug)]
pub struct KeyMatcher;

impl KeyMatcher {
    /// Every document with its key.
    ///
    /// # Panics
    /// If a key is missing. Going on would silently leave out a document.
    pub fn match_keys_to_areas(documents: Vec<AreaDocument>, keys: &[AreaKey]) -> Vec<KeyedArea> {
        documents
            .into_iter()
            .map(|document| {
                let key = keys
                    .iter()
                    .find(|key| key.area_id == document.area_id)
                    .expect("every area has a key")
                    .clone();
                KeyedArea { document, key }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{household_store::test_data::founding_documents, secret_provider::SecretProvider};

    #[test]
    fn every_document_gets_its_own_key() {
        let keys = SecretProvider::draw_new_household_keys();
        let matched = KeyMatcher::match_keys_to_areas(
            founding_documents(&keys),
            &[keys.personal_key, keys.family_key],
        );
        assert_eq!(matched.len(), 2);
        for area in matched {
            assert_eq!(area.document.area_id, area.key.area_id);
        }
    }

    #[test]
    #[should_panic(expected = "every area has a key")]
    fn missing_key_is_not_ignored() {
        let keys = SecretProvider::draw_new_household_keys();
        KeyMatcher::match_keys_to_areas(founding_documents(&keys), &[keys.family_key]);
    }
}
