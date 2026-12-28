//! Decides when the devices sync.

use std::{
    collections::BTreeSet,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};

use mentalibra_core::household::AreaId;

/// Why the devices sync now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncTrigger {
    /// Something was changed on this device.
    Changed,
    /// The app was started or unlocked.
    Started,
    NetworkAvailable,
    /// The private area was opened, or closed in the middle of a sync.
    OpenAreasChanged,
    /// Somebody does not want to wait.
    Requested,
    /// Nothing else happened for some time.
    Scheduled,
}

/// How long the queue waits.
#[derive(Debug, Clone, Copy)]
pub struct SyncPauses {
    /// Collects changes that follow each other quickly.
    pub after_change: Duration,
    /// Syncs on its own after this time.
    pub without_trigger: Duration,
}

impl Default for SyncPauses {
    fn default() -> Self {
        Self {
            after_change: Duration::from_secs(2),
            without_trigger: Duration::from_secs(15 * 60),
        }
    }
}

/// Takes the triggers. Clones add to the same queue.
#[derive(Debug, Clone)]
pub struct SyncQueue {
    senders: Vec<Sender<SyncTrigger>>,
    changed_areas: Arc<Mutex<BTreeSet<AreaId>>>,
}

/// The other end of a [`SyncQueue`], for a single thread.
#[derive(Debug)]
pub struct SyncRequests {
    receiver: Receiver<SyncTrigger>,
    pauses: SyncPauses,
}

impl SyncQueue {
    pub fn new(pauses: SyncPauses) -> (Self, SyncRequests) {
        let mut queue = Self {
            senders: Vec::new(),
            changed_areas: Arc::default(),
        };
        let requests = queue.listen(pauses);
        (queue, requests)
    }

    /// Passes the triggers on to one more thread, which does not have to wait
    /// for a sync. Clones made before do not know of it.
    pub fn listen(&mut self, pauses: SyncPauses) -> SyncRequests {
        let (sender, receiver) = mpsc::channel();
        self.senders.push(sender);
        SyncRequests { receiver, pauses }
    }

    /// Asks for a sync. Never waits.
    pub fn add(&self, trigger: SyncTrigger) {
        for sender in &self.senders {
            // Nobody listens any more while the app ends.
            let _ = sender.send(trigger);
        }
    }
}

impl SyncQueue {
    /// Asks for a sync because this device has changed the area. Call it once
    /// the change is in the session.
    pub fn add_change(&self, area_id: AreaId) {
        self.changed_areas().insert(area_id);
        self.add(SyncTrigger::Changed);
    }

    /// The areas this device has changed since somebody last asked. Whatever
    /// is synced afterwards has these changes.
    pub fn take_changed_areas(&self) -> BTreeSet<AreaId> {
        std::mem::take(&mut *self.changed_areas())
    }

    fn changed_areas(&self) -> MutexGuard<'_, BTreeSet<AreaId>> {
        let areas = self.changed_areas.lock();
        areas.unwrap_or_else(PoisonError::into_inner)
    }
}

impl SyncRequests {
    /// Waits until it is time to sync. Whatever was added during the last
    /// sync leads to one more, not to several. Returns `None` once every
    /// [`SyncQueue`] is gone.
    pub fn wait_for_next(&self) -> Option<SyncTrigger> {
        let mut trigger = match self.receiver.recv_timeout(self.pauses.without_trigger) {
            Ok(trigger) => trigger,
            Err(RecvTimeoutError::Timeout) => return Some(SyncTrigger::Scheduled),
            Err(RecvTimeoutError::Disconnected) => return None,
        };
        let collected = Instant::now() + self.pauses.after_change;
        while trigger == SyncTrigger::Changed {
            let remaining = collected.saturating_duration_since(Instant::now());
            match self.receiver.recv_timeout(remaining) {
                Ok(next) => trigger = next,
                Err(_) => break,
            }
        }
        while self.receiver.try_recv().is_ok() {}
        Some(trigger)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Longer than any test takes, so reaching it means waiting in vain.
    const LONG: Duration = Duration::from_secs(10);

    fn queue(after_change: Duration, without_trigger: Duration) -> (SyncQueue, SyncRequests) {
        SyncQueue::new(SyncPauses {
            after_change,
            without_trigger,
        })
    }

    #[test]
    fn waits_two_seconds_after_a_change_and_a_quarter_hour_without_one() {
        let pauses = SyncPauses::default();
        assert_eq!(pauses.after_change, Duration::from_millis(2_000));
        assert_eq!(pauses.without_trigger, Duration::from_secs(900));
    }

    #[test]
    fn changed_areas_are_told_once() {
        let (queue, requests) = queue(Duration::ZERO, LONG);
        let areas = [1, 2].map(|number| AreaId::from_bytes([number; 16]));
        for area_id in [areas[1], areas[0], areas[1]] {
            queue.clone().add_change(area_id);
        }
        assert_eq!(requests.wait_for_next(), Some(SyncTrigger::Changed));
        assert_eq!(queue.take_changed_areas(), BTreeSet::from(areas));
        assert_eq!(queue.take_changed_areas(), BTreeSet::new());
    }

    #[test]
    fn ten_quick_changes_lead_to_one_sync() {
        let (queue, requests) = queue(Duration::from_millis(200), Duration::from_millis(300));
        let adding = std::thread::spawn(move || {
            for _ in 0..10 {
                queue.add(SyncTrigger::Changed);
                std::thread::sleep(Duration::from_millis(5));
            }
            queue
        });
        let started = Instant::now();
        assert_eq!(requests.wait_for_next(), Some(SyncTrigger::Changed));
        assert!(started.elapsed() >= Duration::from_millis(200));
        let _queue = adding.join().unwrap();
        assert_eq!(requests.wait_for_next(), Some(SyncTrigger::Scheduled));
    }

    #[test]
    fn other_triggers_do_not_wait_for_changes() {
        let (queue, requests) = queue(LONG, LONG);
        let started = Instant::now();
        queue.add(SyncTrigger::Started);
        assert_eq!(requests.wait_for_next(), Some(SyncTrigger::Started));
        queue.add(SyncTrigger::Changed);
        queue.add(SyncTrigger::NetworkAvailable);
        assert_eq!(
            requests.wait_for_next(),
            Some(SyncTrigger::NetworkAvailable)
        );
        assert!(started.elapsed() < LONG);
    }

    #[test]
    fn whatever_came_during_a_sync_leads_to_one_more() {
        let (queue, requests) = queue(LONG, Duration::from_millis(20));
        for _ in 0..3 {
            queue.add(SyncTrigger::NetworkAvailable);
        }
        assert_eq!(
            requests.wait_for_next(),
            Some(SyncTrigger::NetworkAvailable)
        );
        assert_eq!(requests.wait_for_next(), Some(SyncTrigger::Scheduled));
    }

    #[test]
    fn every_thread_gets_each_trigger() {
        let (mut queue, requests) = queue(LONG, LONG);
        let others = queue.listen(SyncPauses {
            after_change: Duration::ZERO,
            without_trigger: LONG,
        });
        let queue = queue.clone();
        queue.add(SyncTrigger::Changed);
        assert_eq!(others.wait_for_next(), Some(SyncTrigger::Changed));
        queue.add(SyncTrigger::Started);
        assert_eq!(requests.wait_for_next(), Some(SyncTrigger::Started));
        assert_eq!(others.wait_for_next(), Some(SyncTrigger::Started));
    }

    #[test]
    fn ends_with_the_last_queue() {
        let (queue, requests) = queue(LONG, LONG);
        drop(queue);
        assert_eq!(requests.wait_for_next(), None);
    }
}
