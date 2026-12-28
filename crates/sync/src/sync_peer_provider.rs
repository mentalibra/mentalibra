//! Brings the device log and areas into line with another device of the
//! household.
//!
//! The device logs come first: they say what the other device may have. Then
//! the device that calls offers its areas, the other one names those it shares
//! too. Only these are synced, one after the other. iroh proves the
//! key of either side while the connection is set up.

use std::{
    collections::HashSet,
    fmt,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use automerge::AutoCommit;
use iroh::{
    Endpoint, EndpointAddr, EndpointId, Watcher,
    endpoint::{Connection, Incoming, RecvStream, SendStream, WeakConnectionHandle},
};
use mentalibra_core::{
    device_log::SignedEntry,
    household::{AreaDocument, AreaId},
};
use mentalibra_store::keys::{KeyedArea, Secret};
use tokio::{sync::watch, time::timeout};

use crate::{
    SyncError,
    entry_exchange::exchange_entries,
    frame::{Frame, read_frame, write_frame},
    network::{Background, Network, relay_mode, secret_key},
    session::{Role, SyncSession},
    stream::sync_over,
};

pub use crate::entry_exchange::ReceivedEntries;

/// Raise the number whenever the messages change.
const ALPN: &[u8] = b"mentalibra/sync/3";

/// A device that is switched off must not hold up the others for long.
const REACH_TIME: Duration = Duration::from_secs(15);

/// Enough for many changes over a slow mobile connection.
const EXCHANGE_TIME: Duration = Duration::from_secs(120);

/// The other device was not found, or the connection broke.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotReachable;

/// What an exchange with another device brought.
#[derive(Debug, Default)]
pub struct ExchangedAreas {
    /// The areas the other device changed. If its history contradicts the own
    /// one, this is its version alone.
    pub changed: Vec<KeyedArea>,
    /// Every area of which both devices now have the same.
    pub synced: Vec<AreaId>,
}

/// A device that wants to sync. Nothing was exchanged yet; dropping it turns
/// the device away.
#[derive(Debug)]
pub struct SyncConnection {
    /// Proven by the connection.
    pub endpoint_key: [u8; 32],
    role: Role,
    connection: Connection,
}

/// Whether the other device may still get areas. Asked before each of them.
pub type AccessCheck = Arc<dyn Fn() -> bool + Send + Sync>;

/// The key of the other device and its connection.
type OpenConnection = ([u8; 32], WeakConnectionHandle);

/// Every connection that may still be in use. Clones share the same list.
#[derive(Debug, Clone, Default)]
struct OpenConnections {
    connections: Arc<Mutex<Vec<OpenConnection>>>,
}

impl OpenConnections {
    /// Does not keep the connection alive.
    fn add(&self, connection: &Connection) {
        let mut connections = self.connections();
        connections.retain(|(_, open)| {
            let open = open.upgrade();
            open.is_some_and(|connection| connection.close_reason().is_none())
        });
        let endpoint_key = *connection.remote_id().as_bytes();
        connections.push((endpoint_key, connection.weak_handle()));
    }

    /// Returns whether one was still in use.
    fn close(&self, endpoint_key: &[u8; 32]) -> bool {
        let mut was_open = false;
        for (key, connection) in self.connections().iter() {
            if let Some(connection) = connection.upgrade().filter(|_| key == endpoint_key) {
                was_open |= connection.close_reason().is_none();
                connection.close(0u32.into(), b"");
            }
        }
        was_open
    }

    fn connections(&self) -> MutexGuard<'_, Vec<OpenConnection>> {
        let connections = self.connections.lock();
        connections.unwrap_or_else(PoisonError::into_inner)
    }
}

/// Called on a thread of its own for every device that connects.
pub type ConnectionListener = Arc<dyn Fn(SyncConnection) + Send + Sync>;

/// Called when this device can be reached in a new way, for example after it
/// joined another Wi-Fi.
pub type NetworkListener = Arc<dyn Fn() + Send + Sync>;

/// The endpoint once it is ready; `None` before and after.
type CurrentEndpoint = watch::Sender<Option<Endpoint>>;

/// Connects the devices of a household to each other.
#[derive(Debug)]
pub struct SyncPeerProvider {
    background: Background,
    network: Network,
    /// Replaced as a whole whenever the device starts to listen again.
    endpoint: Mutex<Arc<CurrentEndpoint>>,
    open_connections: OpenConnections,
}

impl SyncPeerProvider {
    /// Uses the internet and the local network.
    pub fn new() -> Self {
        Self::on(Network::Everywhere)
    }

    fn on(network: Network) -> Self {
        Self {
            background: Background::new("sync"),
            network,
            endpoint: Mutex::new(Arc::new(watch::Sender::new(None))),
            open_connections: OpenConnections::default(),
        }
    }

    /// Makes this device reachable for the others, in place of an earlier
    /// call.
    pub fn listen(
        &self,
        endpoint_secret: &Secret,
        relay_urls: &[String],
        listener: ConnectionListener,
        on_network: NetworkListener,
    ) {
        self.stop_listening();
        let current = self.current().clone();
        let network = self.network.clone();
        let open_connections = self.open_connections.clone();
        let (key, relays) = (secret_key(endpoint_secret), relay_mode(relay_urls));
        self.background.spawn(async move {
            let Some(endpoint) = network.bind(key, relays, ALPN, true).await else {
                return;
            };
            current.send_replace(Some(endpoint.clone()));
            let watching = watch_network(endpoint.clone(), on_network);
            tokio::spawn(endpoint.closed().run_until(watching));
            while let Some(incoming) = endpoint.accept().await {
                tokio::spawn(receive(
                    incoming,
                    open_connections.clone(),
                    listener.clone(),
                ));
            }
        });
    }

    /// Looks at the network again. Needed on Android, where iroh does not
    /// notice changes on its own; harmless elsewhere.
    pub fn check_network(&self) {
        let current = self.current().clone();
        self.background.spawn(async move {
            let endpoint = current.borrow().clone();
            if let Some(endpoint) = endpoint {
                endpoint.network_change().await;
            }
        });
    }

    /// Ends every connection. Nobody reaches this device any more.
    pub fn stop_listening(&self) {
        let old = std::mem::replace(&mut *self.current(), Arc::new(watch::Sender::new(None)));
        self.background.spawn(async move {
            if let Some(endpoint) = ready(&old).await {
                endpoint.close().await;
            }
        });
    }

    /// Calls a device that listens. Nothing is exchanged yet.
    pub fn connect(&self, endpoint_key: &[u8; 32]) -> Result<SyncConnection, NotReachable> {
        let current = self.current().clone();
        let endpoint_key = *endpoint_key;
        let reach_time = self.network.wait_at_most(REACH_TIME);
        let connected = self.background.run(async move {
            let peer = EndpointId::from_bytes(&endpoint_key).ok()?;
            let connecting = async {
                let endpoint = ready(&current).await?;
                endpoint.connect(peer, ALPN).await.ok()
            };
            timeout(reach_time, connecting).await.ok()?
        });
        let connection = connected.ok_or(NotReachable)?;
        self.open_connections.add(&connection);
        Ok(SyncConnection {
            endpoint_key,
            role: Role::Initiator,
            connection,
        })
    }

    /// Ends every connection to this device at once, whatever is on its way.
    /// Returns whether there was one.
    pub fn disconnect(&self, endpoint_key: &[u8; 32]) -> bool {
        self.open_connections.close(endpoint_key)
    }

    /// Exchanges the device logs. Both sides do so before anything else.
    /// `entries` has parents first. Whatever arrived before the connection
    /// broke is returned too.
    pub fn exchange_entries(
        &self,
        connection: &SyncConnection,
        entries: Vec<SignedEntry>,
    ) -> ReceivedEntries {
        let exchange_time = self.network.wait_at_most(EXCHANGE_TIME);
        let (role, connection) = (connection.role, connection.connection.clone());
        let received = Arc::new(Mutex::new(ReceivedEntries::default()));
        let result = received.clone();
        self.background.run(async move {
            let exchange = async {
                let (mut send, mut receive) = open_stream(&connection, role).await?;
                exchange_entries(&entries, &received, &mut receive, &mut send).await
            };
            timeout(exchange_time, exchange).await.ok()?.ok()
        });
        let mut result = result.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *result)
    }

    /// Syncs the areas both sides share. `may_go_on` is asked before each of
    /// them; once it says no, nothing is returned and the connection ends.
    pub fn exchange_areas(
        &self,
        connection: SyncConnection,
        areas: Vec<KeyedArea>,
        may_go_on: AccessCheck,
    ) -> Result<ExchangedAreas, NotReachable> {
        let reach_time = self.network.wait_at_most(REACH_TIME);
        let exchange_time = self.network.wait_at_most(EXCHANGE_TIME);
        let SyncConnection {
            role, connection, ..
        } = connection;
        self.background
            .run(async move {
                let exchange = exchange_with(&connection, role, areas, &may_go_on);
                let exchanged = timeout(exchange_time, exchange).await.ok()?.ok()?;
                match role {
                    Role::Initiator => connection.close(0u32.into(), b"synced"),
                    // The calling device closes the connection once it has
                    // read everything.
                    Role::Responder => {
                        let _ = timeout(reach_time, connection.closed()).await;
                    }
                }
                Some(exchanged)
            })
            .ok_or(NotReachable)
    }

    fn current(&self) -> MutexGuard<'_, Arc<CurrentEndpoint>> {
        self.endpoint.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Default for SyncPeerProvider {
    fn default() -> Self {
        Self::new()
    }
}

/// Waits until the endpoint is there. Callers limit the time.
async fn ready(current: &CurrentEndpoint) -> Option<Endpoint> {
    let mut receiver = current.subscribe();
    let ready = receiver.wait_for(Option::is_some).await.ok()?;
    ready.clone()
}

/// Runs until it is dropped.
async fn watch_network(endpoint: Endpoint, on_network: NetworkListener) {
    let mut watcher = endpoint.watch_addr();
    let mut known = watcher.get();
    while let Ok(current) = watcher.updated().await {
        if has_new_way(&known, &current) {
            on_network();
        }
        known = current;
    }
}

/// Losing a way to reach this device is no reason to sync.
fn has_new_way(known: &EndpointAddr, current: &EndpointAddr) -> bool {
    !current.addrs.is_subset(&known.addrs)
}

async fn receive(
    incoming: Incoming,
    open_connections: OpenConnections,
    listener: ConnectionListener,
) {
    let Ok(connection) = incoming.await else {
        return;
    };
    open_connections.add(&connection);
    let connection = SyncConnection {
        endpoint_key: *connection.remote_id().as_bytes(),
        role: Role::Responder,
        connection,
    };
    let _ = tokio::task::spawn_blocking(move || listener(connection)).await;
}

/// The calling device opens every stream. The other one sees it with the first
/// bytes.
async fn open_stream(
    connection: &Connection,
    role: Role,
) -> Result<(SendStream, RecvStream), SyncError> {
    match role {
        Role::Initiator => connection.open_bi().await,
        Role::Responder => connection.accept_bi().await,
    }
    .map_err(broken)
}

async fn exchange_with(
    connection: &Connection,
    role: Role,
    areas: Vec<KeyedArea>,
    may_go_on: &AccessCheck,
) -> Result<ExchangedAreas, SyncError> {
    let (mut send, mut receive) = open_stream(connection, role).await?;
    let areas = match role {
        Role::Initiator => {
            write_area_ids(&mut send, &areas).await?;
            keep_shared(areas, &read_area_ids(&mut receive).await?)
        }
        Role::Responder => {
            let areas = keep_shared(areas, &read_area_ids(&mut receive).await?);
            write_area_ids(&mut send, &areas).await?;
            areas
        }
    };
    let exchanged = sync_each(role, areas, may_go_on, &mut receive, &mut send).await?;
    send.finish().map_err(broken)?;
    if role == Role::Initiator {
        // Their end of the stream says that our last frame has arrived.
        receive.read_to_end(0).await.map_err(broken)?;
    }
    Ok(exchanged)
}

/// The areas both sides allow, in the same order on both sides.
fn keep_shared(mut areas: Vec<KeyedArea>, other: &HashSet<AreaId>) -> Vec<KeyedArea> {
    areas.retain(|area| other.contains(&area.document.area_id));
    areas.sort_by_key(|area| area.document.area_id.to_string());
    areas
}

async fn sync_each(
    role: Role,
    areas: Vec<KeyedArea>,
    may_go_on: &AccessCheck,
    receive: &mut RecvStream,
    send: &mut SendStream,
) -> Result<ExchangedAreas, SyncError> {
    let mut exchanged = ExchangedAreas::default();
    for KeyedArea { document, key } in areas {
        check_access(may_go_on)?;
        let area_id = document.area_id;
        let own = document.document;
        // What a failed sync leaves behind must not be passed on.
        let document = Mutex::new(own.clone());
        let outcome = sync_over(&document, role, SyncSession::new(), receive, send).await?;
        let is_split = agree_on_split(outcome.is_split, receive, send).await?;
        let received = if is_split {
            Some(exchange_whole(role, own, may_go_on, receive, send).await?)
        } else {
            outcome.changed.then(|| into_document(document))
        };
        exchanged.synced.push(area_id);
        if let Some(document) = received {
            exchanged.changed.push(KeyedArea {
                document: AreaDocument { area_id, document },
                key,
            });
        }
    }
    Ok(exchanged)
}

/// Often only one side notices that the histories contradict each other.
async fn agree_on_split(
    is_split: bool,
    receive: &mut RecvStream,
    send: &mut SendStream,
) -> Result<bool, SyncError> {
    let answer = if is_split {
        // An empty message would be read as a quiet frame.
        Frame::Message(vec![1])
    } else {
        Frame::Quiet
    };
    write_frame(send, &answer).await?;
    let other = read_frame(receive).await?;
    Ok(is_split || !other.is_quiet())
}

/// Sends the own version of an area and gets the other one, each into an empty
/// document. The caller sends first.
async fn exchange_whole(
    role: Role,
    own: AutoCommit,
    may_go_on: &AccessCheck,
    receive: &mut RecvStream,
    send: &mut SendStream,
) -> Result<AutoCommit, SyncError> {
    let own = Mutex::new(own);
    let received = Mutex::new(AutoCommit::new());
    let documents = match role {
        Role::Initiator => [&own, &received],
        Role::Responder => [&received, &own],
    };
    for document in documents {
        check_access(may_go_on)?;
        sync_over(document, role, SyncSession::new(), receive, send).await?;
    }
    Ok(into_document(received))
}

fn check_access(may_go_on: &AccessCheck) -> Result<(), SyncError> {
    if may_go_on() {
        Ok(())
    } else {
        Err(SyncError::Connection("the device may not sync".into()))
    }
}

fn into_document(document: Mutex<AutoCommit>) -> AutoCommit {
    document
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
}

async fn write_area_ids(send: &mut SendStream, areas: &[KeyedArea]) -> Result<(), SyncError> {
    let ids: Vec<AreaId> = areas.iter().map(|area| area.document.area_id).collect();
    let bytes = postcard::to_stdvec(&ids).expect("plain data can always be written");
    write_frame(send, &Frame::Message(bytes)).await
}

async fn read_area_ids(receive: &mut RecvStream) -> Result<HashSet<AreaId>, SyncError> {
    match read_frame(receive).await? {
        Frame::Message(bytes) => postcard::from_bytes::<Vec<AreaId>>(&bytes)
            .map(HashSet::from_iter)
            .map_err(|error| SyncError::InvalidMessage(error.to_string())),
        Frame::Quiet => Err(SyncError::InvalidMessage("no list of areas".into())),
    }
}

fn broken(error: impl fmt::Display) -> SyncError {
    SyncError::Connection(error.to_string())
}

/// Devices for tests, also of other crates.
#[cfg(any(test, feature = "test-data"))]
pub mod test_data {
    use std::{
        thread::sleep,
        time::{Duration, Instant},
    };

    use iroh::address_lookup::memory::MemoryLookup;

    use super::{Network, SyncPeerProvider};

    /// Devices that can only reach each other, on this computer.
    pub fn loopback_peers(count: usize) -> Vec<SyncPeerProvider> {
        let lookup = MemoryLookup::new();
        (0..count)
            .map(|_| SyncPeerProvider::on(Network::Loopback(lookup.clone())))
            .collect()
    }

    /// Repeats what may need a moment, such as an endpoint that is still
    /// getting ready. Gives up after ten seconds.
    pub fn try_for_a_while<T>(mut attempt: impl FnMut() -> Option<T>) -> Option<T> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let result = attempt();
            if result.is_some() || Instant::now() >= deadline {
                return result;
            }
            sleep(Duration::from_millis(50));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering::SeqCst},
            mpsc::{self, Receiver},
        },
        thread,
    };

    use automerge::{AutoCommit, ROOT, ReadDoc, transaction::Transactable};
    use mentalibra_store::{keys::AreaKey, secret_provider::SecretProvider};

    use super::{
        test_data::{loopback_peers, try_for_a_while},
        *,
    };

    /// An area on two devices, with a note of its own on each.
    fn area_on_both(mine: &str, theirs: &str) -> (KeyedArea, KeyedArea) {
        let key = SecretProvider::draw_personal_key();
        let mut common = AutoCommit::new();
        common.put(ROOT, "common", true).unwrap();
        let mut other = common.fork();
        common.put(ROOT, mine, true).unwrap();
        other.put(ROOT, theirs, true).unwrap();
        (keyed(&key, common), keyed(&key, other))
    }

    fn keyed(key: &AreaKey, document: AutoCommit) -> KeyedArea {
        KeyedArea {
            document: AreaDocument {
                area_id: key.area_id,
                document,
            },
            key: key.clone(),
        }
    }

    fn area_ids(areas: &[KeyedArea]) -> HashSet<AreaId> {
        areas.iter().map(|area| area.document.area_id).collect()
    }

    fn has_note(area: &KeyedArea, note: &str) -> bool {
        area.document.document.get(ROOT, note).unwrap().is_some()
    }

    /// Two devices; the second one answers with its areas.
    struct Pair {
        caller: SyncPeerProvider,
        /// Dropping it would end its connections.
        host: Arc<SyncPeerProvider>,
        host_key: [u8; 32],
        caller_key: [u8; 32],
        /// Who called, and what changed on the host.
        answered: Receiver<([u8; 32], ExchangedAreas)>,
    }

    fn pair(host_areas: Vec<KeyedArea>) -> Pair {
        let mut peers = loopback_peers(2);
        let (host, caller) = (Arc::new(peers.remove(1)), peers.remove(0));
        let (host_secret, caller_secret) = (draw_secret(), draw_secret());
        let (sender, answered) = mpsc::channel();
        let answering = Arc::downgrade(&host);
        host.listen(
            &host_secret,
            &[],
            Arc::new(move |connection| {
                let endpoint_key = connection.endpoint_key;
                let host = answering.upgrade().unwrap();
                let changed = host.exchange_areas(connection, host_areas.clone(), always());
                let _ = sender.send((endpoint_key, changed.unwrap()));
            }),
            Arc::new(|| ()),
        );
        caller.listen(&caller_secret, &[], Arc::new(drop), Arc::new(|| ()));
        Pair {
            caller,
            host,
            host_key: public_key(&host_secret),
            caller_key: public_key(&caller_secret),
            answered,
        }
    }

    impl Pair {
        /// Calls until the endpoint of the host is up.
        fn exchange(&self, areas: &[KeyedArea]) -> ExchangedAreas {
            try_for_a_while(|| {
                let connection = self.caller.connect(&self.host_key).ok()?;
                let exchanged = self
                    .caller
                    .exchange_areas(connection, areas.to_vec(), always());
                exchanged.ok()
            })
            .expect("the host is reachable")
        }

        fn answered(&self) -> ([u8; 32], ExchangedAreas) {
            self.answered.recv_timeout(Duration::from_secs(5)).unwrap()
        }
    }

    fn always() -> AccessCheck {
        Arc::new(|| true)
    }

    fn draw_secret() -> Secret {
        SecretProvider::draw_device_secrets().endpoint
    }

    fn public_key(secret: &Secret) -> [u8; 32] {
        *secret_key(secret).public().as_bytes()
    }

    #[test]
    fn several_areas_travel_both_ways_in_one_connection() {
        let (family, their_family) = area_on_both("milk", "bread");
        let (private, their_private) = area_on_both("diary", "letter");
        let pair = pair(vec![their_private, their_family]);
        let received = pair.exchange(&[family, private]);
        let (caller, sent) = pair.answered();
        assert_eq!(caller, pair.caller_key);
        for side in [&received.changed, &sent.changed] {
            assert_eq!(side.len(), 2);
            for notes in [["milk", "bread"], ["diary", "letter"]] {
                assert!(
                    side.iter()
                        .any(|area| notes.iter().all(|note| has_note(area, note)))
                );
            }
        }
    }

    #[test]
    fn only_areas_that_both_sides_share_are_synced() {
        let (family, their_family) = area_on_both("milk", "bread");
        let (mine, _) = area_on_both("diary", "letter");
        let (_, theirs) = area_on_both("diary", "letter");
        let family_id = HashSet::from([family.document.area_id]);
        let pair = pair(vec![theirs, their_family]);
        assert_eq!(area_ids(&pair.exchange(&[mine, family]).changed), family_id);
        assert_eq!(area_ids(&pair.answered().1.changed), family_id);
    }

    #[test]
    fn unchanged_areas_are_not_returned() {
        let key = SecretProvider::draw_personal_key();
        let mut document = AutoCommit::new();
        document.put(ROOT, "common", true).unwrap();
        let copy = keyed(&key, document.fork());
        let pair = pair(vec![copy]);
        assert!(pair.exchange(&[keyed(&key, document)]).changed.is_empty());
        assert!(pair.answered().1.changed.is_empty());
    }

    /// Both sides of an area that somebody told two different things.
    fn split_area() -> (KeyedArea, KeyedArea) {
        let key = SecretProvider::draw_personal_key();
        let mut common = AutoCommit::new();
        common.put(ROOT, "common", true).unwrap();
        common.commit();
        // A plain clone goes on as the same writer.
        let (mut mine, mut theirs) = (common.clone(), common);
        mine.put(ROOT, "milk", true).unwrap();
        theirs.put(ROOT, "bread", true).unwrap();
        (keyed(&key, mine), keyed(&key, theirs))
    }

    #[test]
    fn both_sides_of_a_split_area_get_the_other_version() {
        let (mine, theirs) = split_area();
        let split = mine.document.area_id;
        let mut areas = vec![mine];
        let mut their_areas = vec![theirs];
        // Some of them are most likely synced after the split area.
        while areas.len() < 5 {
            let (area, their_area) = area_on_both("diary", "letter");
            areas.push(area);
            their_areas.push(their_area);
        }
        let pair = pair(their_areas);
        let received = pair.exchange(&areas);
        let (_, sent) = pair.answered();
        for (side, own, other) in [(&received, "milk", "bread"), (&sent, "bread", "milk")] {
            assert_eq!(area_ids(&side.changed), area_ids(&areas));
            for area in &side.changed {
                if area.document.area_id == split {
                    assert!(has_note(area, "common") && has_note(area, other));
                    assert!(!has_note(area, own));
                } else {
                    assert!(has_note(area, "diary") && has_note(area, "letter"));
                }
            }
        }
    }

    #[test]
    fn a_whole_version_goes_only_to_a_device_that_may_still_have_it() {
        // Asked before the area, before the own version and before the other.
        for allowed in [1, 2] {
            let (mine, theirs) = split_area();
            let [(caller, connection), (host, called)] = connected();
            let asked = AtomicUsize::new(0);
            let while_allowed: AccessCheck = Arc::new(move || asked.fetch_add(1, SeqCst) < allowed);
            let hosting =
                thread::spawn(move || host.exchange_areas(called, vec![theirs], always()).is_err());
            let exchanged = caller.exchange_areas(connection, vec![mine], while_allowed);
            assert!(exchanged.is_err());
            drop(caller);
            assert!(hosting.join().unwrap());
        }
    }

    /// Two devices that are connected to each other: the calling one first.
    fn connected() -> [(Arc<SyncPeerProvider>, SyncConnection); 2] {
        let mut peers = loopback_peers(2).into_iter().map(Arc::new);
        let (host, caller) = (peers.next().unwrap(), peers.next().unwrap());
        let host_secret = draw_secret();
        let (sender, calls) = mpsc::channel();
        let sender = Mutex::new(sender);
        host.listen(
            &host_secret,
            &[],
            Arc::new(move |connection| {
                let _ = sender.lock().unwrap().send(connection);
            }),
            Arc::new(|| ()),
        );
        caller.listen(&draw_secret(), &[], Arc::new(drop), Arc::new(|| ()));
        let connection = try_for_a_while(|| caller.connect(&public_key(&host_secret)).ok());
        let called = calls.recv_timeout(Duration::from_secs(5)).unwrap();
        [(caller, connection.unwrap()), (host, called)]
    }

    #[test]
    fn device_logs_go_first_over_the_same_connection() {
        let [(caller, connection), (host, called)] = connected();
        let entry = |number: u8| SignedEntry {
            bytes: vec![number],
            signature: [number; 64],
        };
        let (area, their_area) = area_on_both("milk", "bread");
        let answering = thread::spawn(move || {
            let received = host.exchange_entries(&called, vec![entry(1), entry(2)]);
            let areas = host.exchange_areas(called, vec![their_area], always());
            (received, areas.unwrap())
        });
        let received = caller.exchange_entries(&connection, vec![entry(1), entry(3)]);
        let areas = caller.exchange_areas(connection, vec![area], always());
        let (sent, their_areas) = answering.join().unwrap();
        for (received, number) in [(received, 2), (sent, 3)] {
            assert_eq!(received.entries, [entry(number)]);
            assert!(received.is_complete);
        }
        assert!(has_note(&areas.unwrap().changed[0], "bread"));
        assert!(has_note(&their_areas.changed[0], "milk"));
    }

    #[test]
    fn no_area_follows_once_the_other_device_may_not_have_it() {
        let [(caller, connection), (host, called)] = connected();
        let (first, their_first) = area_on_both("milk", "bread");
        let (second, their_second) = area_on_both("diary", "letter");
        let answering = thread::spawn(move || {
            host.exchange_areas(called, vec![their_first, their_second], always())
        });
        let asked = Arc::new(Mutex::new(0));
        let count = asked.clone();
        let only_once = Arc::new(move || {
            let mut asked = count.lock().unwrap();
            *asked += 1;
            *asked == 1
        });
        let exchanged = caller.exchange_areas(connection, vec![first, second], only_once);
        assert_eq!(exchanged.unwrap_err(), NotReachable);
        assert_eq!(*asked.lock().unwrap(), 2);
        assert_eq!(
            answering.join().unwrap().unwrap_err(),
            NotReachable,
            "the second area never came"
        );
    }

    #[test]
    fn disconnecting_ends_connections_with_this_device_only() {
        let [(caller, connection), (host, called)] = connected();
        assert!(!caller.disconnect(&public_key(&draw_secret())));
        let caller_key = called.endpoint_key;
        assert!(!host.disconnect(&public_key(&draw_secret())));
        assert!(connection.connection.close_reason().is_none());
        assert!(called.connection.close_reason().is_none());

        // The other side gets no answer while this one waits for it.
        let waiting = thread::spawn(move || caller.exchange_entries(&connection, Vec::new()));
        assert!(host.disconnect(&caller_key));
        assert!(called.connection.close_reason().is_some());
        assert!(!waiting.join().unwrap().is_complete);
    }

    #[test]
    fn calls_of_this_device_can_be_ended_too() {
        let [(caller, connection), (_host, _called)] = connected();
        assert!(caller.disconnect(&connection.endpoint_key));
        assert!(!caller.disconnect(&connection.endpoint_key), "it has ended");
        assert!(connection.connection.close_reason().is_some());
    }

    #[test]
    fn finished_connections_are_forgotten() {
        let [(caller, connection), (host, called)] = connected();
        let host_key = connection.endpoint_key;
        drop((connection, called));
        let forgotten = try_for_a_while(|| {
            let _connection = caller.connect(&host_key).ok()?;
            let count = caller.open_connections.connections().len();
            (count == 1).then_some(())
        });
        assert!(forgotten.is_some());
        drop(host);
    }

    #[test]
    fn device_that_is_switched_off_is_not_reachable() {
        let caller = loopback_peers(1).remove(0);
        caller.listen(&draw_secret(), &[], Arc::new(drop), Arc::new(|| ()));
        let nobody = public_key(&draw_secret());
        assert_eq!(caller.connect(&nobody).unwrap_err(), NotReachable);
    }

    #[test]
    fn refused_device_learns_nothing() {
        let mut peers = loopback_peers(2);
        let (host, caller) = (peers.remove(1), peers.remove(0));
        let host_secret = draw_secret();
        let (sender, asked) = mpsc::channel();
        host.listen(
            &host_secret,
            &[],
            Arc::new(move |connection: SyncConnection| {
                let _ = sender.send(connection.endpoint_key);
            }),
            Arc::new(|| ()),
        );
        let caller_secret = draw_secret();
        caller.listen(&caller_secret, &[], Arc::new(drop), Arc::new(|| ()));
        let (area, _) = area_on_both("milk", "bread");
        let host_key = public_key(&host_secret);
        let asked = try_for_a_while(|| {
            if let Ok(connection) = caller.connect(&host_key) {
                let result = caller.exchange_areas(connection, vec![area.clone()], always());
                assert_eq!(result.unwrap_err(), NotReachable);
            }
            asked.recv_timeout(Duration::from_millis(100)).ok()
        })
        .expect("the host is asked");
        assert_eq!(asked, public_key(&caller_secret));
    }

    #[test]
    fn nobody_reaches_a_device_that_stopped_listening() {
        let (area, theirs) = area_on_both("milk", "bread");
        let pair = pair(vec![theirs]);
        pair.exchange(std::slice::from_ref(&area));
        pair.answered();
        pair.host.stop_listening();
        let is_gone = try_for_a_while(|| pair.caller.connect(&pair.host_key).err());
        assert_eq!(is_gone, Some(NotReachable));
    }

    #[test]
    fn new_way_to_reach_this_device_is_reported_but_not_a_lost_one() {
        let peer = loopback_peers(1).remove(0);
        let (sender, reported) = mpsc::channel();
        peer.listen(
            &draw_secret(),
            &[],
            Arc::new(drop),
            Arc::new(move || {
                let _ = sender.send(());
            }),
        );
        let current = peer.current().clone();
        let change = |is_added: bool| {
            let current = current.clone();
            let changed = peer.background.run(async move {
                let ready = timeout(Duration::from_secs(5), ready(&current));
                let endpoint = ready.await.ok()??;
                let address = "127.0.0.1:9".parse().ok()?;
                // Wait until somebody watches.
                tokio::time::sleep(Duration::from_millis(100)).await;
                if is_added {
                    endpoint.add_external_addr(address).await;
                } else {
                    endpoint.remove_external_addr(&address).await;
                }
                Some(())
            });
            assert_eq!(changed, Some(()));
        };
        change(true);
        reported.recv_timeout(Duration::from_secs(5)).unwrap();
        while reported.recv_timeout(Duration::from_millis(300)).is_ok() {}
        change(false);
        assert!(reported.recv_timeout(Duration::from_millis(500)).is_err());
    }
}
