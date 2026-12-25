//! What every connection between two devices needs.

use std::{future::Future, sync::mpsc, time::Duration};

use iroh::{Endpoint, RelayMode, RelayUrl, SecretKey, dns::DnsResolver, endpoint::presets};
use iroh_mdns_address_lookup::MdnsAddressLookup;
use mentalibra_store::keys::Secret;
use tokio::runtime::Runtime;
use tracing::warn;

/// How devices find each other.
#[derive(Debug, Clone)]
pub enum Network {
    /// The internet and the local network.
    Everywhere,
    /// Stays on this computer and needs no internet.
    #[cfg(any(test, feature = "test-data"))]
    Loopback(iroh::address_lookup::memory::MemoryLookup),
}

impl Network {
    /// How long to wait for something that may take up to `time`. On this
    /// computer everything answers at once or never.
    pub fn wait_at_most(&self, time: Duration) -> Duration {
        match self {
            Self::Everywhere => time,
            #[cfg(any(test, feature = "test-data"))]
            Self::Loopback(_) => time.min(Duration::from_secs(2)),
        }
    }

    /// An endpoint for one protocol. Only a device that should be found is
    /// announced in the local network.
    pub async fn bind(
        &self,
        key: SecretKey,
        relays: RelayMode,
        alpn: &[u8],
        announce: bool,
    ) -> Option<Endpoint> {
        let bound = match self {
            Self::Everywhere => {
                Endpoint::builder(presets::N0)
                    .relay_mode(relays)
                    .dns_resolver(system_dns())
                    .secret_key(key)
                    .alpns(vec![alpn.to_vec()])
                    .bind()
                    .await
            }
            #[cfg(any(test, feature = "test-data"))]
            Self::Loopback(lookup) => {
                Endpoint::builder(presets::Minimal)
                    .relay_mode(RelayMode::Disabled)
                    .clear_ip_transports()
                    .bind_addr("127.0.0.1:0")
                    .expect("the address is valid")
                    .address_lookup(lookup.clone())
                    .secret_key(key)
                    .alpns(vec![alpn.to_vec()])
                    .bind()
                    .await
            }
        };
        let endpoint = bound
            .inspect_err(|error| warn!("no endpoint: {error}"))
            .ok()?;
        match self {
            Self::Everywhere => search_local_network(&endpoint, announce),
            #[cfg(any(test, feature = "test-data"))]
            Self::Loopback(lookup) => lookup.add_endpoint_info(endpoint.addr()),
        }
        Some(endpoint)
    }
}

/// Only the name servers of this device. Without this, iroh would also ask
/// public ones when they fail, Google's among them (ADR 0007).
fn system_dns() -> DnsResolver {
    DnsResolver::builder()
        .with_system_defaults()
        .disable_fallback()
        .build()
}

/// Finds devices in the same network without the internet (mDNS). Devices
/// still meet over the internet where this is not possible.
fn search_local_network(endpoint: &Endpoint, announce: bool) {
    let lookup = MdnsAddressLookup::builder()
        .advertise(announce)
        .build(endpoint.id());
    match (lookup, endpoint.address_lookup()) {
        (Ok(lookup), Ok(services)) => services.add(lookup),
        _ => warn!("no search in the local network"),
    }
}

pub fn secret_key(secret: &Secret) -> SecretKey {
    SecretKey::from_bytes(secret.expose())
}

/// The household's own relays, or the default ones if it has none.
/// Addresses that are not valid are left out.
pub fn relay_mode(relay_urls: &[String]) -> RelayMode {
    let urls: Vec<RelayUrl> = relay_urls
        .iter()
        .filter_map(|url| url.parse().ok())
        .collect();
    if urls.is_empty() {
        RelayMode::Default
    } else {
        RelayMode::Custom(urls.into_iter().collect())
    }
}

/// Runs network tasks beside the app, on a thread of their own.
#[derive(Debug)]
pub struct Background {
    /// Taken when dropped.
    runtime: Option<Runtime>,
}

impl Background {
    /// # Panics
    /// If the system cannot start another thread.
    pub fn new(thread_name: &str) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name(thread_name)
            .enable_all()
            .build()
            .expect("the system can start a thread");
        Self {
            runtime: Some(runtime),
        }
    }

    pub fn spawn(&self, task: impl Future<Output = ()> + Send + 'static) {
        self.runtime
            .as_ref()
            .expect("the runtime is only taken when dropped")
            .spawn(task);
    }

    /// Waits for the result. Must not be called from one of its own tasks.
    pub fn run<T: Send + 'static>(
        &self,
        task: impl Future<Output = Option<T>> + Send + 'static,
    ) -> Option<T> {
        let (done, result) = mpsc::channel();
        self.spawn(async move {
            let _ = done.send(task.await);
        });
        result.recv().ok().flatten()
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        // Dropping a runtime the usual way panics inside another runtime.
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_tests_on_this_computer_wait_shorter() {
        let (short, long) = (Duration::from_secs(1), Duration::from_secs(60));
        assert_eq!(Network::Everywhere.wait_at_most(long), long);
        let loopback = Network::Loopback(Default::default());
        assert_eq!(loopback.wait_at_most(long), Duration::from_secs(2));
        assert_eq!(loopback.wait_at_most(short), short);
    }

    #[test]
    fn no_public_name_server_is_asked() {
        let google = "8.8.8.8";
        assert!(format!("{:?}", DnsResolver::new()).contains(google));
        assert!(!format!("{:?}", system_dns()).contains(google));
    }

    #[test]
    fn household_relays_replace_the_default_ones() {
        let urls = |mode: RelayMode| mode.relay_map().urls::<Vec<_>>();
        let own = ["https://relay.example".to_owned(), "no address".to_owned()];
        assert_eq!(
            urls(relay_mode(&own)),
            ["https://relay.example".parse().unwrap()]
        );
        for none in [&own[1..], &[]] {
            assert!(matches!(relay_mode(none), RelayMode::Default));
        }
    }
}
