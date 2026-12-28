//! Where an invited device meets the inviting one.
//!
//! Both sides derive the key of a temporary endpoint from the invitation, so
//! the code alone is enough to find it. The new device connects with its own
//! final key, which the connection proves. It first hears what it is offered.
//! Once somebody agreed there, it sends its request with its share of the
//! comparison number and hears the share of the inviting device. Then it waits
//! on the same connection until a person decides.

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
    endpoint::{
        Connection, ConnectionError, Incoming, RecvStream, SendStream, WeakConnectionHandle,
    },
};
use mentalibra_core::{
    device_log::{JoinOffer, Ownership},
    household::{DevicePublicKeys, JoinRequest, RecoveryRequest, Timestamp},
    number_comparison::{ComparisonNonce, NonceCommitment},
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
const ALPN: &[u8] = b"mentalibra/pairing/3";

/// Separates this key from any other derived from the same invitation.
const KEY_PURPOSE: &[u8] = b"mentalibra rendezvous endpoint v1";

/// One byte says whether the request is held, the rest is the share.
const RECEPTION_LENGTH: usize = 33;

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

/// How the joining device ends the connection: it gave up or understood
/// nothing, or it has read the last answer.
const HUNG_UP: u32 = 0;
const ANSWER_HEARD: u32 = 1;

/// How long somebody may think about an offer: as long as an invitation is
/// valid.
const OFFER_TIME: Duration = Duration::from_secs(10 * 60);
/// How long an invitation can be used, with a minute to spare: whether it is
/// still valid is decided elsewhere, and what was decided in time must arrive.
const INVITATION_TIME: Duration = Duration::from_secs(11 * 60);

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

/// Why the inviting device does not hold a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestProblem {
    /// The invitation belongs to another request already, or it has ended.
    TurnedAway,
    /// The invitation has ended, or the connection broke.
    NotReachable,
}

/// What the inviting device does with a join request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reception {
    /// A person will decide. The other device hears this share and waits.
    Held(ComparisonNonce),
    /// Nobody will be asked. The other device is turned away and never hears
    /// the share.
    Refused,
}

/// Called with every request that arrives while none is waiting, and the
/// share of the device that sent it.
pub type RequestListener = Arc<dyn Fn(JoinRequest, ComparisonNonce) -> Reception + Send + Sync>;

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
    pub commitment: NonceCommitment,
    request: oneshot::Sender<OutgoingRequest>,
}

/// A request on its way to the inviting device.
#[derive(Debug)]
struct OutgoingRequest {
    message: Vec<u8>,
    held: mpsc::Sender<Result<HeldRequest, RequestProblem>>,
}

impl JoinCall {
    /// Sends the request and returns once the inviting device holds it.
    pub fn send_request(
        self,
        request: &JoinRequest,
        nonce: ComparisonNonce,
    ) -> Result<HeldRequest, RequestProblem> {
        let (held, result) = mpsc::channel();
        let outgoing = OutgoingRequest {
            message: encode(&RequestMessage {
                device_name: request.device_name.clone(),
                sealing_key: request.public_keys.sealing,
                consent: request.consent.to_vec(),
                nonce,
            }),
            held,
        };
        self.request
            .send(outgoing)
            .map_err(|_| RequestProblem::NotReachable)?;
        result.recv().unwrap_or(Err(RequestProblem::NotReachable))
    }
}

/// The inviting device holds the request. Nobody listens to its answer yet.
/// Dropping it hangs up.
pub struct HeldRequest {
    pub inviting_nonce: ComparisonNonce,
    listener: oneshot::Sender<AnswerListener>,
    hang_up: HangUp,
}

/// Called once with the decision of the inviting device. Returns whether this
/// device took it.
type AnswerListener = Box<dyn FnOnce(JoinApproval) -> bool + Send>;

/// Hangs up when dropped. Whoever listens hears nothing any more.
#[derive(Debug)]
pub struct HangUp {
    _waits: oneshot::Sender<()>,
}

impl fmt::Debug for HeldRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("HeldRequest")
    }
}

impl HeldRequest {
    /// Listens to the answer from now on. `on_answer` is called once, when a
    /// person has decided on the other device or the connection broke. The
    /// other device hears that its answer arrived only if `on_answer` took it.
    pub fn await_answer(
        self,
        on_answer: impl FnOnce(JoinApproval) -> bool + Send + 'static,
    ) -> HangUp {
        let _ = self.listener.send(Box::new(on_answer));
        self.hang_up
    }
}

/// A join request on the wire. The endpoint key is missing on purpose: the
/// connection proves it.
#[derive(Serialize, Deserialize)]
struct RequestMessage {
    device_name: String,
    sealing_key: [u8; 32],
    consent: Vec<u8>,
    nonce: ComparisonNonce,
}

/// The offer on the wire.
#[derive(Serialize, Deserialize)]
struct OfferMessage {
    offer: JoinOffer,
    commitment: NonceCommitment,
}

/// The first answer to a request, always as long as [`RECEPTION_LENGTH`]. The
/// decision follows on the same stream.
#[derive(Serialize, Deserialize)]
struct ReceptionMessage {
    is_held: bool,
    nonce: ComparisonNonce,
}

/// The other end of a request that waits for a decision. Dropping it hangs
/// up.
#[derive(Debug)]
struct WaitingPeer {
    answer: oneshot::Sender<OutgoingAnswer>,
    /// Tells whether the device is still there. Does not keep it connected.
    connection: WeakConnectionHandle,
}

/// The decision on its way to the waiting device.
#[derive(Debug)]
struct OutgoingAnswer {
    message: Vec<u8>,
    /// Hears whether the message was delivered.
    delivery: oneshot::Sender<bool>,
}

/// How far a rendezvous has come.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Stage {
    /// Its time can run out.
    #[default]
    Open,
    /// The answer is on its way, however long it takes.
    Decided,
    Ended,
}

/// What the inviting device keeps open.
#[derive(Debug, Default)]
struct Meeting {
    endpoint: Option<Endpoint>,
    waiting: Option<WaitingPeer>,
    /// Tells an old invitation from the current one.
    invitation_id: u64,
    stage: Stage,
}

/// Connects two devices that share nothing but an invitation.
#[derive(Debug)]
pub struct RendezvousProvider {
    background: Background,
    network: Network,
    meeting: Arc<Mutex<Meeting>>,
    /// How long an invitation can be used.
    invitation_time: Duration,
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
            invitation_time: INVITATION_TIME,
            recovery: Arc::default(),
        }
    }

    /// Makes this device reachable for whoever knows the secret, and tells
    /// them the offer and the commitment. Replaces an earlier rendezvous; a
    /// device still waiting there hears a rejection.
    pub fn open_rendezvous(
        &self,
        invitation_id: u64,
        secret: &HouseholdInvitationSecret,
        relay_urls: &[String],
        offer: JoinOffer,
        commitment: NonceCommitment,
        listener: RequestListener,
    ) {
        // Dropping the waiting connection ends it.
        let old = std::mem::replace(
            &mut *lock(&self.meeting),
            Meeting {
                invitation_id,
                ..Meeting::default()
            },
        );
        if let Some(endpoint) = old.endpoint {
            self.background.spawn(async move { endpoint.close().await });
        }
        let message: Arc<[u8]> = encode(&OfferMessage { offer, commitment }).into();
        let (network, meeting) = (self.network.clone(), self.meeting.clone());
        let (key, relays) = (endpoint_key(secret), relay_mode(relay_urls));
        let ending = self.meeting.clone();
        let open_for = self.invitation_time;
        self.background.spawn(async move {
            sleep(open_for).await;
            // An answer that has begun takes as long as it needs.
            let has_run_out = decide(&mut lock(&ending), invitation_id);
            if has_run_out {
                end_meeting(&ending, invitation_id, encode(&JoinApproval::Rejected)).await;
            }
        });
        self.background.spawn(async move {
            let Some(endpoint) = network.bind(key, relays, ALPN, true).await else {
                return;
            };
            if !hold_endpoint(&meeting, invitation_id, &endpoint) {
                endpoint.close().await;
                return;
            }
            while let Some(incoming) = endpoint.accept().await {
                tokio::spawn(receive(
                    incoming,
                    message.clone(),
                    meeting.clone(),
                    invitation_id,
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
                let message: OfferMessage = decode(&read_message(&connection).await?)?;
                Some((connection, message))
            };
            if let Ok(Some((connection, OfferMessage { offer, commitment }))) =
                timeout_at(deadline, reached).await
            {
                let (request, outgoing) = oneshot::channel();
                let _ = got.send(JoinCall {
                    offer,
                    commitment,
                    request,
                });
                let is_heard = match timeout(OFFER_TIME, outgoing).await {
                    Ok(Ok(outgoing)) => send_request(&connection, outgoing).await,
                    _ => false,
                };
                let code = if is_heard { ANSWER_HEARD } else { HUNG_UP };
                connection.close(code.into(), b"done");
            } else {
                drop(got);
            }
            endpoint.close().await;
        });
        call.recv().map_err(|_| NotReachable)
    }

    /// Claims the device that waits for this invitation, right before
    /// something is saved for it. From then on the time of the invitation does
    /// not run out: an answer must follow. Fails if nobody waits any more.
    pub fn begin_answer(&self, invitation_id: u64) -> Result<(), NotReachable> {
        let mut meeting = lock(&self.meeting);
        let peer = meeting.waiting.as_ref();
        let connection = peer.and_then(|peer| peer.connection.upgrade());
        let is_waiting = connection.is_some_and(|open| open.close_reason().is_none());
        if is_waiting && decide(&mut meeting, invitation_id) {
            Ok(())
        } else {
            Err(NotReachable)
        }
    }

    /// Answers the device that waits for this invitation and ends the
    /// rendezvous: an invitation is good for one device. Returns once the
    /// answer arrived, or fails if it could not be delivered in time. Leaves a
    /// newer invitation alone.
    pub fn send_join_approval(
        &self,
        invitation_id: u64,
        approval: &JoinApproval,
    ) -> Result<(), NotReachable> {
        let message = encode(approval);
        let meeting = self.meeting.clone();
        let (done, finished) = mpsc::channel();
        self.background.spawn(async move {
            let _ = done.send(end_meeting(&meeting, invitation_id, message).await);
        });
        let is_delivered = finished.recv().unwrap_or(false);
        is_delivered.then_some(()).ok_or(NotReachable)
    }

    /// Tells the device that waits for this invitation that it may not join.
    pub fn send_rejection(&self, invitation_id: u64) {
        // Whoever does not hear it is not let in either.
        let _ = self.send_join_approval(invitation_id, &JoinApproval::Rejected);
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
                    let offer: JoinOffer = decode(&read_message(&connection).await?)?;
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
                    // A broken connection counts as a rejection.
                    let approval = approval.unwrap_or(JoinApproval::Rejected);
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
                send_message(&connection, &encode(&offer)).await?;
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

/// Settles once who ends this rendezvous: an answer or its time.
fn decide(meeting: &mut Meeting, invitation_id: u64) -> bool {
    let is_open = meeting.invitation_id == invitation_id && meeting.stage == Stage::Open;
    if is_open {
        meeting.stage = Stage::Decided;
    }
    is_open
}

/// Keeps the endpoint, unless this rendezvous has ended or a newer one was
/// opened in the meantime.
fn hold_endpoint(meeting: &Mutex<Meeting>, invitation_id: u64, endpoint: &Endpoint) -> bool {
    let mut meeting = lock(meeting);
    let current = meeting.invitation_id == invitation_id && meeting.stage != Stage::Ended;
    if current {
        meeting.endpoint = Some(endpoint.clone());
    }
    current
}

/// Tells the waiting device the answer, if there is one, and is not reachable
/// any more. Leaves a newer rendezvous alone. Returns whether the answer was
/// delivered.
async fn end_meeting(meeting: &Mutex<Meeting>, invitation_id: u64, message: Vec<u8>) -> bool {
    let (waiting, endpoint) = {
        let mut meeting = lock(meeting);
        if meeting.invitation_id != invitation_id {
            return false;
        }
        meeting.stage = Stage::Ended;
        (meeting.waiting.take(), meeting.endpoint.take())
    };
    let mut is_delivered = false;
    if let Some(peer) = waiting {
        let (delivery, delivered) = oneshot::channel();
        let _ = peer.answer.send(OutgoingAnswer { message, delivery });
        is_delivered = delivered.await.unwrap_or(false);
    }
    if let Some(endpoint) = endpoint {
        endpoint.close().await;
    }
    is_delivered
}

/// Makes the offer, takes one request and either keeps the device waiting or
/// turns it away.
async fn receive(
    incoming: Incoming,
    offer: Arc<[u8]>,
    meeting: Arc<Mutex<Meeting>>,
    invitation_id: u64,
    listener: RequestListener,
) {
    let Some(received) = read_request(incoming, &offer).await else {
        return;
    };
    let ReceivedRequest {
        request,
        nonce,
        connection,
        mut answer,
    } = received;
    let (peer, decision) = oneshot::channel();
    let has_place = {
        let mut current = lock(&meeting);
        let is_free = current.invitation_id == invitation_id
            && current.stage == Stage::Open
            && current.waiting.is_none();
        if is_free {
            current.waiting = Some(WaitingPeer {
                answer: peer,
                connection: connection.weak_handle(),
            });
        }
        is_free
    };
    // Asked without the lock, so that the listener may answer right away.
    let reception = if has_place {
        listener(request, nonce)
    } else {
        Reception::Refused
    };
    let (is_held, inviting_nonce) = match reception {
        Reception::Held(nonce) => (true, nonce),
        Reception::Refused => (false, ComparisonNonce([0; 32])),
    };
    let message = encode(&ReceptionMessage {
        is_held,
        nonce: inviting_nonce,
    });
    if !is_held {
        if has_place {
            let mut current = lock(&meeting);
            if current.invitation_id == invitation_id {
                current.waiting = None;
            }
        }
        deliver(&connection, &mut answer, &message).await;
        return;
    }
    if !matches!(
        timeout(REQUEST_TIME, answer.write_all(&message)).await,
        Ok(Ok(()))
    ) {
        return;
    }
    tokio::select! {
        biased;
        // Without a decision, a newer invitation replaced this one.
        decided = decision => {
            if let Ok(OutgoingAnswer { message, delivery }) = decided {
                let _ = delivery.send(deliver(&connection, &mut answer, &message).await);
            }
        }
        // Whoever has gone is not let in any more.
        _ = connection.closed() => {}
    }
}

/// Sends the last message on a connection. Returns whether it arrived.
async fn deliver(connection: &Connection, answer: &mut SendStream, message: &[u8]) -> bool {
    let delivery = async {
        answer.write_all(message).await.ok()?;
        answer.finish().ok()?;
        // The other side says so once it has read all. Any other end means
        // that it may have heard nothing.
        match connection.closed().await {
            ConnectionError::ApplicationClosed(close) => {
                (close.error_code == ANSWER_HEARD.into()).then_some(())
            }
            _ => None,
        }
    };
    match timeout(DELIVERY_TIME, delivery).await {
        Ok(Some(())) => true,
        _ => {
            warn!("the answer to a join request was not delivered");
            false
        }
    }
}

/// A request as it came in, with the stream for the answers.
struct ReceivedRequest {
    request: JoinRequest,
    nonce: ComparisonNonce,
    connection: Connection,
    answer: SendStream,
}

async fn read_request(incoming: Incoming, offer: &[u8]) -> Option<ReceivedRequest> {
    let offered = async {
        let connection = incoming.await.ok()?;
        send_message(&connection, offer).await?;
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
    Some(ReceivedRequest {
        request,
        nonce: message.nonce,
        connection,
        answer,
    })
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

async fn send_message(connection: &Connection, message: &[u8]) -> Option<()> {
    let mut stream = connection.open_uni().await.ok()?;
    stream.write_all(message).await.ok()?;
    stream.finish().ok()
}

async fn read_message(connection: &Connection) -> Option<Vec<u8>> {
    let mut stream = connection.accept_uni().await.ok()?;
    stream.read_to_end(REQUEST_LIMIT).await.ok()
}

/// Sends the request, hears whether it is held and waits until a person
/// decided or somebody hangs up. Returns whether it heard the last answer and
/// took it.
async fn send_request(connection: &Connection, outgoing: OutgoingRequest) -> bool {
    let OutgoingRequest { message, held } = outgoing;
    let sending = async {
        let (mut send, mut answer) = connection.open_bi().await.ok()?;
        send.write_all(&message).await.ok()?;
        send.finish().ok()?;
        let mut reception = [0; RECEPTION_LENGTH];
        answer.read_exact(&mut reception).await.ok()?;
        Some((answer, decode::<ReceptionMessage>(&reception)?))
    };
    let Ok(Some((answer, reception))) = timeout(REQUEST_TIME, sending).await else {
        return false;
    };
    if !reception.is_held {
        let _ = held.send(Err(RequestProblem::TurnedAway));
        return true;
    }
    let (listener, listening) = oneshot::channel();
    let (waits, mut hung_up) = oneshot::channel();
    let _ = held.send(Ok(HeldRequest {
        inviting_nonce: reception.nonce,
        listener,
        hang_up: HangUp { _waits: waits },
    }));
    let Ok(on_answer) = listening.await else {
        return false;
    };
    // Read only now: before, nobody had checked who is on the other side.
    tokio::select! {
        biased;
        _ = &mut hung_up => false,
        approval = read_answer(answer) => {
            let is_complete = approval.is_some();
            // A broken connection counts as a rejection.
            let is_taken = on_answer(approval.unwrap_or(JoinApproval::Rejected));
            is_complete && is_taken
        }
    }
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

async fn read_answer(mut answer: RecvStream) -> Option<JoinApproval> {
    decode(&answer.read_to_end(ANSWER_LIMIT).await.ok()?)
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
    use std::sync::LazyLock;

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

    const INVITING: ComparisonNonce = ComparisonNonce([7; 32]);
    const COMMITMENT: NonceCommitment = NonceCommitment([9; 32]);
    const HELD: Reception = Reception::Held(INVITING);

    /// The same one throughout a test run.
    static JOINING: LazyLock<ComparisonNonce> =
        LazyLock::new(SecretProvider::draw_comparison_nonce);

    /// The invitation every test opens unless it needs a second one.
    const FIRST: u64 = 1;

    /// Opens a rendezvous and returns the requests that arrive there.
    fn open(
        host: &RendezvousProvider,
        secret: &HouseholdInvitationSecret,
        reception: Reception,
    ) -> mpsc::Receiver<JoinRequest> {
        open_as(FIRST, host, secret, reception)
    }

    fn open_as(
        invitation_id: u64,
        host: &RendezvousProvider,
        secret: &HouseholdInvitationSecret,
        reception: Reception,
    ) -> mpsc::Receiver<JoinRequest> {
        let (sender, requests) = mpsc::channel();
        host.open_rendezvous(
            invitation_id,
            secret,
            &[],
            offer(Ownership::NewPerson),
            COMMITMENT,
            Arc::new(move |request, nonce| {
                assert_eq!(nonce, *JOINING);
                let _ = sender.send(request);
                reception
            }),
        );
        requests
    }

    /// A joining device whose request is held.
    struct Joining {
        answers: mpsc::Receiver<JoinApproval>,
        hang_up: HangUp,
    }

    /// Sends a request and listens to the answer.
    fn join(
        guest: &RendezvousProvider,
        secret: &HouseholdInvitationSecret,
        device: &JoiningDevice,
    ) -> Result<Joining, RequestProblem> {
        let (sender, answers) = mpsc::channel();
        let call = guest
            .call_inviting_device(secret, &device.device_secrets)
            .map_err(|NotReachable| RequestProblem::NotReachable)?;
        let held = call.send_request(&request(device), *JOINING)?;
        assert_eq!(held.inviting_nonce, INVITING);
        let hang_up = held.await_answer(move |answer| sender.send(answer).is_ok());
        Ok(Joining { answers, hang_up })
    }

    /// Fails instead of hanging.
    fn next<T>(receiver: &mpsc::Receiver<T>) -> T {
        receiver.recv_timeout(Duration::from_secs(5)).unwrap()
    }

    fn assert_rejected(joining: &Joining) {
        assert!(matches!(next(&joining.answers), JoinApproval::Rejected));
    }

    #[test]
    fn request_arrives_and_the_approval_comes_back_complete() {
        let (host, guest) = loopback_devices();
        let secret = SecretProvider::draw_invitation_secret();
        let requests = open(&host, &secret, HELD);
        let device = joining_device("Laptop");
        let joining = join(&guest, &secret, &device).unwrap();
        assert_eq!(next(&requests), request(&device));

        let area = EncryptedArea {
            format: 1,
            area_id: AreaId::from_bytes([1; 16]),
            key_version: 1,
            nonce: [2; 24],
            ciphertext: vec![3; 3_000_000],
        };
        let approval = JoinApproval::Approved(SealedJoinApproval {
            keys: Vec::new(),
            areas: vec![area.clone()],
            device_log: vec![5; 3_000],
            decisions: vec![6],
        });
        assert_eq!(host.send_join_approval(FIRST, &approval), Ok(()));
        let JoinApproval::Approved(approval) = next(&joining.answers) else {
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
        let requests = open(&host, &secret, HELD);
        let device = joining_device("Laptop");
        let call = guest
            .call_inviting_device(&secret, &device.device_secrets)
            .unwrap();
        assert_eq!(call.offer, offer(Ownership::NewPerson));
        assert_eq!(call.commitment, COMMITMENT);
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
    fn debug_output_of_a_held_request_names_only_the_type() {
        let request = HeldRequest {
            inviting_nonce: INVITING,
            listener: oneshot::channel().0,
            hang_up: HangUp {
                _waits: oneshot::channel().0,
            },
        };
        assert_eq!(format!("{request:?}"), "HeldRequest");
    }

    #[test]
    fn agreeing_after_the_invitation_ended_reaches_nobody() {
        let (host, guest) = loopback_devices();
        let secret = SecretProvider::draw_invitation_secret();
        let requests = open(&host, &secret, HELD);
        let device = joining_device("Laptop");
        let call = guest
            .call_inviting_device(&secret, &device.device_secrets)
            .unwrap();
        host.send_rejection(FIRST);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(
            call.send_request(&request(&device), *JOINING).err(),
            Some(RequestProblem::NotReachable)
        );
        assert!(requests.try_recv().is_err());
    }

    #[test]
    fn rejection_arrives_and_ends_the_invitation() {
        let (host, guest) = loopback_devices();
        let secret = SecretProvider::draw_invitation_secret();
        let requests = open(&host, &secret, HELD);
        let answers = join(&guest, &secret, &joining_device("Laptop")).unwrap();
        next(&requests);
        host.send_rejection(FIRST);
        assert_rejected(&answers);
        assert!(join(&guest, &secret, &joining_device("Tablet")).is_err());
    }

    #[test]
    fn wrong_code_reaches_nobody() {
        let (host, guest) = loopback_devices();
        let requests = open(&host, &SecretProvider::draw_invitation_secret(), HELD);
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
            let requests = open(&host, &secret, HELD);
            assert!(joining.join().unwrap());
            next(&requests);
        });
    }

    #[test]
    fn broken_connection_counts_as_a_rejection() {
        let (host, guest) = loopback_devices();
        let secret = SecretProvider::draw_invitation_secret();
        let requests = open(&host, &secret, HELD);
        let answers = join(&guest, &secret, &joining_device("Laptop")).unwrap();
        next(&requests);
        let secret = SecretProvider::draw_invitation_secret();
        open_as(2, &host, &secret, HELD);
        assert_rejected(&answers);
    }

    #[test]
    fn new_invitation_replaces_one_that_is_still_opening() {
        let (host, guest) = loopback_devices();
        let old = SecretProvider::draw_invitation_secret();
        let new = SecretProvider::draw_invitation_secret();
        open(&host, &old, HELD);
        let requests = open_as(2, &host, &new, HELD);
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
        let requests = open(&host, &secret, HELD);
        let first = join(&guest, &secret, &joining_device("Laptop")).unwrap();
        assert_eq!(next(&requests).device_name, "Laptop");
        let second = join(&guest, &secret, &joining_device("Tablet"));
        assert_eq!(second.err(), Some(RequestProblem::TurnedAway));
        assert!(requests.try_recv().is_err());
        assert!(
            first.answers.try_recv().is_err(),
            "the first one still waits"
        );
    }

    #[test]
    fn refused_request_makes_room_for_the_next() {
        let (host, guest) = loopback_devices();
        let secret = SecretProvider::draw_invitation_secret();
        let requests = open(&host, &secret, Reception::Refused);
        for name in ["Laptop", "Tablet"] {
            let refused = join(&guest, &secret, &joining_device(name));
            assert_eq!(refused.err(), Some(RequestProblem::TurnedAway));
            assert_eq!(next(&requests).device_name, name);
        }
    }

    /// The share must reach nobody but the one device that is held.
    #[test]
    fn a_device_that_is_turned_away_hears_no_share() {
        let (host, guest) = loopback_devices();
        let secret = SecretProvider::draw_invitation_secret();
        let _requests = open(&host, &secret, HELD);
        let first = join(&guest, &secret, &joining_device("Laptop")).unwrap();
        let device = joining_device("Tablet");
        let answer = send_raw(&guest, &secret, &device, &raw_request());
        assert_eq!(answer, [0; RECEPTION_LENGTH]);
        assert!(first.answers.try_recv().is_err());
    }

    /// A connection that broke off after the share was shown.
    #[test]
    fn an_invitation_stays_taken_after_the_connection_broke() {
        let (host, guest) = loopback_devices();
        let secret = SecretProvider::draw_invitation_secret();
        let _requests = open(&host, &secret, HELD);
        drop(join(&guest, &secret, &joining_device("Laptop")).unwrap());
        std::thread::sleep(Duration::from_millis(300));
        let second = join(&guest, &secret, &joining_device("Tablet"));
        assert_eq!(second.err(), Some(RequestProblem::TurnedAway));
    }

    #[test]
    fn whoever_hangs_up_hears_no_answer() {
        let (host, guest) = loopback_devices();
        let secret = SecretProvider::draw_invitation_secret();
        let requests = open(&host, &secret, HELD);
        let joining = join(&guest, &secret, &joining_device("Laptop")).unwrap();
        next(&requests);
        drop(joining.hang_up);
        host.send_rejection(FIRST);
        let heard = joining.answers.recv_timeout(Duration::from_secs(5));
        assert_eq!(heard.err(), Some(mpsc::RecvTimeoutError::Disconnected));
    }

    #[test]
    fn an_answer_that_is_not_taken_does_not_count_as_delivered() {
        let (host, guest) = loopback_devices();
        let secret = SecretProvider::draw_invitation_secret();
        let requests = open(&host, &secret, HELD);
        let device = joining_device("Laptop");
        let call = guest
            .call_inviting_device(&secret, &device.device_secrets)
            .unwrap();
        let held = call.send_request(&request(&device), *JOINING).unwrap();
        next(&requests);
        let _hang_up = held.await_answer(|_| false);
        let sent = host.send_join_approval(FIRST, &JoinApproval::Rejected);
        assert_eq!(sent, Err(NotReachable));
    }

    #[test]
    fn an_answer_waits_until_somebody_listens() {
        let (host, guest) = loopback_devices();
        let secret = SecretProvider::draw_invitation_secret();
        let requests = open(&host, &secret, HELD);
        let device = joining_device("Laptop");
        let call = guest
            .call_inviting_device(&secret, &device.device_secrets)
            .unwrap();
        let held = call.send_request(&request(&device), *JOINING).unwrap();
        next(&requests);
        std::thread::scope(|scope| {
            scope.spawn(|| host.send_rejection(FIRST));
            std::thread::sleep(Duration::from_millis(200));
            let (sender, answers) = mpsc::channel();
            let _hang_up = held.await_answer(move |answer| sender.send(answer).is_ok());
            assert!(matches!(next(&answers), JoinApproval::Rejected));
        });
    }

    #[test]
    fn whoever_answers_in_time_still_reaches_the_other_device() {
        let spare = INVITATION_TIME.saturating_sub(OFFER_TIME);
        assert_eq!(spare, Duration::from_secs(60));
    }

    /// Saving takes longer than what is left of the invitation.
    #[test]
    fn a_begun_answer_arrives_after_the_invitation_ran_out() {
        let (mut host, guest) = loopback_devices();
        host.invitation_time = Duration::from_secs(4);
        let secret = SecretProvider::draw_invitation_secret();
        let requests = open(&host, &secret, HELD);
        let joining = join(&guest, &secret, &joining_device("Laptop")).unwrap();
        next(&requests);
        assert_eq!(host.begin_answer(2), Err(NotReachable), "another one");
        assert_eq!(host.begin_answer(FIRST), Ok(()));
        assert_eq!(host.begin_answer(FIRST), Err(NotReachable), "only once");
        let heard = joining.answers.recv_timeout(Duration::from_secs(5));
        assert_eq!(heard.err(), Some(mpsc::RecvTimeoutError::Timeout));
        let sent = host.send_join_approval(FIRST, &JoinApproval::Rejected);
        assert_eq!(sent, Ok(()));
        assert_rejected(&joining);
    }

    #[test]
    fn no_answer_begins_once_nobody_waits() {
        let (mut host, guest) = loopback_devices();
        let secret = SecretProvider::draw_invitation_secret();
        let requests = open(&host, &secret, HELD);
        assert_eq!(host.begin_answer(FIRST), Err(NotReachable), "nobody yet");
        let joining = join(&guest, &secret, &joining_device("Laptop")).unwrap();
        next(&requests);
        drop(joining.hang_up);
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(host.begin_answer(FIRST), Err(NotReachable), "hung up");

        host.invitation_time = Duration::from_secs(4);
        // Another address: the former rendezvous may still be ending.
        let secret = SecretProvider::draw_invitation_secret();
        let requests = open_as(2, &host, &secret, HELD);
        let joining = join(&guest, &secret, &joining_device("Laptop")).unwrap();
        next(&requests);
        assert_rejected(&joining);
        assert_eq!(host.begin_answer(2), Err(NotReachable), "too late");
        let sent = host.send_join_approval(2, &JoinApproval::Rejected);
        assert_eq!(sent, Err(NotReachable), "nobody is there to hear it");
    }

    /// It may have closed the connection for any reason.
    #[test]
    fn only_a_device_that_says_so_has_heard_the_answer() {
        let (host, guest) = loopback_devices();
        let secret = SecretProvider::draw_invitation_secret();
        let requests = open(&host, &secret, HELD);
        std::thread::scope(|scope| {
            scope.spawn(|| send_raw(&guest, &secret, &joining_device("Laptop"), &raw_request()));
            next(&requests);
            let sent = host.send_join_approval(FIRST, &JoinApproval::Rejected);
            assert_eq!(sent, Err(NotReachable));
        });
    }

    /// The endpoint may be ready only after the invitation has ended.
    #[test]
    fn an_ended_rendezvous_takes_no_endpoint() {
        let (host, _) = loopback_devices();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let key = SecretKey::from_bytes(&[1; 32]);
        let bound = host.network.bind(key, RelayMode::Disabled, ALPN, true);
        let endpoint = runtime.block_on(bound).unwrap();
        lock(&host.meeting).invitation_id = FIRST;
        assert!(!hold_endpoint(&host.meeting, 2, &endpoint));
        assert!(hold_endpoint(&host.meeting, FIRST, &endpoint));
        host.send_rejection(FIRST);
        assert!(!hold_endpoint(&host.meeting, FIRST, &endpoint));
        assert!(lock(&host.meeting).endpoint.is_none());
    }

    #[test]
    fn nobody_waits_longer_than_the_invitation_lasts() {
        let (mut host, guest) = loopback_devices();
        host.invitation_time = Duration::from_millis(1500);
        let secret = SecretProvider::draw_invitation_secret();
        let _requests = open(&host, &secret, HELD);
        let joining = join(&guest, &secret, &joining_device("Laptop")).unwrap();
        assert_rejected(&joining);
        let late = join(&guest, &secret, &joining_device("Tablet"));
        assert_eq!(late.err(), Some(RequestProblem::NotReachable));
        // The newer one is not ended by the time of the older one.
        let requests = open_as(2, &host, &secret, HELD);
        host.send_rejection(FIRST);
        let _tablet = join(&guest, &secret, &joining_device("Tablet")).unwrap();
        next(&requests);
    }

    #[test]
    fn an_answer_for_an_earlier_invitation_reaches_nobody() {
        let (host, guest) = loopback_devices();
        let secret = SecretProvider::draw_invitation_secret();
        let requests = open_as(2, &host, &secret, HELD);
        let joining = join(&guest, &secret, &joining_device("Laptop")).unwrap();
        next(&requests);
        host.send_rejection(FIRST);
        let heard = joining.answers.recv_timeout(Duration::from_millis(300));
        assert_eq!(heard.err(), Some(mpsc::RecvTimeoutError::Timeout));
        host.send_rejection(2);
        assert_rejected(&joining);
    }

    fn raw_request() -> Vec<u8> {
        encode(&RequestMessage {
            device_name: "Tablet".into(),
            sealing_key: [1; 32],
            consent: vec![6; 64],
            nonce: *JOINING,
        })
    }

    /// Plays a device that keeps to no rules: sends the bytes and returns
    /// everything that comes back.
    fn send_raw(
        guest: &RendezvousProvider,
        secret: &HouseholdInvitationSecret,
        device: &JoiningDevice,
        message: &[u8],
    ) -> Vec<u8> {
        let (network, host) = (guest.network.clone(), endpoint_key(secret).public());
        let key = secret_key(&device.device_secrets.endpoint);
        let message = message.to_vec();
        let (got, answer) = mpsc::channel();
        guest.background.spawn(async move {
            let endpoint = network.bind(key, RelayMode::Default, ALPN, false).await;
            let endpoint = endpoint.unwrap();
            let connection = connect(&endpoint, host, ALPN).await;
            read_message(&connection).await.unwrap();
            let (mut send, mut answer) = connection.open_bi().await.unwrap();
            send.write_all(&message).await.unwrap();
            send.finish().unwrap();
            let _ = got.send(answer.read_to_end(ANSWER_LIMIT).await.unwrap());
            connection.close(HUNG_UP.into(), b"done");
            endpoint.close().await;
        });
        next(&answer)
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
