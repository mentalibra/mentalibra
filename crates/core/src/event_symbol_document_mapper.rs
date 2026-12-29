//! Translates between the pictures of events and the family document.

use std::collections::BTreeMap;

use automerge::{ROOT, ReadDoc};

use crate::{
    area_schema as schema,
    document_fields::{delete, put, text},
    household::{AreaDocument, EventId},
    plan_symbol_rules::PlanSymbolRules,
    week_plan::PlanSymbol,
};

/// Keeps the picture beside the event, not among its fields: those go when a
/// calendar somebody has subscribed to leaves the event out once, and nothing
/// of them may tell another calendar what only this app knows.
#[derive(Debug)]
pub struct EventSymbolDocumentMapper;

impl EventSymbolDocumentMapper {
    /// Without one, the event has no picture any more.
    pub fn write(
        mut area: AreaDocument,
        event_id: EventId,
        symbol: Option<&PlanSymbol>,
    ) -> AreaDocument {
        let key = schema::event_symbol_key(event_id);
        match symbol {
            Some(symbol) => put(&mut area.document, &ROOT, &key, symbol.0.as_str()),
            None => delete(&mut area.document, &ROOT, &key),
        }
        area
    }

    /// Leaves out names that make no sense.
    pub fn list(area: &AreaDocument) -> BTreeMap<EventId, PlanSymbol> {
        let document = &area.document;
        document
            .keys(ROOT)
            .filter_map(|key| {
                let event_id = EventId::parse(key.strip_prefix(schema::EVENT_SYMBOL)?)?;
                let name = text(document, &ROOT, &key)?;
                PlanSymbolRules::is_possible(&name).then_some((event_id, PlanSymbol(name)))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use automerge::AutoCommit;

    use super::*;
    use crate::{event_document_mapper::EventDocumentMapper, household::AreaId};

    fn empty_area() -> AreaDocument {
        AreaDocument {
            area_id: AreaId::from_bytes([1; 16]),
            document: AutoCommit::new(),
        }
    }

    const EVENT: EventId = EventId::from_bytes([1; 16]);

    fn symbol(name: &str) -> PlanSymbol {
        PlanSymbol(name.into())
    }

    #[test]
    fn an_event_has_one_picture_or_none() {
        let area = EventSymbolDocumentMapper::write(empty_area(), EVENT, Some(&symbol("bath")));
        let area = EventSymbolDocumentMapper::write(area, EVENT, Some(&symbol("school")));
        let expected = BTreeMap::from([(EVENT, symbol("school"))]);
        assert_eq!(EventSymbolDocumentMapper::list(&area), expected);
        // The calendar it comes from leaves it out once.
        let area = EventDocumentMapper::remove(area, EVENT);
        assert_eq!(EventSymbolDocumentMapper::list(&area), expected);
        let area = EventSymbolDocumentMapper::write(area, EVENT, None);
        assert_eq!(EventSymbolDocumentMapper::list(&area), BTreeMap::new());
    }

    #[test]
    fn a_name_that_makes_no_sense_is_no_picture() {
        let area = EventSymbolDocumentMapper::write(empty_area(), EVENT, Some(&symbol("<b>")));
        assert_eq!(EventSymbolDocumentMapper::list(&area), BTreeMap::new());
    }
}
