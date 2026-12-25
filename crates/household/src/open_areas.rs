//! The two areas an entry can move between.

use mentalibra_core::{household::AreaDocument, task_move::MovedAreas, visibility::Visibility};
use mentalibra_store::keys::{AreaKey, KeyedArea};

use crate::area_selection::VisibleArea;

/// The family area and the own private one, while both are open.
pub(crate) struct OpenAreas {
    pub documents: MovedAreas,
    family_key: AreaKey,
    private_key: AreaKey,
}

impl OpenAreas {
    /// `None` while the private area is closed.
    pub fn from_list(areas: Vec<VisibleArea>) -> Option<Self> {
        let (family, private): (Vec<_>, Vec<_>) = areas
            .into_iter()
            .partition(|visible| visible.visibility == Visibility::Shared);
        let family = family.into_iter().next()?.area;
        let private = private.into_iter().next()?.area;
        Some(Self {
            documents: MovedAreas {
                family: family.document,
                private: private.document,
            },
            family_key: family.key,
            private_key: private.key,
        })
    }

    /// Ready to be saved, in the same order.
    pub fn with_keys(&self, documents: Vec<AreaDocument>) -> Vec<KeyedArea> {
        documents
            .into_iter()
            .map(|document| {
                let is_private = document.area_id == self.private_key.area_id;
                let key = if is_private {
                    &self.private_key
                } else {
                    &self.family_key
                };
                KeyedArea {
                    key: key.clone(),
                    document,
                }
            })
            .collect()
    }

    pub fn has_private(areas: &[VisibleArea]) -> bool {
        areas
            .iter()
            .any(|visible| visible.visibility == Visibility::Private)
    }

    /// The areas without what earlier moves left behind, and what is to be
    /// saved for that. Without the private area nobody knows.
    pub fn finish_moves(
        mut areas: Vec<VisibleArea>,
        finish: impl FnOnce(&MovedAreas) -> Vec<AreaDocument>,
    ) -> (Vec<VisibleArea>, Vec<KeyedArea>) {
        let steps = Self::from_list(areas.clone())
            .map(|open| open.with_keys(finish(&open.documents)))
            .unwrap_or_default();
        for step in &steps {
            let same = |visible: &&mut VisibleArea| visible.area.key.area_id == step.key.area_id;
            if let Some(visible) = areas.iter_mut().find(same) {
                visible.area = step.clone();
            }
        }
        (areas, steps)
    }
}
