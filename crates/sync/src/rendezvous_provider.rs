//! Where an invited device meets the inviting one.
//!
//! Both sides derive the key of a temporary endpoint from the invitation, so
//! the code alone is enough to find it. The new device connects with its own
//! final key, which the connection proves. It first hears what it is offered.
//! Once somebody agreed there, it sends its request and waits on the same
//! connection until a person decides.

use std::{
    fmt,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use hkdf::Hkdf;
use iroh::{
    Endpoint, RelayMode, SecretKey,
    endpoint::{Connection, Incoming, RecvStream, SendStream},
};
use mentalibra_core::{
    device_log::{JoinOffer, Ownership},
    household::{DevicePublicKeys, JoinRequest, RecoveryRequest, Timestamp},
    recovery_request_codec::RecoveryRequestCodec,
};
use mentalibra_store::{
    keys::{DeviceSecrets, HouseholdInvitationSecret, JoinApproval, JoiningDevice, ProofKey},
    message_signer::MessageSigner,
    secret_provider::SecretProvider,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::Sha256;
use tokio::{
    sync::oneshot,
    task,
    time::{Instant, sleep, timeout, timeout_at},
};
use tracing::warn;

use crate::network::{Background, Network, relay_mode, secret_key};

/// Raise the number whenever the messages change.
const ALPN: &[u8] = b"mentalibra/pairing/2";

/// Separates this key from any other derived from the same invitation.
const KEY_PURPOSE: &[u8] = b"mentalibra rendezvous endpoint v1";

/// More than any name or offer needs.
const REQUEST_LIMIT: usize = 4_096;

/// Room for the family and private area of a household after many years.
const ANSWER_LIMIT: usize = 64 * 1024 * 1024;

/// The address of the inviting device takes a few seconds to spread.
const REACH_FOR: Duration = Duration::from_secs(30);
const PAUSE_BETWEEN_TRIES: Duration = Duration::from_millis(500);

/// How long one step of the exchange may take.
const REQUEST_TIME: Duration = Duration::from_secs(10);
const DELIVERY_TIME: Duration = Duration::from_secs(60);

/// How long somebody may think about an offer: as long as an invitation is
/// valid.
const OFFER_TIME: Duration = Duration::from_secs(10 * 60);

/// Raise the number whenever the recovery messages change.
const RECOVERY_ALPN: &[u8] = b"mentalibra/recovery/2";

/// A device of the household calls after every sync; nearly always nobody
/// answers, so the call must not hold up anything.
const CALL_FOR: Duration = Duration::from_secs(5);

/// How long the device that holds the sheet waits for a call.
const RECOVERY_WAIT: Duration = Duration::from_secs(20 * 60);

/// How long a caller may take until its answer arrived.
const ANSWER_TIME: Duration = Duration::from_secs(30);

/// How often a call checks whether waiting was stopped.
const STALE_CHECK: Duration = Duration::from_millis(100);

/// How long the caller waits until the recovered device confirms the answer.
const RECOVERY_DELIVERY: Duration = Duration::from_secs(10);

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

/// What a recovering device makes of an approval.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// It joins and waits for no other caller.
    Accepted,
    /// It waits for the next caller.
    Foreign,
}

/// Called with every answer of a caller while the recovering device waits.
pub type ApprovalListener = Arc<dyn Fn(JoinApproval) -> Verdict + Send + Sync>;

/// A recovery request on the wire. The connection proves the sheet, not the
/// device: its endpoint key comes with the request and signs it.
#[derive(Serialize, Deserialize)]
struct RecoveryMessage {
    person_name: String,
    device_name: String,
    endpoint_key: [u8; 32],
    sealing_key: [u8; 32],
    requested_at: i64,
    consent: Vec<u8>,
    signature: Vec<u8>,
}

/// A device that holds the sheet answered the call and waits for a
/// decision. Dropping it turns the device away.
#[derive(Debug)]
pub struct RecoveryCall {
    pub request: RecoveryRequest,
    /// The key this call came from, which the request has to name.
    pub caller_endpoint: [u8; 32],
    answer: oneshot::Sender<Vec<u8>>,
    delivered: mpsc::Receiver<bool>,
}

impl RecoveryCall {
    /// Sends the answer. Returns whether it arrived, within 10 seconds.
    pub fn answer(self, approval: &JoinApproval) -> bool {
        if self.answer.send(encode(approval)).is_err() {
            return false;
        }
        self.delivered.recv().unwrap_or(false)
    }
}

/// The inviting device was reached and waits for a request. Dropping it ends
/// the attempt.
#[derive(Debug)]
pub struct JoinCall {
    pub offer: JoinOffer,
    request: oneshot::Sender<OutgoingRequest>,
}

/// A request on its way to the inviting device.
struct OutgoingRequest {
    message: Vec<u8>,
    sent: mpsc::Sender<()>,
    on_answer: Box<dyn FnOnce(JoinApproval) + Send>,
}

impl fmt::Debug for OutgoingRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OutgoingRequest")
    }
}

impl JoinCall {
    /// Sends the request. `on_answer` is called once, when a person has
    /// decided on the other device or the connection broke.
    pub fn send_request(
        self,
        request: &JoinRequest,
        on_answer: impl FnOnce(JoinApproval) + Send + 'static,
    ) -> Result<(), NotReachable> {
        let (sent, result) = mpsc::channel();
        let outgoing = OutgoingRequest {
            message: encode(&RequestMessage {
                device_name: request.device_name.clone(),
                sealing_key: request.public_keys.sealing,
                consent: request.consent.to_vec(),
            }),
            sent,
            on_answer: Box::new(on_answer),
        };
        self.request.send(outgoing).map_err(|_| NotReachable)?;
        result.recv().map_err(|_| NotReachable)
    }
}

/// A join request on the wire. The endpoint key is missing on purpose: the
/// connection proves it.
#[derive(Serialize, Deserialize)]
struct RequestMessage {
    device_name: String,
    sealing_key: [u8; 32],
    consent: Vec<u8>,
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
    background: Background,
    network: Network,
    meeting: Arc<Mutex<Meeting>>,
    /// Counts the waits for a household, to end an old one.
    recovery: Arc<Mutex<u64>>,
}

impl RendezvousProvider {
    /// Uses the internet and the local network.
    pub fn new() -> Self {
        Self::on(Network::Everywhere)
    }

    fn on(network: Network) -> Self {
        Self {
            background: Background::new("rendezvous"),
            network,
            meeting: Arc::default(),
            recovery: Arc::default(),
        }
    }

    /// Makes this device reachable for whoever knows the secret, and tells
    /// them the offer. Replaces an
    /// earlier rendezvous; a device still waiting there hears a rejection.
    pub fn open_rendezvous(
        &self,
        secret: &HouseholdInvitationSecret,
        relay_urls: &[String],
        offer: JoinOffer,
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
                self.background.spawn(async move { endpoint.close().await });
            }
            number
        };
        let (network, meeting) = (self.network.clone(), self.meeting.clone());
        let (key, relays) = (endpoint_key(secret), relay_mode(relay_urls));
        self.background.spawn(async move {
            let Some(endpoint) = network.bind(key, relays, ALPN, true).await else {
                return;
            };
            if !hold_endpoint(&meeting, number, &endpoint) {
                endpoint.close().await;
                return;
            }
            while let Some(incoming) = endpoint.accept().await {
                tokio::spawn(receive(
                    incoming,
                    offer,
                    meeting.clone(),
                    number,
                    listener.clone(),
                ));
            }
        });
    }

    /// Looks for the inviting device and hears what it offers. Nothing about
    /// this device is told yet, except its endpoint key.
    pub fn call_inviting_device(
        &self,
        secret: &HouseholdInvitationSecret,
        device_secrets: &DeviceSecrets,
    ) -> Result<JoinCall, NotReachable> {
        let network = self.network.clone();
        let host = endpoint_key(secret).public();
        let own_key = secret_key(&device_secrets.endpoint);
        let (got, call) = mpsc::channel();
        self.background.spawn(async move {
            let Some(endpoint) = network.bind(own_key, RelayMode::Default, ALPN, false).await
            else {
                return;
            };
            let deadline = Instant::now() + network.wait_at_most(REACH_FOR);
            let reached = async {
                let connection = connect(&endpoint, host, ALPN).await;
                let offer = read_offer(&connection).await?;
                Some((connection, offer))
            };
            if let Ok(Some((connection, offer))) = timeout_at(deadline, reached).await {
                let (request, outgoing) = oneshot::channel();
                let _ = got.send(JoinCall { offer, request });
                if let Ok(Ok(outgoing)) = timeout(OFFER_TIME, outgoing).await {
                    send_request(&connection, outgoing).await;
                }
                connection.close(0u32.into(), b"done");
            } else {
                drop(got);
            }
            endpoint.close().await;
        });
        call.recv().map_err(|_| NotReachable)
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
        self.background.spawn(async move {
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

    /// Waits under the address of the sheet until a device of the household
    /// calls, for up to 20 minutes. Talks to one caller after the other and
    /// signs the request anew for each, until `on_approval` accepts one.
    /// After that time, `on_give_up` is called. A newer wait ends this one
    /// without a call.
    pub fn wait_for_household(
        &self,
        proof_key: &ProofKey,
        device: &JoiningDevice,
        person_name: &str,
        requested_at: Timestamp,
        on_approval: ApprovalListener,
        on_give_up: impl FnOnce() + Send + 'static,
    ) -> Result<(), NotReachable> {
        let number = {
            let mut current = lock(&self.recovery);
            *current += 1;
            *current
        };
        let (current, network) = (self.recovery.clone(), self.network.clone());
        let key = secret_key(&proof_key.0);
        let secrets = device.device_secrets.clone();
        let signing = secret_key(&secrets.endpoint);
        let mut request = RecoveryRequest {
            person_name: person_name.to_owned(),
            device_name: device.device_name.clone(),
            public_keys: device.public_keys,
            requested_at,
            consent: [0; 64],
            signature: [0; 64],
        };
        let (bound, result) = mpsc::channel();
        self.background.spawn(async move {
            let Some(endpoint) = network
                .bind(key, RelayMode::Default, RECOVERY_ALPN, true)
                .await
            else {
                return;
            };
            let _ = bound.send(());
            let proof_public_key = *endpoint.id().as_bytes();
            let deadline = Instant::now() + network.wait_at_most(RECOVERY_WAIT);
            let is_current = || *lock(&current) == number;
            let mut accepted = false;
            let kept = AtomicBool::new(false);
            while !accepted && is_current() {
                let next = timeout(PAUSE_BETWEEN_TRIES, endpoint.accept());
                let Ok(incoming) = timeout_at(deadline, next).await else {
                    break;
                };
                let Ok(Some(incoming)) = incoming else {
                    continue;
                };
                let limit = deadline.min(Instant::now() + network.wait_at_most(ANSWER_TIME));
                let on_approval = on_approval.clone();
                let (request, signing, secrets, kept) = (&mut request, &signing, &secrets, &kept);
                let call = async move {
                    let connection = incoming.await.ok()?;
                    if !is_current() {
                        return None;
                    }
                    let offer = read_offer(&connection).await?;
                    // Whoever holds the sheet agrees to nothing else.
                    if !matches!(offer.ownership, Ownership::WithSheet(_)) {
                        return None;
                    }
                    request.consent = MessageSigner::sign_consent(&offer, secrets);
                    let caller = *connection.remote_id().as_bytes();
                    let signed = RecoveryRequestCodec::encode_signed_part(
                        request,
                        &caller,
                        &proof_public_key,
                    );
                    request.signature = signing.sign(&signed).to_bytes();
                    let (mut send, answer) = connection.open_bi().await.ok()?;
                    send.write_all(&encode(&RecoveryMessage::from(&*request)))
                        .await
                        .ok()?;
                    send.finish().ok()?;
                    let approval = read_answer(answer).await;
                    let verdict = if is_current() {
                        task::spawn_blocking(move || on_approval(approval))
                            .await
                            .unwrap_or(Verdict::Foreign)
                    } else {
                        Verdict::Foreign
                    };
                    // Kept is kept: the receipt below can no longer undo it.
                    if verdict == Verdict::Accepted {
                        kept.store(true, Ordering::SeqCst);
                    }
                    // Only an answer that was read and kept counts as delivered.
                    if let Ok(mut confirmation) = connection.open_uni().await {
                        let kept = u8::from(verdict == Verdict::Accepted);
                        if confirmation.write_all(&[kept]).await.is_ok()
                            && confirmation.finish().is_ok()
                        {
                            let _ = timeout(REQUEST_TIME, connection.closed()).await;
                        }
                    }
                    connection.close(0u32.into(), b"answer read");
                    Some(verdict)
                };
                accepted = until_stale(call, limit, &is_current).await == Some(Verdict::Accepted)
                    || kept.load(Ordering::SeqCst);
            }
            let gave_up = !accepted && is_current();
            endpoint.close().await;
            if gave_up {
                on_give_up();
            }
        });
        result.recv().map_err(|_| NotReachable)
    }

    /// Ends waiting for a household without calling anybody back.
    pub fn stop_waiting(&self) {
        *lock(&self.recovery) += 1;
    }

    /// Calls the device that may wait under the address of a sheet, for up
    /// to 5 seconds. `None` if nobody answers with a request.
    pub fn call_recovering_device(
        &self,
        proof_public_key: &[u8; 32],
        relay_urls: &[String],
        offer: JoinOffer,
    ) -> Option<RecoveryCall> {
        let network = self.network.clone();
        let host = iroh::PublicKey::from_bytes(proof_public_key).ok()?;
        let relays = relay_mode(relay_urls);
        let (got, call) = mpsc::channel();
        self.background.spawn(async move {
            // A key of its own for every call, so that the call does not
            // disturb the endpoint this device syncs with.
            let own_key = secret_key(&SecretProvider::draw_device_secrets().endpoint);
            let Some(endpoint) = network.bind(own_key, relays, RECOVERY_ALPN, false).await else {
                return;
            };
            let deadline = Instant::now() + network.wait_at_most(CALL_FOR);
            // The whole call, request included, gives up at the deadline.
            let reached = async {
                let connection = connect(&endpoint, host, RECOVERY_ALPN).await;
                send_offer(&connection, &offer).await?;
                let (answer, mut request) = connection.accept_bi().await.ok()?;
                let bytes = request.read_to_end(REQUEST_LIMIT).await.ok()?;
                let message: RecoveryMessage = decode(&bytes)?;
                Some((connection, answer, RecoveryRequest::try_from(message).ok()?))
            };
            if let Ok(Some((connection, mut answer, request))) = timeout_at(deadline, reached).await
            {
                let (answer_sender, answer_bytes) = oneshot::channel();
                let (delivered_sender, delivered) = mpsc::channel();
                let caller_endpoint = *endpoint.id().as_bytes();
                let _ = got.send(RecoveryCall {
                    request,
                    caller_endpoint,
                    answer: answer_sender,
                    delivered,
                });
                let arrived = match timeout(ANSWER_TIME, answer_bytes).await {
                    Ok(Ok(bytes)) => {
                        let delivery = async {
                            answer.write_all(&bytes).await.ok()?;
                            answer.finish().ok()?;
                            let mut confirmation = connection.accept_uni().await.ok()?;
                            let kept = confirmation.read_to_end(1).await.ok()?;
                            connection.close(0u32.into(), b"confirmation read");
                            Some(kept == [1])
                        };
                        timeout(network.wait_at_most(RECOVERY_DELIVERY), delivery)
                            .await
                            .ok()
                            .flatten()
                            .unwrap_or(false)
                    }
                    _ => false,
                };
                let _ = delivered_sender.send(arrived);
            }
            endpoint.close().await;
        });
        call.recv().ok()
    }
}

impl From<&RecoveryRequest> for RecoveryMessage {
    fn from(request: &RecoveryRequest) -> Self {
        Self {
            person_name: request.person_name.clone(),
            device_name: request.device_name.clone(),
            endpoint_key: request.public_keys.endpoint,
            sealing_key: request.public_keys.sealing,
            requested_at: request.requested_at.unix_millis,
            consent: request.consent.to_vec(),
            signature: request.signature.to_vec(),
        }
    }
}

impl TryFrom<RecoveryMessage> for RecoveryRequest {
    type Error = ();

    fn try_from(message: RecoveryMessage) -> Result<Self, ()> {
        Ok(Self {
            person_name: message.person_name,
            device_name: message.device_name,
            public_keys: DevicePublicKeys {
                endpoint: message.endpoint_key,
                sealing: message.sealing_key,
            },
            requested_at: Timestamp {
                unix_millis: message.requested_at,
            },
            consent: message.consent.try_into().map_err(|_| ())?,
            signature: message.signature.try_into().map_err(|_| ())?,
        })
    }
}

impl Default for RendezvousProvider {
    fn default() -> Self {
        Self::new()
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

/// Keeps the endpoint, unless a newer rendezvous was opened in the meantime.
fn hold_endpoint(meeting: &Mutex<Meeting>, number: u64, endpoint: &Endpoint) -> bool {
    let mut meeting = lock(meeting);
    let current = meeting.number == number;
    if current {
        meeting.endpoint = Some(endpoint.clone());
    }
    current
}

/// Makes the offer, takes one request and either keeps the device waiting or turns it away.
async fn receive(
    incoming: Incoming,
    offer: JoinOffer,
    meeting: Arc<Mutex<Meeting>>,
    number: u64,
    listener: RequestListener,
) {
    let Some((request, peer)) = read_request(incoming, &offer).await else {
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

async fn read_request(incoming: Incoming, offer: &JoinOffer) -> Option<(JoinRequest, WaitingPeer)> {
    let offered = async {
        let connection = incoming.await.ok()?;
        send_offer(&connection, offer).await?;
        Some(connection)
    };
    let connection = timeout(REQUEST_TIME, offered).await.ok()??;
    // Somebody reads the offer first.
    let opened = timeout(OFFER_TIME, connection.accept_bi()).await.ok()?;
    let (answer, mut request) = opened.ok()?;
    let bytes = timeout(REQUEST_TIME, request.read_to_end(REQUEST_LIMIT)).await;
    let message: RequestMessage = decode(&bytes.ok()?.ok()?)?;
    let request = JoinRequest {
        device_name: message.device_name,
        public_keys: DevicePublicKeys {
            endpoint: *connection.remote_id().as_bytes(),
            sealing: message.sealing_key,
        },
        consent: message.consent.try_into().ok()?,
    };
    Some((request, WaitingPeer { connection, answer }))
}

/// Tries to connect again and again; the caller sets the deadline.
async fn connect(endpoint: &Endpoint, host: iroh::EndpointId, alpn: &[u8]) -> Connection {
    loop {
        match endpoint.connect(host, alpn).await {
            Ok(connection) => return connection,
            Err(_) => sleep(PAUSE_BETWEEN_TRIES).await,
        }
    }
}

async fn send_offer(connection: &Connection, offer: &JoinOffer) -> Option<()> {
    let mut stream = connection.open_uni().await.ok()?;
    stream.write_all(&encode(offer)).await.ok()?;
    stream.finish().ok()
}

async fn read_offer(connection: &Connection) -> Option<JoinOffer> {
    let mut stream = connection.accept_uni().await.ok()?;
    decode(&stream.read_to_end(REQUEST_LIMIT).await.ok()?)
}

/// Sends the request and waits until a person decided.
async fn send_request(connection: &Connection, outgoing: OutgoingRequest) {
    let OutgoingRequest {
        message,
        sent,
        on_answer,
    } = outgoing;
    let sending = async {
        let (mut send, answer) = connection.open_bi().await.ok()?;
        send.write_all(&message).await.ok()?;
        send.finish().ok()?;
        Some(answer)
    };
    let Ok(Some(answer)) = timeout(REQUEST_TIME, sending).await else {
        return;
    };
    let _ = sent.send(());
    on_answer(read_answer(answer).await);
}

/// Runs `call` until it ends, `limit` passes or a newer wait or a stop makes
/// it stale. Dropping the call breaks off whatever it was sending.
async fn until_stale<T>(
    call: impl Future<Output = Option<T>>,
    limit: Instant,
    is_current: &impl Fn() -> bool,
) -> Option<T> {
    let mut call = std::pin::pin!(call);
    loop {
        match timeout_at(limit.min(Instant::now() + STALE_CHECK), &mut call).await {
            Ok(outcome) => return outcome,
            Err(_) if is_current() && Instant::now() < limit => {}
            Err(_) => return None,
        }
    }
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

fn encode(message: &impl Serialize) -> Vec<u8> {
    postcard::to_stdvec(message).expect("plain data can always be written")
}

fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Option<T> {
    postcard::from_bytes(bytes).ok()
}

fn lock<T>(meeting: &Mutex<T>) -> MutexGuard<'_, T> {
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

    /// One more device that reaches the same ones as `beside`.
    pub fn loopback_device_beside(beside: &RendezvousProvider) -> RendezvousProvider {
        RendezvousProvider::on(beside.network.clone())
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        device_log::EntryId,
        household::{AreaId, SheetId},
    };
    use mentalibra_store::{
        keys::{EncryptedArea, SealedJoinApproval},
        secret_provider::SecretProvider,
    };

    use super::{test_data::loopback_devices, *};

    fn joining_device(name: &str) -> JoiningDevice {
        let device_secrets = SecretProvider::draw_new_household_keys().device_secrets;
        JoiningDevice {
            device_name: name.into(),
            public_keys: device_secrets.public_keys(),
            device_secrets,
        }
    }

    fn offer(ownership: Ownership) -> JoinOffer {
        JoinOffer {
            household_anchor: EntryId([1; 32]),
            added_by: [2; 32],
            ownership,
        }
    }

    fn request(device: &JoiningDevice) -> JoinRequest {
        JoinRequest {
            device_name: device.device_name.clone(),
            public_keys: device.public_keys,
            consent: [6; 64],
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
            offer(Ownership::NewPerson),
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
        let call = guest.call_inviting_device(secret, &device.device_secrets)?;
        call.send_request(&request(device), move |answer| {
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
        assert_eq!(next(&requests), request(&device));

        let area = EncryptedArea {
            format: 1,
            area_id: AreaId::from_bytes([1; 16]),
            key_version: 1,
            nonce: [2; 24],
            ciphertext: vec![3; 3_000_000],
        };
        host.send_join_approval(&JoinApproval::Approved(SealedJoinApproval {
            keys: Vec::new(),
            areas: vec![area.clone()],
            device_log: vec![5; 3_000],
            decisions: vec![6],
        }));
        let JoinApproval::Approved(approval) = next(&answers) else {
            panic!("rejected");
        };
        assert_eq!(approval.device_log, [5; 3_000]);
        assert_eq!(approval.decisions, [6]);
        assert_eq!(approval.areas, [area]);
    }

    #[test]
    fn offer_is_heard_before_anything_is_sent() {
        let (host, guest) = loopback_devices();
        let secret = SecretProvider::draw_invitation_secret();
        let requests = open(&host, &secret, Reception::Held);
        let device = joining_device("Laptop");
        let call = guest
            .call_inviting_device(&secret, &device.device_secrets)
            .unwrap();
        assert_eq!(call.offer, offer(Ownership::NewPerson));
        let waited = requests.recv_timeout(Duration::from_millis(300));
        assert!(waited.is_err(), "nobody agreed yet");
        // Who does not agree leaves the place to others.
        drop(call);
        join(&guest, &secret, &joining_device("Tablet")).unwrap();
        assert_eq!(next(&requests).device_name, "Tablet");
    }

    #[test]
    fn an_offer_may_be_read_for_ten_minutes() {
        assert_eq!(OFFER_TIME, Duration::from_secs(600));
    }

    #[test]
    fn debug_output_of_a_request_names_only_the_type() {
        let request = OutgoingRequest {
            message: Vec::new(),
            sent: mpsc::channel().0,
            on_answer: Box::new(drop),
        };
        assert_eq!(format!("{request:?}"), "OutgoingRequest");
    }

    #[test]
    fn agreeing_after_the_invitation_ended_reaches_nobody() {
        let (host, guest) = loopback_devices();
        let secret = SecretProvider::draw_invitation_secret();
        let requests = open(&host, &secret, Reception::Held);
        let device = joining_device("Laptop");
        let call = guest
            .call_inviting_device(&secret, &device.device_secrets)
            .unwrap();
        host.send_rejection();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(
            call.send_request(&request(&device), |_| {}),
            Err(NotReachable)
        );
        assert!(requests.try_recv().is_err());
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

    mod recovery {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use mentalibra_core::household::Timestamp;
        use mentalibra_store::keys::{ProofKey, Secret};

        use super::*;

        struct Waiting {
            proof_public_key: [u8; 32],
            device: JoiningDevice,
            approvals: mpsc::Receiver<JoinApproval>,
            gave_up: mpsc::Receiver<()>,
        }

        fn proof_key() -> ProofKey {
            ProofKey(Secret::new(
                *SecretProvider::draw_device_secrets().endpoint.expose(),
            ))
        }

        fn with_sheet() -> JoinOffer {
            offer(Ownership::WithSheet(SheetId::from_bytes([3; 16])))
        }

        /// Waits for the household and returns what arrives.
        fn wait(device: &RendezvousProvider, verdicts: &[Verdict]) -> Waiting {
            let proof = proof_key();
            let proof_public_key = *secret_key(&proof.0).public().as_bytes();
            let joining = joining_device("Old phone");
            let (sender, approvals) = mpsc::channel();
            let (give_up, gave_up) = mpsc::channel();
            let verdicts = verdicts.to_vec();
            let count = AtomicUsize::new(0);
            device
                .wait_for_household(
                    &proof,
                    &joining,
                    "Alex",
                    Timestamp { unix_millis: 9 },
                    Arc::new(move |approval| {
                        let _ = sender.send(approval);
                        let number = count.fetch_add(1, Ordering::SeqCst);
                        verdicts.get(number).copied().unwrap_or(Verdict::Foreign)
                    }),
                    move || {
                        let _ = give_up.send(());
                    },
                )
                .unwrap();
            Waiting {
                proof_public_key,
                device: joining,
                approvals,
                gave_up,
            }
        }

        fn approval(number: u8) -> JoinApproval {
            JoinApproval::Approved(SealedJoinApproval {
                keys: Vec::new(),
                areas: Vec::new(),
                device_log: vec![number],
                decisions: Vec::new(),
            })
        }

        fn content_of(approval: JoinApproval) -> Vec<u8> {
            let JoinApproval::Approved(sealed) = approval else {
                panic!("rejected");
            };
            sealed.device_log
        }

        #[test]
        fn the_call_brings_a_signed_request_and_takes_the_answer_back() {
            let (household, recovering) = loopback_devices();
            let waiting = wait(&recovering, &[Verdict::Accepted]);
            let call = household
                .call_recovering_device(&waiting.proof_public_key, &[], with_sheet())
                .expect("answered");
            let request = &call.request;
            assert_eq!(request.person_name, "Alex");
            assert_eq!(request.device_name, "Old phone");
            assert_eq!(request.public_keys, waiting.device.public_keys);
            assert_eq!(request.requested_at, Timestamp { unix_millis: 9 });
            let signed = RecoveryRequestCodec::encode_signed_part(
                request,
                &call.caller_endpoint,
                &waiting.proof_public_key,
            );
            let signer = iroh::PublicKey::from_bytes(&request.public_keys.endpoint).unwrap();
            let signature = iroh::Signature::from_bytes(&request.signature);
            assert!(signer.verify(&signed, &signature).is_ok());
            assert!(MessageSigner::verify_consent(
                &with_sheet(),
                &request.public_keys,
                &request.consent
            ));

            assert!(call.answer(&approval(3)));
            assert_eq!(content_of(next(&waiting.approvals)), [3]);
            assert!(
                household
                    .call_recovering_device(&waiting.proof_public_key, &[], with_sheet())
                    .is_none(),
                "accepted: nobody waits any more"
            );
            assert!(waiting.gave_up.try_recv().is_err());
        }

        #[test]
        fn a_foreign_answer_keeps_the_device_waiting_for_the_next_caller() {
            let (household, recovering) = loopback_devices();
            let waiting = wait(&recovering, &[Verdict::Foreign, Verdict::Accepted]);
            let first = household
                .call_recovering_device(&waiting.proof_public_key, &[], with_sheet())
                .unwrap();
            let first_signature = first.request.signature;
            assert!(!first.answer(&approval(1)), "a foreign answer is not kept");
            next(&waiting.approvals);
            let second = household
                .call_recovering_device(&waiting.proof_public_key, &[], with_sheet())
                .unwrap();
            assert_ne!(second.request.signature, first_signature);
            assert!(second.answer(&approval(2)));
            assert_eq!(content_of(next(&waiting.approvals)), [2]);
        }

        #[test]
        fn whoever_holds_the_sheet_agrees_to_nothing_else() {
            let (household, recovering) = loopback_devices();
            let waiting = wait(&recovering, &[Verdict::Accepted]);
            for ownership in [Ownership::OwnDevice, Ownership::NewPerson] {
                let call = household.call_recovering_device(
                    &waiting.proof_public_key,
                    &[],
                    offer(ownership),
                );
                assert!(call.is_none());
            }
            assert!(waiting.approvals.try_recv().is_err());
            let call =
                household.call_recovering_device(&waiting.proof_public_key, &[], with_sheet());
            assert!(call.is_some(), "still waiting");
        }

        #[test]
        fn a_dropped_call_counts_as_a_rejection() {
            let (household, recovering) = loopback_devices();
            let waiting = wait(&recovering, &[]);
            drop(
                household
                    .call_recovering_device(&waiting.proof_public_key, &[], with_sheet())
                    .unwrap(),
            );
            assert!(matches!(next(&waiting.approvals), JoinApproval::Rejected));
            assert!(
                household
                    .call_recovering_device(&waiting.proof_public_key, &[], with_sheet())
                    .is_some(),
                "still waiting"
            );
        }

        #[test]
        fn nobody_answers_where_nobody_waits() {
            let (household, _) = loopback_devices();
            let unused = *secret_key(&proof_key().0).public().as_bytes();
            assert!(
                household
                    .call_recovering_device(&unused, &[], with_sheet())
                    .is_none()
            );
        }

        #[test]
        fn a_stopped_wait_answers_nobody_and_does_not_give_up() {
            let (household, recovering) = loopback_devices();
            let waiting = wait(&recovering, &[]);
            recovering.stop_waiting();
            std::thread::sleep(Duration::from_millis(1_200));
            assert!(
                household
                    .call_recovering_device(&waiting.proof_public_key, &[], with_sheet())
                    .is_none()
            );
            assert!(waiting.gave_up.try_recv().is_err());
        }

        #[test]
        fn a_stop_during_a_call_breaks_it_off() {
            let (household, recovering) = loopback_devices();
            let waiting = wait(&recovering, &[Verdict::Accepted]);
            let call = household
                .call_recovering_device(&waiting.proof_public_key, &[], with_sheet())
                .unwrap();
            recovering.stop_waiting();
            std::thread::sleep(Duration::from_millis(300));
            assert!(!call.answer(&approval(1)));
            assert!(waiting.approvals.try_recv().is_err());
            assert!(waiting.gave_up.try_recv().is_err());
        }

        #[test]
        fn a_recovering_device_waits_twenty_minutes() {
            assert_eq!(RECOVERY_WAIT, Duration::from_secs(20 * 60));
        }

        #[test]
        fn a_newer_wait_ends_the_one_before() {
            let (_, recovering) = loopback_devices();
            let first = wait(&recovering, &[]);
            let second = wait(&recovering, &[]);
            next(&second.gave_up);
            std::thread::sleep(Duration::from_millis(300));
            assert!(first.gave_up.try_recv().is_err());
        }

        #[test]
        fn a_wait_after_a_stop_leaves_the_one_before_ended() {
            let (_, recovering) = loopback_devices();
            let first = wait(&recovering, &[]);
            recovering.stop_waiting();
            let second = wait(&recovering, &[]);
            next(&second.gave_up);
            std::thread::sleep(Duration::from_millis(300));
            assert!(first.gave_up.try_recv().is_err());
        }

        /// Runs `until_stale` on a call that ends after `ends_after`, or never.
        fn run_until_stale(
            ends_after: Option<Duration>,
            limit: Duration,
            current: bool,
        ) -> (Option<()>, Duration) {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_time()
                .build()
                .unwrap();
            runtime.block_on(async {
                let started = Instant::now();
                let call = async move {
                    match ends_after {
                        Some(after) => sleep(after).await,
                        None => std::future::pending::<()>().await,
                    }
                    Some(())
                };
                let outcome = timeout(
                    Duration::from_secs(3),
                    until_stale(call, started + limit, &|| current),
                )
                .await
                .expect("until_stale must end on its own");
                (outcome, started.elapsed())
            })
        }

        #[test]
        fn a_call_that_ends_in_time_counts() {
            let (outcome, _) = run_until_stale(
                Some(Duration::from_millis(350)),
                Duration::from_secs(1),
                true,
            );
            assert_eq!(outcome, Some(()));
        }

        #[test]
        fn a_call_is_broken_off_at_its_limit() {
            let (outcome, took) = run_until_stale(None, Duration::from_millis(350), true);
            assert_eq!(outcome, None);
            assert!(took >= Duration::from_millis(350), "{took:?}");
        }

        #[test]
        fn a_stale_call_is_broken_off_at_once() {
            let (outcome, took) = run_until_stale(None, Duration::from_secs(2), false);
            assert_eq!(outcome, None);
            assert!(took < Duration::from_millis(500), "{took:?}");
        }

        #[test]
        fn the_device_gives_up_after_its_time() {
            let (_, recovering) = loopback_devices();
            let waiting = wait(&recovering, &[]);
            next(&waiting.gave_up);
        }

        #[test]
        fn requests_survive_the_wire() {
            let request = RecoveryRequest {
                person_name: "Alex".into(),
                device_name: "Phone".into(),
                public_keys: DevicePublicKeys {
                    endpoint: [1; 32],
                    sealing: [2; 32],
                },
                requested_at: Timestamp { unix_millis: -3 },
                consent: [5; 64],
                signature: [4; 64],
            };
            let message: RecoveryMessage =
                decode(&encode(&RecoveryMessage::from(&request))).unwrap();
            assert_eq!(RecoveryRequest::try_from(message), Ok(request));
            let short = RecoveryMessage {
                signature: vec![4; 63],
                ..RecoveryMessage::from(&RecoveryRequest {
                    person_name: String::new(),
                    device_name: String::new(),
                    public_keys: DevicePublicKeys {
                        endpoint: [0; 32],
                        sealing: [0; 32],
                    },
                    requested_at: Timestamp { unix_millis: 0 },
                    consent: [0; 64],
                    signature: [0; 64],
                })
            };
            assert!(RecoveryRequest::try_from(short).is_err());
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
