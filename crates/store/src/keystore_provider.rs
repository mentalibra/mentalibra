//! The key store of the operating system.

use std::{collections::HashMap, fmt, sync::Arc};

use keyring_core::{CredentialStore, Entry, Error};
use mentalibra_core::household::StoreProblem;
use zeroize::Zeroizing;

use crate::{
    keys::{MasterKey, Secret},
    secret_provider::draw_bytes,
};

const MASTER_KEY_ENTRY: &str = "master-key";

/// Runs every call to the key store of the system, for a system that is not
/// always ready for it.
pub type KeystoreGuard = fn(&mut dyn FnMut());

/// Keeps the device's master key: Windows Credential Manager or, on Android,
/// preferences encrypted by the Android Keystore.
#[derive(Clone)]
pub struct KeystoreProvider {
    /// `None` if the system offers no key store.
    store: Option<Arc<CredentialStore>>,
    service: String,
    guard: Option<KeystoreGuard>,
}

impl KeystoreProvider {
    /// The key store of this device. `service` names the app, for example by
    /// its bundle identifier, so that apps do not share a master key.
    pub fn for_this_system(service: &str) -> Self {
        Self {
            store: system_store(),
            service: service.to_owned(),
            guard: None,
        }
    }

    /// From now on nobody reaches the key store past `guard`.
    #[must_use]
    pub fn guarded_by(self, guard: KeystoreGuard) -> Self {
        Self {
            guard: Some(guard),
            ..self
        }
    }

    /// The master key, created on first use.
    pub fn fetch_or_create_master_key(&self) -> Result<MasterKey, Error> {
        self.wait_for_guard(|| {
            let entry = self.master_key_entry()?;
            match read_master_key(&entry) {
                Err(Error::NoEntry) => create_master_key(&entry),
                found_or_failed => found_or_failed,
            }
        })
    }

    /// The master key. Never creates one: without it, nothing can be read.
    pub fn fetch_master_key(&self) -> Result<MasterKey, StoreProblem> {
        self.wait_for_guard(|| {
            self.master_key_entry()
                .and_then(|entry| read_master_key(&entry))
        })
        .map_err(|_| StoreProblem::KeystoreUnavailable)
    }

    fn wait_for_guard(
        &self,
        mut call: impl FnMut() -> Result<MasterKey, Error>,
    ) -> Result<MasterKey, Error> {
        let Some(guard) = self.guard else {
            return call();
        };
        // Nothing to find if the guard never lets the call through.
        let mut result = Err(Error::NoDefaultStore);
        guard(&mut || result = call());
        result
    }

    fn master_key_entry(&self) -> Result<Entry, Error> {
        let store = self.store.as_ref().ok_or(Error::NoDefaultStore)?;
        let options = HashMap::from_iter(ENTRY_OPTIONS.iter().copied());
        Entry::new_in_store_with_modifiers(store, &self.service, MASTER_KEY_ENTRY, &options)
    }
}

impl fmt::Debug for KeystoreProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeystoreProvider")
            .field("service", &self.service)
            .finish_non_exhaustive()
    }
}

#[cfg(windows)]
fn system_store() -> Option<Arc<CredentialStore>> {
    let store = windows_native_keyring_store::Store::new().ok()?;
    Some(store)
}

#[cfg(target_os = "android")]
fn system_store() -> Option<Arc<CredentialStore>> {
    let store = android_native_keyring_store::Store::new().ok()?;
    Some(store)
}

#[cfg(not(any(windows, target_os = "android")))]
fn system_store() -> Option<Arc<CredentialStore>> {
    None
}

fn read_master_key(entry: &Entry) -> Result<MasterKey, Error> {
    let bytes = Zeroizing::new(entry.get_secret()?);
    let secret = bytes
        .as_slice()
        .try_into()
        .map_err(|_| Error::BadStoreFormat("the master key has the wrong length".into()))?;
    Ok(MasterKey(Secret::new(secret)))
}

fn create_master_key(entry: &Entry) -> Result<MasterKey, Error> {
    let master_key = MasterKey(Secret::new(draw_bytes()));
    entry.set_secret(master_key.0.expose())?;
    Ok(master_key)
}

/// Windows would otherwise copy the key to other computers of the same domain
/// account. Android's store knows no such options and never copies it.
#[cfg(windows)]
const ENTRY_OPTIONS: &[(&str, &str)] = &[("persistence", "Local")];
#[cfg(not(windows))]
const ENTRY_OPTIONS: &[(&str, &str)] = &[];

#[cfg(any(test, feature = "test-data"))]
pub mod test_data {
    use super::*;

    /// A key store that lives in memory.
    pub fn memory_keystore() -> KeystoreProvider {
        KeystoreProvider {
            store: Some(memory_store::MemoryStore::new()),
            service: "mentalibra-test".into(),
            guard: None,
        }
    }

    /// The key store of a device that already has a household.
    pub fn keystore_with(master_key: &[u8; 32]) -> KeystoreProvider {
        let keystore = memory_keystore();
        let entry = keystore.master_key_entry().unwrap();
        entry.set_secret(master_key).unwrap();
        keystore
    }

    /// A system without a key store.
    pub fn no_keystore() -> KeystoreProvider {
        KeystoreProvider {
            store: None,
            service: "mentalibra-test".into(),
            guard: None,
        }
    }

    /// keyring-core's own mock refuses entry options, which Windows needs.
    mod memory_store {
        use std::{
            any::Any,
            collections::HashMap,
            sync::{Arc, Mutex},
        };

        use keyring_core::{
            Credential, Entry, Error, Result,
            api::{CredentialApi, CredentialStoreApi},
        };

        type Secrets = Arc<Mutex<HashMap<(String, String), Vec<u8>>>>;

        pub struct MemoryStore(Secrets);

        struct MemoryCredential {
            secrets: Secrets,
            name: (String, String),
        }

        impl MemoryStore {
            pub fn new() -> Arc<Self> {
                Arc::new(Self(Secrets::default()))
            }
        }

        impl CredentialStoreApi for MemoryStore {
            fn vendor(&self) -> String {
                "test memory".into()
            }
            fn id(&self) -> String {
                "test memory".into()
            }
            fn build(
                &self,
                service: &str,
                user: &str,
                _: Option<&HashMap<&str, &str>>,
            ) -> Result<Entry> {
                Ok(Entry::new_with_credential(Arc::new(MemoryCredential {
                    secrets: self.0.clone(),
                    name: (service.into(), user.into()),
                })))
            }
            fn as_any(&self) -> &dyn Any {
                self
            }
        }

        impl CredentialApi for MemoryCredential {
            fn set_secret(&self, secret: &[u8]) -> Result<()> {
                let mut secrets = self.secrets.lock().unwrap();
                secrets.insert(self.name.clone(), secret.to_vec());
                Ok(())
            }
            fn get_secret(&self) -> Result<Vec<u8>> {
                let secrets = self.secrets.lock().unwrap();
                secrets.get(&self.name).cloned().ok_or(Error::NoEntry)
            }
            fn delete_credential(&self) -> Result<()> {
                let mut secrets = self.secrets.lock().unwrap();
                secrets.remove(&self.name).map(drop).ok_or(Error::NoEntry)
            }
            fn get_credential(&self) -> Result<Option<Arc<Credential>>> {
                Ok(None)
            }
            fn get_specifiers(&self) -> Option<(String, String)> {
                Some(self.name.clone())
            }
            fn as_any(&self) -> &dyn Any {
                self
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        test_data::{memory_keystore, no_keystore},
        *,
    };

    fn assert_unavailable(keystore: &KeystoreProvider) {
        assert_eq!(
            keystore.fetch_master_key().err(),
            Some(StoreProblem::KeystoreUnavailable)
        );
    }

    #[test]
    fn created_key_is_found_again() {
        let keystore = memory_keystore();
        let created = keystore.fetch_or_create_master_key().unwrap();
        assert_ne!(created.0.expose(), &[0; 32]);
        for found in [
            keystore.fetch_or_create_master_key().unwrap(),
            keystore.fetch_master_key().unwrap(),
        ] {
            assert_eq!(found.0.expose(), created.0.expose());
        }
    }

    #[test]
    fn reading_never_creates_a_key() {
        let keystore = memory_keystore();
        assert_unavailable(&keystore);
        assert!(matches!(
            keystore.master_key_entry().unwrap().get_secret(),
            Err(Error::NoEntry)
        ));
    }

    #[test]
    fn damaged_key_is_reported_and_kept() {
        let keystore = memory_keystore();
        let entry = keystore.master_key_entry().unwrap();
        entry.set_secret(&[1; 31]).unwrap();
        assert!(keystore.fetch_or_create_master_key().is_err());
        assert_unavailable(&keystore);
        assert_eq!(entry.get_secret().unwrap(), [1; 31]);
    }

    #[test]
    fn system_without_key_store_is_unavailable() {
        assert!(no_keystore().fetch_or_create_master_key().is_err());
        assert_unavailable(&no_keystore());
    }

    #[test]
    fn nothing_passes_the_guard() {
        let closed = memory_keystore().guarded_by(|_| {});
        assert!(closed.fetch_or_create_master_key().is_err());
        let open = closed.clone().guarded_by(|call| call());
        let created = open.fetch_or_create_master_key().unwrap();
        let found = open.fetch_master_key().unwrap();
        assert_eq!(found.0.expose(), created.0.expose());
        assert_unavailable(&closed);
    }

    #[test]
    fn debug_output_names_only_the_service() {
        assert_eq!(
            format!("{:?}", memory_keystore()),
            r#"KeystoreProvider { service: "mentalibra-test", .. }"#
        );
    }

    /// Uses the real Credential Manager, under a name of its own.
    #[cfg(windows)]
    #[test]
    fn windows_keeps_the_key_on_this_computer() {
        let service = format!("mentalibra-test-{:032x}", u128::from_be_bytes(draw_bytes()));
        let created = KeystoreProvider::for_this_system(&service)
            .fetch_or_create_master_key()
            .unwrap();

        let keystore = KeystoreProvider::for_this_system(&service);
        let found = keystore.fetch_master_key();
        let entry = keystore.master_key_entry().unwrap();
        let attributes = entry.get_attributes();
        entry.delete_credential().unwrap();

        assert_eq!(found.unwrap().0.expose(), created.0.expose());
        assert_eq!(attributes.unwrap()["persistence"], "Local");
        assert_unavailable(&keystore);
    }
}
