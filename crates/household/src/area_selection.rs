//! Which area an entry belongs to.

use mentalibra_core::{household::AreaId, visibility::Visibility};
use mentalibra_store::keys::{KeyedArea, Keyring};

use crate::session::OpenHousehold;

/// An open area and who sees what is in it.
#[derive(Debug, Clone)]
pub struct VisibleArea {
    pub area: KeyedArea,
    pub visibility: Visibility,
}

/// Chooses among the open areas. Which private area is the own one says the
/// keyring: any device of the household can change the family area. Everything
/// else that is open, the vault for example, is left alone.
#[derive(Debug)]
pub struct AreaSelection;

impl AreaSelection {
    /// The family area and, if it is open, the own private one.
    pub fn list(open: OpenHousehold) -> Vec<VisibleArea> {
        let OpenHousehold {
            keyring,
            area_keys,
            documents,
        } = open;
        documents
            .into_iter()
            .filter_map(|document| {
                let visibility = find_visibility(&keyring, document.area_id)?;
                let mut keys = area_keys.iter();
                let key = keys.find(|key| key.area_id == document.area_id)?.clone();
                let area = KeyedArea { document, key };
                Some(VisibleArea { area, visibility })
            })
            .collect()
    }

    /// The area an entry belongs to. `None` if that is the private one and it
    /// is closed: the app PIN opens it.
    pub fn choose(areas: Vec<VisibleArea>, visibility: Visibility) -> Option<KeyedArea> {
        let mut areas = areas.into_iter();
        areas
            .find(|visible| visible.visibility == visibility)
            .map(|visible| visible.area)
    }
}

fn find_visibility(keyring: &Keyring, area_id: AreaId) -> Option<Visibility> {
    if area_id == keyring.family_key.area_id {
        Some(Visibility::Shared)
    } else if area_id == keyring.personal_key_wrapped.area_id {
        Some(Visibility::Private)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        household::AreaDocument, household_document_mapper::HouseholdDocumentMapper,
    };
    use mentalibra_store::{keys::AreaKey, secret_provider::SecretProvider};

    use super::*;
    use crate::{session::Session, setup_interactors::test_data::*};

    fn founded() -> (TestDevice, Session) {
        let device = TestDevice::new();
        let session = Session::default();
        let mut app = device.launch_app(&session);
        app.create_household(&draft(), PIN).unwrap();
        (device, session)
    }

    /// The identifiers of the family area and the private one.
    fn ids(session: &Session) -> (AreaId, AreaId) {
        let keyring = session.read_locked_keyring();
        let private = keyring.personal_key_wrapped.area_id;
        (keyring.family_key.area_id, private)
    }

    fn chosen(open: OpenHousehold, visibility: Visibility) -> Option<AreaId> {
        let area = AreaSelection::choose(AreaSelection::list(open), visibility)?;
        assert_eq!(area.key.area_id, area.document.area_id);
        Some(area.document.area_id)
    }

    fn listed(open: OpenHousehold) -> Vec<(AreaId, Visibility)> {
        let areas = AreaSelection::list(open).into_iter();
        areas
            .map(|visible| (visible.area.document.area_id, visible.visibility))
            .collect()
    }

    #[test]
    fn a_shared_entry_goes_to_the_family_and_a_private_one_to_the_own_area() {
        let (_device, session) = founded();
        let (family, private) = ids(&session);
        let open = || session.read_open_household();
        assert_eq!(chosen(open(), Visibility::Shared), Some(family));
        assert_eq!(chosen(open(), Visibility::Private), Some(private));
    }

    #[test]
    fn a_closed_private_area_is_not_there() {
        let (_device, session) = founded();
        let (family, _) = ids(&session);
        session.forget_private_area();
        let open = || session.read_open_household();
        assert_eq!(chosen(open(), Visibility::Shared), Some(family));
        assert_eq!(chosen(open(), Visibility::Private), None);
        assert_eq!(listed(open()), [(family, Visibility::Shared)]);
    }

    /// Opens the area in front of all others.
    fn open_first(open: &mut OpenHousehold, key: AreaKey, document: AreaDocument) {
        open.area_keys.insert(0, key);
        open.documents.insert(0, document);
    }

    #[test]
    fn no_other_open_area_is_ever_used() {
        let (_device, session) = founded();
        let (family, private) = ids(&session);
        let open = || {
            let mut open = session.read_open_household();
            let vault = SecretProvider::draw_vault_secrets().area_key;
            let document = HouseholdDocumentMapper::write_vault_document(vault.area_id);
            open_first(&mut open, vault, document);
            // Another device claims in the family area that this one is ours.
            let foreign = SecretProvider::draw_personal_key();
            let member =
                HouseholdDocumentMapper::read_household(&open.documents).members[0].clone();
            let area = mentalibra_core::household::Area {
                area_id: foreign.area_id,
                member_id: member.member_id,
            };
            open.documents = open
                .documents
                .into_iter()
                .map(|document| {
                    if document.area_id == family {
                        HouseholdDocumentMapper::write_area(document, &area)
                    } else {
                        document
                    }
                })
                .collect();
            let now = mentalibra_core::household::Timestamp { unix_millis: 1 };
            let document = HouseholdDocumentMapper::write_private_document(&area, now);
            open_first(&mut open, foreign, document);
            open
        };
        assert_eq!(chosen(open(), Visibility::Shared), Some(family));
        assert_eq!(chosen(open(), Visibility::Private), Some(private));
        let own = [(family, Visibility::Shared), (private, Visibility::Private)];
        assert_eq!(listed(open()), own);
    }
}
