//! Where an invited device meets the inviting one.
//!
//! Both sides derive the key of a temporary endpoint from the invitation, so
//! the code alone is enough to find it. The new device connects with its own
//! final key, which the connection proves. It sends its request and waits on
//! the same connection until a person decides.

use std::{
    future::Future,
    sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc},
    time::Duration,
};

use hkdf::Hkdf;
use iroh::{
    Endpoint, RelayMode, RelayUrl, SecretKey,
    endpoint::{Connection, Incoming, RecvStream, SendStream, presets},
};
use iroh_mdns_address_lookup::MdnsAddressLookup;
use mentalibra_core::household::{DevicePublicKeys, JoinRequest};
use mentalibra_store::keys::{HouseholdInvitationSecret, JoinApproval, JoiningDevice, Secret};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::Sha256;
use tokio::{
    runtime::Runtime,
    time::{Instant, sleep, timeout, timeout_at},
};
use tracing::warn;

/// Raise the number whenever the messages change.
const ALPN: &[u8] = b"mentalibra/pairing/1";

/// Separates this key from any other derived from the same invitation.
const KEY_PURPOSE: &[u8] = b"mentalibra rendezvous endpoint v1";

/// More than any name needs.
const REQUEST_LIMIT: usize = 4_096;

/// Room for the family and private area of a household after many years.
const ANSWER_LIMIT: usize = 64 * 1024 * 1024;

/// The address of the inviting device takes a few seconds to spread.
const REACH_FOR: Duration = Duration::from_secs(30);
const PAUSE_BETWEEN_TRIES: Duration = Duration::from_millis(500);

/// How long one step of the exchange may take.
const REQUEST_TIME: Duration = Duration::from_secs(10);
const DELIVERY_TIME: Duration = Duration::from_secs(60);

/// The inviting device was not found, or the code is not valid any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotReachable;

/// What the inviting device does with a join request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reception {
    /// A person will decide. The other device waits.
    Held,
    /// Nobody will be asked. The other device hears a rejection.
    Refused,
}

/// Called with every request that arrives while none is waiting.
pub type RequestListener = Arc<dyn Fn(JoinRequest) -> Reception + Send + Sync>;

/// A join request on the wire. The endpoint key is missing on purpose: the
/// connection proves it.
#[derive(Serialize, Deserialize)]
struct RequestMessage {
    device_name: String,
    sealing_key: [u8; 32],
}

/// The other end of a request that waits for a decision.
#[derive(Debug)]
struct WaitingPeer {
    connection: Connection,
    answer: SendStream,
}

/// What the inviting device keeps open.
#[derive(Debug, Default)]
struct Meeting {
    endpoint: Option<Endpoint>,
    waiting: Option<WaitingPeer>,
    /// Counts the invitations, to tell an old one from the current one.
    number: u64,
}

/// Connects two devices that share nothing but an invitation.
#[derive(Debug)]
pub struct RendezvousProvider {
    /// Taken when dropped.
    runtime: Option<Runtime>,
    network: Network,
    meeting: Arc<Mutex<Meeting>>,
}

impl RendezvousProvider {
    /// Uses the internet and the local network.
    pub fn new() -> Self {
        Self::on(Network::Everywhere)
    }

    /// # Panics
    /// If the system cannot start another thread.
    fn on(network: Network) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("rendezvous")
            .enable_all()
            .build()
            .expect("the system can start a thread");
        Self {
            runtime: Some(runtime),
            network,
            meeting: Arc::default(),
        }
    }

    /// Makes this device reachable for whoever knows the secret. Replaces an
    /// earlier rendezvous; a device still waiting there hears a rejection.
    pub fn open_rendezvous(
        &self,
        secret: &HouseholdInvitationSecret,
        relay_urls: &[String],
        listener: RequestListener,
    ) {
        let number = {
            let mut meeting = lock(&self.meeting);
            let number = meeting.number + 1;
            // Dropping the waiting connection ends it.
            let old = std::mem::replace(
                &mut *meeting,
                Meeting {
                    number,
                    ..Meeting::default()
                },
            );
            if let Some(endpoint) = old.endpoint {
                self.spawn(async move { endpoint.close().await });
            }
            number
        };
        let (network, meeting) = (self.network.clone(), self.meeting.clone());
        let (key, relays) = (endpoint_key(secret), relay_mode(relay_urls));
        self.spawn(async move {
            let Some(endpoint) = network.bind(key, relays, Side::Inviting).await else {
                return;
            };
            if !hold_endpoint(&meeting, number, &endpoint) {
                endpoint.close().await;
                return;
            }
            while let Some(incoming) = endpoint.accept().await {
                tokio::spawn(receive(incoming, meeting.clone(), number, listener.clone()));
            }
        });
    }

    /// Sends a request to the inviting device. `on_answer` is called once,
    /// when a person has decided there or the connection broke.
    pub fn send_join_request(
        &self,
        secret: &HouseholdInvitationSecret,
        device: &JoiningDevice,
        on_answer: impl FnOnce(JoinApproval) + Send + 'static,
    ) -> Result<(), NotReachable> {
        let network = self.network.clone();
        let host = endpoint_key(secret).public();
        let own_key = secret_key(&device.device_secrets.endpoint);
        let request = encode(&RequestMessage {
            device_name: device.request.device_name.clone(),
            sealing_key: device.request.public_keys.sealing,
        });
        let (sent, result) = mpsc::channel();
        self.spawn(async move {
            let Some(endpoint) = network
                .bind(own_key, RelayMode::Default, Side::Joining)
                .await
            else {
                return;
            };
            let deadline = Instant::now() + network.reach_for();
            match reach(&endpoint, host, &request, deadline).await {
                Some((connection, answer)) => {
                    let _ = sent.send(());
                    on_answer(read_answer(answer).await);
                    connection.close(0u32.into(), b"answer read");
                }
                None => drop(sent),
            }
            endpoint.close().await;
        });
        result.recv().map_err(|_| NotReachable)
    }

    /// Answers the waiting device and ends the rendezvous: an invitation is
    /// good for one device. Returns once the answer arrived, or could not be
    /// delivered in time.
    pub fn send_join_approval(&self, approval: &JoinApproval) {
        let (waiting, endpoint) = {
            let mut meeting = lock(&self.meeting);
            (meeting.waiting.take(), meeting.endpoint.take())
        };
        let answer = encode(approval);
        let (done, finished) = mpsc::channel::<()>();
        self.spawn(async move {
            if let Some(peer) = waiting {
                peer.answer_with(&answer).await;
            }
            if let Some(endpoint) = endpoint {
                endpoint.close().await;
            }
            drop(done);
        });
        // Ends with an error as soon as the task is through.
        let _ = finished.recv();
    }

    /// Tells the waiting device that it may not join.
    pub fn send_rejection(&self) {
        self.send_join_approval(&JoinApproval::Rejected);
    }

    fn spawn(&self, task: impl Future<Output = ()> + Send + 'static) {
        self.runtime
            .as_ref()
            .expect("the runtime is only taken when dropped")
            .spawn(task);
    }
}

impl Default for RendezvousProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for RendezvousProvider {
    fn drop(&mut self) {
        // Dropping a runtime the usual way panics inside another runtime.
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

impl WaitingPeer {
    async fn answer_with(mut self, answer: &[u8]) {
        let delivery = async {
            self.answer.write_all(answer).await.ok()?;
            self.answer.finish().ok()?;
            // The other side closes the connection once it has read all.
            self.connection.closed().await;
            Some(())
        };
        if timeout(DELIVERY_TIME, delivery)
            .await
            .ok()
            .flatten()
            .is_none()
        {
            warn!("the answer to a join request was not delivered");
        }
    }
}

/// Which side of the rendezvous an endpoint is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Inviting,
    Joining,
}

/// How devices find each other.
#[derive(Debug, Clone)]
enum Network {
    Everywhere,
    /// Stays on this computer and needs no internet.
    #[cfg(any(test, feature = "test-data"))]
    Loopback(iroh::address_lookup::memory::MemoryLookup),
}

impl Network {
    async fn bind(&self, key: SecretKey, relays: RelayMode, side: Side) -> Option<Endpoint> {
        let bound = match self {
            Self::Everywhere => {
                Endpoint::builder(presets::N0)
                    .relay_mode(relays)
                    .secret_key(key)
                    .alpns(vec![ALPN.to_vec()])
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
                    .alpns(vec![ALPN.to_vec()])
                    .bind()
                    .await
            }
        };
        let endpoint = bound
            .inspect_err(|error| warn!("no endpoint for pairing: {error}"))
            .ok()?;
        match self {
            Self::Everywhere => search_local_network(&endpoint, side),
            #[cfg(any(test, feature = "test-data"))]
            Self::Loopback(lookup) => lookup.add_endpoint_info(endpoint.addr()),
        }
        Some(endpoint)
    }

    const fn reach_for(&self) -> Duration {
        match self {
            Self::Everywhere => REACH_FOR,
            #[cfg(any(test, feature = "test-data"))]
            Self::Loopback(_) => Duration::from_secs(2),
        }
    }
}

/// Finds devices in the same network without the internet (mDNS). Pairing
/// still works over the internet where this is not possible.
fn search_local_network(endpoint: &Endpoint, side: Side) {
    let lookup = MdnsAddressLookup::builder()
        .advertise(side == Side::Inviting)
        .build(endpoint.id());
    match (lookup, endpoint.address_lookup()) {
        (Ok(lookup), Ok(services)) => services.add(lookup),
        _ => warn!("no search in the local network"),
    }
}

/// Keeps the endpoint, unless a newer rendezvous was opened in the meantime.
fn hold_endpoint(meeting: &Mutex<Meeting>, number: u64, endpoint: &Endpoint) -> bool {
    let mut meeting = lock(meeting);
    let current = meeting.number == number;
    if current {
        meeting.endpoint = Some(endpoint.clone());
    }
    current
}

/// Takes one request and either keeps the device waiting or turns it away.
async fn receive(
    incoming: Incoming,
    meeting: Arc<Mutex<Meeting>>,
    number: u64,
    listener: RequestListener,
) {
    let Ok(Some((request, peer))) = timeout(REQUEST_TIME, read_request(incoming)).await else {
        return;
    };
    let turned_away = {
        let mut current = lock(&meeting);
        if current.number != number || current.waiting.is_some() {
            Some(peer)
        } else {
            current.waiting = Some(peer);
            None
        }
    };
    // Asked without the lock, so that the listener may answer right away.
    let turned_away = match turned_away {
        None if listener(request) == Reception::Refused => {
            let mut current = lock(&meeting);
            (current.number == number)
                .then(|| current.waiting.take())
                .flatten()
        }
        other => other,
    };
    if let Some(peer) = turned_away {
        peer.answer_with(&encode(&JoinApproval::Rejected)).await;
    }
}

async fn read_request(incoming: Incoming) -> Option<(JoinRequest, WaitingPeer)> {
    let connection = incoming.await.ok()?;
    let (answer, mut request) = connection.accept_bi().await.ok()?;
    let message: RequestMessage = decode(&request.read_to_end(REQUEST_LIMIT).await.ok()?)?;
    let request = JoinRequest {
        device_name: message.device_name,
        public_keys: DevicePublicKeys {
            endpoint: *connection.remote_id().as_bytes(),
            sealing: message.sealing_key,
        },
    };
    Some((request, WaitingPeer { connection, answer }))
}

/// Tries to connect until the deadline, then sends the request.
async fn reach(
    endpoint: &Endpoint,
    host: iroh::EndpointId,
    request: &[u8],
    deadline: Instant,
) -> Option<(Connection, RecvStream)> {
    let attempts = async {
        loop {
            match endpoint.connect(host, ALPN).await {
                Ok(connection) => return connection,
                Err(_) => sleep(PAUSE_BETWEEN_TRIES).await,
            }
        }
    };
    let connection = timeout_at(deadline, attempts).await.ok()?;
    let (mut send, answer) = connection.open_bi().await.ok()?;
    send.write_all(request).await.ok()?;
    send.finish().ok()?;
    Some((connection, answer))
}

/// A broken connection counts as a rejection.
async fn read_answer(mut answer: RecvStream) -> JoinApproval {
    answer
        .read_to_end(ANSWER_LIMIT)
        .await
        .ok()
        .and_then(|bytes| decode(&bytes))
        .unwrap_or(JoinApproval::Rejected)
}

fn endpoint_key(secret: &HouseholdInvitationSecret) -> SecretKey {
    let mut key = [0; 32];
    Hkdf::<Sha256>::new(None, secret.expose())
        .expand(KEY_PURPOSE, &mut key)
        .expect("32 bytes are within the limit of HKDF");
    SecretKey::from_bytes(&key)
}

fn secret_key(secret: &Secret) -> SecretKey {
    SecretKey::from_bytes(secret.expose())
}

/// The household's own relays, or the default ones if it has none.
/// Addresses that are not valid are left out.
fn relay_mode(relay_urls: &[String]) -> RelayMode {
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

fn encode(message: &impl Serialize) -> Vec<u8> {
    postcard::to_stdvec(message).expect("plain data can always be written")
}

fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Option<T> {
    postcard::from_bytes(bytes).ok()
}

fn lock(meeting: &Mutex<Meeting>) -> MutexGuard<'_, Meeting> {
    meeting.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Devices for tests, also of other crates.
#[cfg(any(test, feature = "test-data"))]
pub mod test_data {
    use iroh::address_lookup::memory::MemoryLookup;

    use super::{Network, RendezvousProvider};

    /// Two devices that can only reach each other, on this computer.
    pub fn loopback_devices() -> (RendezvousProvider, RendezvousProvider) {
        let lookup = MemoryLookup::new();
        let device = || RendezvousProvider::on(Network::Loopback(lookup.clone()));
        (device(), device())
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::household::{AreaId, DeviceId, MemberId};
    use mentalibra_store::{
        keys::{EncryptedArea, SealedJoinApproval},
        secret_provider::SecretProvider,
    };

    use super::{test_data::loopback_devices, *};

    fn joining_device(name: &str) -> JoiningDevice {
        let device_secrets = SecretProvider::draw_new_household_keys().device_secrets;
        let endpoint = secret_key(&device_secrets.endpoint).public();
        JoiningDevice {
            request: JoinRequest {
                device_name: name.into(),
                public_keys: DevicePublicKeys {
                    endpoint: *endpoint.as_bytes(),
                    sealing: [7; 32],
                },
            },
            device_secrets,
        }
    }

    /// Opens a rendezvous and returns the requests that arrive there.
    fn open(
        host: &RendezvousProvider,
        secret: &HouseholdInvitationSecret,
        reception: Reception,
    ) -> mpsc::Receiver<JoinRequest> {
        let (sender, requests) = mpsc::channel();
        host.open_rendezvous(
            secret,
            &[],
            Arc::new(move |request| {
                let _ = sender.send(request);
                reception
            }),
        );
        requests
    }

    /// Sends a request and returns where the answer arrives.
    fn join(
        guest: &RendezvousProvider,
        secret: &HouseholdInvitationSecret,
        device: &JoiningDevice,
    ) -> Result<mpsc::Receiver<JoinApproval>, NotReachable> {
        let (sender, answers) = mpsc::channel();
        guest.send_join_request(secret, device, move |answer| {
            let _ = sender.send(answer);
        })?;
        Ok(answers)
    }

    /// Fails instead of hanging.
    fn next<T>(receiver: &mpsc::Receiver<T>) -> T {
        receiver.recv_timeout(Duration::from_secs(5)).unwrap()
    }

    fn assert_rejected(answers: &mpsc::Receiver<JoinApproval>) {
        assert!(matches!(next(answers), JoinApproval::Rejected));
    }

    #[test]
    fn request_arrives_and_the_approval_comes_back_complete() {
        let (host, guest) = loopback_devices();
        let secret = SecretProvider::draw_invitation_secret();
        let requests = open(&host, &secret, Reception::Held);
        let device = joining_device("Laptop");
        let answers = join(&guest, &secret, &device).unwrap();
        assert_eq!(next(&requests), device.request);

        let area = EncryptedArea {
            format: 1,
            area_id: AreaId::from_bytes([1; 16]),
            key_version: 1,
            nonce: [2; 24],
            ciphertext: vec![3; 3_000_000],
        };
        host.send_join_approval(&JoinApproval::Approved(SealedJoinApproval {
            member_id: MemberId::from_bytes([4; 16]),
            device_id: DeviceId::from_bytes([5; 16]),
            keys: Vec::new(),
            areas: vec![area.clone()],
        }));
        let JoinApproval::Approved(approval) = next(&answers) else {
            panic!("rejected");
        };
        assert_eq!(approval.device_id, DeviceId::from_bytes([5; 16]));
        assert_eq!(approval.areas, [area]);
    }

    #[test]
    fn rejection_arrives_and_ends_the_invitation() {
        let (host, guest) = loopback_devices();
        let secret = SecretProvider::draw_invitation_secret();
        let requests = open(&host, &secret, Reception::Held);
        let answers = join(&guest, &secret, &joining_device("Laptop")).unwrap();
        next(&requests);
        host.send_rejection();
        assert_rejected(&answers);
        assert!(join(&guest, &secret, &joining_device("Tablet")).is_err());
    }

    #[test]
    fn wrong_code_reaches_nobody() {
        let (host, guest) = loopback_devices();
        let requests = open(
            &host,
            &SecretProvider::draw_invitation_secret(),
            Reception::Held,
        );
        let other = SecretProvider::draw_invitation_secret();
        assert!(join(&guest, &other, &joining_device("Laptop")).is_err());
        assert!(requests.try_recv().is_err());
    }

    #[test]
    fn joining_device_may_come_first() {
        let (host, guest) = loopback_devices();
        let secret = SecretProvider::draw_invitation_secret();
        std::thread::scope(|scope| {
            let joining = scope.spawn(|| join(&guest, &secret, &joining_device("Laptop")).is_ok());
            std::thread::sleep(Duration::from_millis(200));
            let requests = open(&host, &secret, Reception::Held);
            assert!(joining.join().unwrap());
            next(&requests);
        });
    }

    #[test]
    fn broken_connection_counts_as_a_rejection() {
        let (host, guest) = loopback_devices();
        let secret = SecretProvider::draw_invitation_secret();
        let requests = open(&host, &secret, Reception::Held);
        let answers = join(&guest, &secret, &joining_device("Laptop")).unwrap();
        next(&requests);
        open(
            &host,
            &SecretProvider::draw_invitation_secret(),
            Reception::Held,
        );
        assert_rejected(&answers);
    }

    #[test]
    fn new_invitation_replaces_one_that_is_still_opening() {
        let (host, guest) = loopback_devices();
        let old = SecretProvider::draw_invitation_secret();
        let new = SecretProvider::draw_invitation_secret();
        open(&host, &old, Reception::Held);
        let requests = open(&host, &new, Reception::Held);
        join(&guest, &new, &joining_device("Laptop")).unwrap();
        next(&requests);
        assert!(join(&guest, &old, &joining_device("Tablet")).is_err());
    }

    #[test]
    fn provider_may_be_dropped_inside_another_runtime() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        runtime.block_on(async { drop(RendezvousProvider::new()) });
    }

    #[test]
    fn second_request_is_turned_away_while_one_waits() {
        let (host, guest) = loopback_devices();
        let secret = SecretProvider::draw_invitation_secret();
        let requests = open(&host, &secret, Reception::Held);
        let first = join(&guest, &secret, &joining_device("Laptop")).unwrap();
        assert_eq!(next(&requests).device_name, "Laptop");
        let second = join(&guest, &secret, &joining_device("Tablet")).unwrap();
        assert_rejected(&second);
        assert!(requests.try_recv().is_err());
        assert!(first.try_recv().is_err(), "the first one still waits");
    }

    #[test]
    fn refused_request_makes_room_for_the_next() {
        let (host, guest) = loopback_devices();
        let secret = SecretProvider::draw_invitation_secret();
        let requests = open(&host, &secret, Reception::Refused);
        for name in ["Laptop", "Tablet"] {
            assert_rejected(&join(&guest, &secret, &joining_device(name)).unwrap());
            assert_eq!(next(&requests).device_name, name);
        }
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

    /// Devices with different versions of the app must still meet.
    #[test]
    fn endpoint_key_stays_the_same_across_versions() {
        let key = endpoint_key(&HouseholdInvitationSecret::new([1; 15]));
        assert_eq!(
            key.public().to_string(),
            "3841bd41b9136a7e061d0e787cde731c67e4369d5440c988755e1a074541a740"
        );
    }
}
