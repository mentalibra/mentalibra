//! Runs a [`SyncSession`] over an ordered byte stream (QUIC stream, pipe, …).

use std::sync::Mutex;

use automerge::AutoCommit;
use tokio::io::{AsyncRead, AsyncWrite};

use crate::{
    SyncError,
    frame::{read_frame, write_frame},
    session::{Role, SyncSession},
};

/// What a finished sync session did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncOutcome {
    /// Frames this side sent.
    pub sent_frames: usize,
    /// Whether the local document received changes from the peer.
    pub changed: bool,
    /// Whether the histories contradict each other. The document must not be
    /// used any more: it may hold a part of the peer's changes.
    pub is_split: bool,
}

/// Syncs `doc` with the peer on the other end of `reader`/`writer` until both
/// sides are in sync.
///
/// The document lock is only held while a frame is produced or applied, never
/// across network waits, so the UI can keep editing during a slow sync.
pub async fn sync_over<R, W>(
    doc: &Mutex<AutoCommit>,
    role: Role,
    session: SyncSession,
    reader: &mut R,
    writer: &mut W,
) -> Result<SyncOutcome, SyncError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut session = session;
    let mut changed = false;
    let mut my_turn = role == Role::Initiator;
    while !session.is_finished() {
        if my_turn {
            let frame = session.next_frame(&mut lock(doc))?;
            write_frame(writer, &frame).await?;
        } else {
            let frame = read_frame(reader).await?;
            changed |= session.receive(&mut lock(doc), frame)?;
        }
        my_turn = !my_turn;
    }
    Ok(SyncOutcome {
        sent_frames: session.sent_frames(),
        changed,
        is_split: session.is_split(),
    })
}

/// A poisoned lock only means another thread panicked mid-edit; the Automerge
/// document itself stays consistent, so we keep going.
fn lock(doc: &Mutex<AutoCommit>) -> std::sync::MutexGuard<'_, AutoCommit> {
    doc.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use automerge::{ROOT, ReadDoc, transaction::Transactable};
    use tokio::io::{AsyncWriteExt, duplex};

    use super::*;
    use crate::frame::Frame;

    fn doc_with(key: &str, value: &str) -> Mutex<AutoCommit> {
        let mut doc = AutoCommit::new();
        doc.put(ROOT, key, value).unwrap();
        Mutex::new(doc)
    }

    fn value(doc: &Mutex<AutoCommit>, key: &str) -> Option<String> {
        doc.lock()
            .unwrap()
            .get(ROOT, key)
            .unwrap()
            .and_then(|(value, _)| value.into_string().ok())
    }

    async fn sync_pair(
        a: Arc<Mutex<AutoCommit>>,
        b: Arc<Mutex<AutoCommit>>,
    ) -> (SyncOutcome, SyncOutcome) {
        let (a_end, b_end) = duplex(64);
        let (mut a_read, mut a_write) = tokio::io::split(a_end);
        let (mut b_read, mut b_write) = tokio::io::split(b_end);
        let responder = tokio::spawn(async move {
            sync_over(
                &b,
                Role::Responder,
                SyncSession::new(),
                &mut b_read,
                &mut b_write,
            )
            .await
        });
        let initiator = sync_over(
            &a,
            Role::Initiator,
            SyncSession::new(),
            &mut a_read,
            &mut a_write,
        );
        // A deadlock (both sides waiting to read) must fail, not hang.
        let initiator = tokio::time::timeout(std::time::Duration::from_secs(5), initiator)
            .await
            .expect("sync did not finish")
            .unwrap();
        (initiator, responder.await.unwrap().unwrap())
    }

    #[tokio::test]
    async fn both_sides_get_each_others_changes() {
        let a = Arc::new(doc_with("from_a", "hello"));
        let b = Arc::new(doc_with("from_b", "hi"));
        let (out_a, out_b) = sync_pair(a.clone(), b.clone()).await;
        assert_eq!(value(&a, "from_b").as_deref(), Some("hi"));
        assert_eq!(value(&b, "from_a").as_deref(), Some("hello"));
        assert!(out_a.changed && out_b.changed);
        assert!(out_a.sent_frames > 0 && out_b.sent_frames > 0);
    }

    #[tokio::test]
    async fn only_the_receiving_side_reports_a_change() {
        let a = Arc::new(doc_with("entry", "milk"));
        let b = Arc::new(Mutex::new(AutoCommit::new()));
        let (out_a, out_b) = sync_pair(a, b.clone()).await;
        assert!(!out_a.changed);
        assert!(out_b.changed);
        assert_eq!(value(&b, "entry").as_deref(), Some("milk"));
    }

    #[tokio::test]
    async fn responder_waits_for_the_initiator() {
        // The responder must read first; a responder that wrote first would
        // put a frame into the pipe that we can observe here.
        let doc = doc_with("entry", "milk");
        let (mut ours, theirs) = duplex(64);
        let (mut r, mut w) = tokio::io::split(theirs);
        let run = sync_over(&doc, Role::Responder, SyncSession::new(), &mut r, &mut w);
        tokio::pin!(run);
        let waited = tokio::time::timeout(std::time::Duration::from_millis(50), &mut run).await;
        assert!(waited.is_err(), "responder finished without input");
        let mut probe = [0u8; 1];
        let peeked = tokio::time::timeout(
            std::time::Duration::from_millis(10),
            tokio::io::AsyncReadExt::read(&mut ours, &mut probe),
        )
        .await;
        assert!(peeked.is_err(), "responder wrote before reading");
    }

    #[tokio::test]
    async fn peer_hanging_up_is_an_error() {
        let doc = doc_with("entry", "milk");
        let (ours, mut theirs) = duplex(64);
        theirs.shutdown().await.unwrap();
        drop(theirs);
        let (mut r, mut w) = tokio::io::split(ours);
        let error = sync_over(&doc, Role::Responder, SyncSession::new(), &mut r, &mut w)
            .await
            .unwrap_err();
        assert!(matches!(error, SyncError::Io(_)));
    }

    #[tokio::test]
    async fn frame_budget_stops_the_session() {
        let doc = doc_with("entry", "milk");
        let (ours, theirs) = duplex(1024);
        let (mut r, mut w) = tokio::io::split(ours);
        // A peer that keeps answering with garbage-free quiet frames would end
        // the session; one that always sends quiet *and* never lets us finish
        // is simulated by a budget of one frame.
        let (mut tr, mut tw) = tokio::io::split(theirs);
        let peer = tokio::spawn(async move {
            let _ = read_frame(&mut tr).await;
            write_frame(&mut tw, &Frame::Quiet).await.unwrap();
            let _ = read_frame(&mut tr).await;
        });
        let run = sync_over(
            &doc,
            Role::Initiator,
            SyncSession::with_max_frames(1),
            &mut r,
            &mut w,
        );
        let error = tokio::time::timeout(std::time::Duration::from_secs(5), run)
            .await
            .expect("session hung")
            .unwrap_err();
        assert!(matches!(error, SyncError::TooManyFrames(1)));
        drop((r, w));
        tokio::time::timeout(std::time::Duration::from_secs(5), peer)
            .await
            .expect("peer hung")
            .unwrap();
    }

    #[test]
    fn poisoned_lock_is_recovered() {
        let doc = Arc::new(doc_with("entry", "milk"));
        let clone = doc.clone();
        let _ = std::thread::spawn(move || {
            let _guard = clone.lock().unwrap();
            panic!("poison");
        })
        .join();
        assert!(doc.is_poisoned());
        assert!(lock(&doc).get(ROOT, "entry").unwrap().is_some());
    }
}
