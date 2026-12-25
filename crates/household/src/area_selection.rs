//! Which area an entry belongs to.

use mentalibra_core::{
    household::{AreaDocument, AreaId},
    visibility::Visibility,
};
use mentalibra_store::keys::{KeyedArea, Keyring};

use crate::session::OpenHousehold;

/// The area an entry is written to, and the others it might still be in.
#[derive(Debug)]
pub struct AreaChoice {
    pub target: KeyedArea,
    pub others: Vec<KeyedArea>,
}

/// An open area and who sees what is in it.
#[derive(Debug)]
pub struct VisibleArea {
    pub document: AreaDocument,
    pub visibility: Visibility,
}

/// The private area is closed. The app PIN opens it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrivateAreaLocked;

/// Chooses among the open areas. Which private area is the own one says the
/// keyring: any device of the household can change the family area. Everything
/// else that is open, the vault for example, is left alone.
#[derive(Debug)]
pub struct AreaSelection;

impl AreaSelection {
    pub fn choose(
        open: OpenHousehold,
        visibility: Visibility,
    ) -> Result<AreaChoice, PrivateAreaLocked> {
        let mut target = None;
        let mut others = Vec::new();
        for (area, area_visibility) in own_areas(open) {
            if area_visibility == visibility {
                target = Some(area);
            } else {
                others.push(area);
            }
        }
        // The family area is always open.
        let target = target.ok_or(PrivateAreaLocked)?;
        Ok(AreaChoice { target, others })
    }

    /// The family area and, if it is open, the own private one.
    pub fn list(open: OpenHousehold) -> Vec<VisibleArea> {
        own_areas(open)
            .map(|(area, visibility)| VisibleArea {
                document: area.document,
                visibility,
            })
            .collect()
    }
}

fn own_areas(open: OpenHousehold) -> impl Iterator<Item = (KeyedArea, Visibility)> {
    let OpenHousehold {
        keyring,
        area_keys,
        documents,
    } = open;
    documents.into_iter().filter_map(move |document| {
        let visibility = find_visibility(&keyring, document.area_id)?;
        let mut keys = area_keys.iter();
        let key = keys.find(|key| key.area_id == document.area_id)?.clone();
        Some((KeyedArea { document, key }, visibility))
    })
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
    use mentalibra_core::household_document_mapper::HouseholdDocumentMapper;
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

    fn chosen(choice: &AreaChoice) -> (AreaId, Vec<AreaId>) {
        assert_eq!(choice.target.key.area_id, choice.target.document.area_id);
        let others = choice.others.iter();
        let others = others.map(|area| {
            assert_eq!(area.key.area_id, area.document.area_id);
            area.document.area_id
        });
        (choice.target.document.area_id, others.collect())
    }

    #[test]
    fn a_shared_entry_goes_to_the_family_and_a_private_one_to_the_own_area() {
        let (_device, session) = founded();
        let (family, private) = ids(&session);
        let choose =
            |visibility| AreaSelection::choose(session.read_open_household(), visibility).unwrap();
        assert_eq!(chosen(&choose(Visibility::Shared)), (family, vec![private]));
        assert_eq!(
            chosen(&choose(Visibility::Private)),
            (private, vec![family])
        );
    }

    #[test]
    fn a_closed_private_area_is_neither_target_nor_source() {
        let (_device, session) = founded();
        let (family, _) = ids(&session);
        session.forget_private_area();
        let choose = |visibility| AreaSelection::choose(session.read_open_household(), visibility);
        assert_eq!(
            chosen(&choose(Visibility::Shared).unwrap()),
            (family, vec![])
        );
        assert_eq!(choose(Visibility::Private).unwrap_err(), PrivateAreaLocked);
        let listed = AreaSelection::list(session.read_open_household());
        let listed: Vec<_> = listed
            .iter()
            .map(|area| (area.document.area_id, area.visibility))
            .collect();
        assert_eq!(listed, [(family, Visibility::Shared)]);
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
        let private_choice = AreaSelection::choose(open(), Visibility::Private).unwrap();
        assert_eq!(chosen(&private_choice), (private, vec![family]));
        let shared_choice = AreaSelection::choose(open(), Visibility::Shared).unwrap();
        assert_eq!(chosen(&shared_choice), (family, vec![private]));
        let listed = AreaSelection::list(open()).into_iter();
        let listed: Vec<_> = listed.map(|area| area.document.area_id).collect();
        assert_eq!(listed, [family, private]);
    }
}
