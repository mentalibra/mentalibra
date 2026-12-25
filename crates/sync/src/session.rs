//! The I/O-free sync loop between two peers.
//!
//! Peers take turns: the initiator sends first, then each side answers every
//! frame it receives with exactly one frame of its own. A side is finished
//! once the last frame it sent *and* the last frame it received were both
//! [`Frame::Quiet`]. Because turns alternate, both sides reach that point in
//! the same exchange: one right after sending, the other right after receiving.

use automerge::{
    AutoCommit, AutomergeError,
    sync::{self, SyncDoc},
};

use crate::{SyncError, frame::Frame, sync_message_rules::SyncMessageRules};

/// Default upper bound of frames one side sends in a session.
///
/// Automerge converges in a handful of round trips; the bound only stops a
/// misbehaving peer from keeping a connection busy forever.
pub const DEFAULT_MAX_FRAMES: usize = 256;

/// Which side opened the connection. The initiator sends the first frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Initiator,
    Responder,
}

/// Sync state for one peer during one connection.
#[derive(Debug)]
pub struct SyncSession {
    state: sync::State,
    sent_quiet: bool,
    received_quiet: bool,
    is_split: bool,
    sent_frames: usize,
    max_frames: usize,
}

impl Default for SyncSession {
    fn default() -> Self {
        Self::new()
    }
}

impl SyncSession {
    /// A fresh session with [`DEFAULT_MAX_FRAMES`].
    pub fn new() -> Self {
        Self::with_max_frames(DEFAULT_MAX_FRAMES)
    }

    /// A fresh session that fails once it would send more than `max_frames`.
    pub fn with_max_frames(max_frames: usize) -> Self {
        Self {
            state: sync::State::new(),
            sent_quiet: false,
            received_quiet: false,
            is_split: false,
            sent_frames: 0,
            max_frames,
        }
    }

    /// Both peers have said they have nothing more to send.
    pub fn is_finished(&self) -> bool {
        self.sent_quiet && self.received_quiet
    }

    /// The peer contradicts the history of this document: both hold a
    /// different change in the same place. Syncing alone cannot
    /// merge them.
    pub fn is_split(&self) -> bool {
        self.is_split
    }

    /// Number of frames this side has sent so far.
    pub fn sent_frames(&self) -> usize {
        self.sent_frames
    }

    /// Produces the next frame to send. After a split there is nothing more
    /// to say, but the peer still gets its turns.
    pub fn next_frame(&mut self, doc: &mut AutoCommit) -> Result<Frame, SyncError> {
        if self.sent_frames >= self.max_frames {
            return Err(SyncError::TooManyFrames(self.max_frames));
        }
        let frame = if self.is_split {
            Frame::Quiet
        } else {
            match doc.sync().generate_sync_message(&mut self.state) {
                Some(message) => Frame::Message(message.encode()),
                None => Frame::Quiet,
            }
        };
        self.sent_frames += 1;
        self.sent_quiet = frame.is_quiet();
        Ok(frame)
    }

    /// Applies a frame from the peer. Returns `true` if the document changed.
    pub fn receive(&mut self, doc: &mut AutoCommit, frame: Frame) -> Result<bool, SyncError> {
        self.received_quiet = frame.is_quiet();
        let Frame::Message(bytes) = frame else {
            return Ok(false);
        };
        let message = sync::Message::decode(&bytes)
            .map_err(|error| SyncError::InvalidMessage(error.to_string()))?;
        if !SyncMessageRules::is_usable(&message) {
            return Err(SyncError::InvalidMessage("out of bounds".into()));
        }
        if self.is_split {
            return Ok(false);
        }
        let before = doc.get_heads();
        let applied = doc.sync().receive_sync_message(&mut self.state, message);
        match applied {
            Ok(()) => Ok(doc.get_heads() != before),
            Err(AutomergeError::DuplicateSeqNumber(..)) => {
                self.is_split = true;
                Ok(false)
            }
            Err(error) => Err(error.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use automerge::{ROOT, ReadDoc, transaction::Transactable};

    use super::*;

    fn doc_with(key: &str, value: &str) -> AutoCommit {
        let mut doc = AutoCommit::new();
        doc.put(ROOT, key, value).unwrap();
        doc
    }

    fn value(doc: &AutoCommit, key: &str) -> Option<String> {
        doc.get(ROOT, key)
            .unwrap()
            .and_then(|(value, _)| value.into_string().ok())
    }

    /// Runs both sessions in strict turns, like two peers on a stream.
    /// Returns how many frames each side sent.
    fn run_in_turns(a: &mut AutoCommit, b: &mut AutoCommit) -> (usize, usize) {
        let mut sa = SyncSession::new();
        let mut sb = SyncSession::new();
        let mut sender_is_a = true;
        loop {
            let (from, from_session, to, to_session) = if sender_is_a {
                (&mut *a, &mut sa, &mut *b, &mut sb)
            } else {
                (&mut *b, &mut sb, &mut *a, &mut sa)
            };
            let frame = from_session.next_frame(from).unwrap();
            let sender_done = from_session.is_finished();
            to_session.receive(to, frame).unwrap();
            assert_eq!(
                sender_done,
                to_session.is_finished(),
                "both sides must finish in the same exchange"
            );
            if sender_done {
                return (sa.sent_frames(), sb.sent_frames());
            }
            sender_is_a = !sender_is_a;
        }
    }

    #[test]
    fn contradicting_histories_end_the_session_without_an_error() {
        // Two clones go on as the same writer.
        let mut a = doc_with("common", "yes");
        let mut b = a.clone();
        a.put(ROOT, "from_a", "hello").unwrap();
        b.put(ROOT, "from_b", "hi").unwrap();
        let (mut sa, mut sb) = (SyncSession::new(), SyncSession::new());
        assert!(!sa.is_split());
        for _ in 0..20 {
            let frame = sa.next_frame(&mut a).unwrap();
            sb.receive(&mut b, frame).unwrap();
            if sb.is_finished() {
                break;
            }
            let frame = sb.next_frame(&mut b).unwrap();
            sa.receive(&mut a, frame).unwrap();
            if sa.is_finished() {
                break;
            }
        }
        assert!(sa.is_finished() && sb.is_finished());
        assert!(sa.is_split() || sb.is_split());
    }

    #[test]
    fn after_a_split_nothing_is_sent_or_applied() {
        let mut doc = doc_with("common", "yes");
        let mut other = doc_with("from_other", "hi");
        let mut session = SyncSession::new();
        session.is_split = true;
        assert!(session.next_frame(&mut doc).unwrap().is_quiet());
        let frame = SyncSession::new().next_frame(&mut other).unwrap();
        assert!(!frame.is_quiet());
        assert!(!session.receive(&mut doc, frame).unwrap());
        assert_eq!(session.sent_frames(), 1);
    }

    #[test]
    fn a_message_out_of_bounds_is_refused() {
        let mut doc = doc_with("entry", "milk");
        let filter = [1, 8, 65, 0];
        let start = [0x42, 0, 0, 1, 0, filter.len() as u8];
        let bytes = [&start[..], &filter, &[0]].concat();
        let refused = SyncSession::new().receive(&mut doc, Frame::Message(bytes));
        assert!(matches!(refused, Err(SyncError::InvalidMessage(_))));
    }

    #[test]
    fn new_session_is_not_finished() {
        let session = SyncSession::new();
        assert!(!session.is_finished());
        assert_eq!(session.sent_frames(), 0);
    }

    #[test]
    fn default_equals_new() {
        let session = SyncSession::default();
        assert_eq!(session.max_frames, DEFAULT_MAX_FRAMES);
        assert!(!session.is_finished());
    }

    #[test]
    fn changes_flow_in_both_directions() {
        let mut a = doc_with("from_a", "hello");
        let mut b = doc_with("from_b", "hi");
        run_in_turns(&mut a, &mut b);
        assert_eq!(value(&a, "from_b").as_deref(), Some("hi"));
        assert_eq!(value(&b, "from_a").as_deref(), Some("hello"));
        assert_eq!(a.get_heads(), b.get_heads());
    }

    #[test]
    fn empty_peer_receives_everything() {
        let mut a = doc_with("entry", "milk");
        let mut b = AutoCommit::new();
        run_in_turns(&mut a, &mut b);
        assert_eq!(value(&b, "entry").as_deref(), Some("milk"));
    }

    #[test]
    fn peers_already_in_sync_finish_quickly() {
        let mut a = doc_with("entry", "milk");
        let mut b = a.fork();
        let (sent_a, sent_b) = run_in_turns(&mut a, &mut b);
        assert!(sent_a + sent_b <= 4, "sent {sent_a} + {sent_b} frames");
    }

    #[test]
    fn receive_reports_whether_the_document_changed() {
        let mut a = doc_with("entry", "milk");
        let mut b = AutoCommit::new();
        let mut sa = SyncSession::new();
        let mut sb = SyncSession::new();
        let mut changed = false;
        for _ in 0..6 {
            let frame = sa.next_frame(&mut a).unwrap();
            changed |= sb.receive(&mut b, frame).unwrap();
            let frame = sb.next_frame(&mut b).unwrap();
            assert!(
                !sa.receive(&mut a, frame).unwrap(),
                "a has nothing to learn"
            );
        }
        assert!(changed);
    }

    #[test]
    fn quiet_frame_changes_nothing() {
        let mut doc = doc_with("entry", "milk");
        let heads = doc.get_heads();
        let mut session = SyncSession::new();
        assert!(!session.receive(&mut doc, Frame::Quiet).unwrap());
        assert_eq!(doc.get_heads(), heads);
    }

    #[test]
    fn finished_needs_quiet_in_both_directions() {
        let mut doc = AutoCommit::new();
        let mut session = SyncSession::new();
        session.receive(&mut doc, Frame::Quiet).unwrap();
        assert!(!session.is_finished(), "only received quiet");

        let mut session = SyncSession::new();
        // First message always carries our heads, so it is never quiet.
        assert!(!session.next_frame(&mut doc).unwrap().is_quiet());
        assert!(session.next_frame(&mut doc).unwrap().is_quiet());
        assert!(!session.is_finished(), "only sent quiet");
        session.receive(&mut doc, Frame::Quiet).unwrap();
        assert!(session.is_finished());
    }

    #[test]
    fn receiving_a_message_after_quiet_reopens_the_session() {
        let mut a = doc_with("entry", "milk");
        let first = SyncSession::new().next_frame(&mut a).unwrap();

        let mut b = AutoCommit::new();
        let mut sb = SyncSession::new();
        sb.next_frame(&mut b).unwrap();
        assert!(sb.next_frame(&mut b).unwrap().is_quiet());
        sb.receive(&mut b, Frame::Quiet).unwrap();
        assert!(sb.is_finished());
        sb.receive(&mut b, first).unwrap();
        assert!(!sb.is_finished());
    }

    #[test]
    fn sending_a_message_after_quiet_reopens_the_session() {
        let mut doc = AutoCommit::new();
        let mut session = SyncSession::new();
        session.next_frame(&mut doc).unwrap();
        assert!(session.next_frame(&mut doc).unwrap().is_quiet());
        // New local change: the next frame carries it again.
        doc.put(ROOT, "entry", "bread").unwrap();
        assert!(!session.next_frame(&mut doc).unwrap().is_quiet());
        session.receive(&mut doc, Frame::Quiet).unwrap();
        assert!(!session.is_finished());
    }

    #[test]
    fn counts_sent_frames() {
        let mut doc = AutoCommit::new();
        let mut session = SyncSession::new();
        session.next_frame(&mut doc).unwrap();
        session.next_frame(&mut doc).unwrap();
        assert_eq!(session.sent_frames(), 2);
    }

    #[test]
    fn frame_budget_is_enforced() {
        let mut doc = AutoCommit::new();
        let mut session = SyncSession::with_max_frames(2);
        session.next_frame(&mut doc).unwrap();
        session.next_frame(&mut doc).unwrap();
        let error = session.next_frame(&mut doc).unwrap_err();
        assert!(matches!(error, SyncError::TooManyFrames(2)));
        assert_eq!(session.sent_frames(), 2);
    }

    #[test]
    fn garbage_is_an_invalid_message() {
        let mut doc = AutoCommit::new();
        let mut session = SyncSession::new();
        let error = session
            .receive(&mut doc, Frame::Message(vec![0xff, 0x00, 0x13]))
            .unwrap_err();
        assert!(matches!(error, SyncError::InvalidMessage(_)));
    }
}
