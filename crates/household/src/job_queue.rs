//! Decides when this device looks for work.

use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    time::Duration,
};

use mentalibra_core::job::JobTrigger;

/// Looks for work on its own after this time. A device must not wait much
/// longer than its turn.
const PAUSE: Duration = Duration::from_secs(5 * 60);

/// Takes the triggers. Clones add to the same queue.
#[derive(Debug, Clone)]
pub struct JobQueue {
    sender: Sender<JobTrigger>,
}

/// The other end of a [`JobQueue`], for a single thread.
#[derive(Debug)]
pub struct JobRequests {
    receiver: Receiver<JobTrigger>,
    pause: Duration,
}

impl JobQueue {
    pub fn new() -> (Self, JobRequests) {
        Self::with_pause(PAUSE)
    }

    fn with_pause(pause: Duration) -> (Self, JobRequests) {
        let (sender, receiver) = mpsc::channel();
        (Self { sender }, JobRequests { receiver, pause })
    }

    /// Never waits.
    pub fn add(&self, trigger: JobTrigger) {
        // Nobody listens any more while the app ends.
        let _ = self.sender.send(trigger);
    }
}

impl JobRequests {
    /// Waits until there may be work. Whatever was added in the meantime comes
    /// together: each job somebody asked for, and one trigger for the rest.
    /// Returns `None` once every [`JobQueue`] is gone.
    pub fn wait_for_next(&self) -> Option<Vec<JobTrigger>> {
        let first = match self.receiver.recv_timeout(self.pause) {
            Ok(trigger) => trigger,
            Err(RecvTimeoutError::Timeout) => return Some(vec![JobTrigger::Scheduled]),
            Err(RecvTimeoutError::Disconnected) => return None,
        };
        let mut triggers = Vec::new();
        for trigger in std::iter::once(first).chain(self.receiver.try_iter()) {
            if !triggers.contains(&trigger) {
                triggers.push(trigger);
            }
        }
        // It covers what the others would do.
        if triggers.contains(&JobTrigger::Started) {
            let is_covered =
                |trigger: &_| matches!(trigger, JobTrigger::Synced | JobTrigger::Scheduled);
            triggers.retain(|trigger| !is_covered(trigger));
        }
        Some(triggers)
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::household::JobId;

    use super::*;

    const REQUESTED: JobTrigger = JobTrigger::Requested(JobId::from_bytes([7; 16]));

    #[test]
    fn what_was_added_in_the_meantime_comes_once() {
        use JobTrigger::{Scheduled, Started, Synced};
        let (queue, requests) = JobQueue::with_pause(Duration::ZERO);
        for (added, expected) in [
            (vec![], vec![Scheduled]),
            (vec![Synced, Synced], vec![Synced]),
            (
                vec![Synced, REQUESTED, Synced, REQUESTED],
                vec![Synced, REQUESTED],
            ),
            (
                vec![Synced, Started, Scheduled, REQUESTED],
                vec![Started, REQUESTED],
            ),
        ] {
            for trigger in added {
                queue.clone().add(trigger);
            }
            assert_eq!(requests.wait_for_next(), Some(expected));
        }
    }

    #[test]
    fn it_waits_for_five_minutes_and_ends_with_the_app() {
        let (queue, requests) = JobQueue::new();
        assert_eq!(requests.pause, Duration::from_secs(300));
        drop(queue);
        assert_eq!(requests.wait_for_next(), None);
    }
}
