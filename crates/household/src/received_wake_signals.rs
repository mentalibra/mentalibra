//! How often other devices may wake this one.

use std::{
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

/// Whoever knows the address could empty the battery with signals.
const PAUSE: Duration = Duration::from_secs(30);

/// Remembers the signals this process has received.
#[derive(Debug, Default)]
pub struct ReceivedWakeSignals {
    /// When the last sync after a signal starts, maybe in the future.
    last_sync_at: Mutex<Option<Instant>>,
}

impl ReceivedWakeSignals {
    pub const fn new() -> Self {
        Self {
            last_sync_at: Mutex::new(None),
        }
    }

    /// Notes a signal. Returns how long to wait before syncing, often not at
    /// all, or `None` if a sync is about to start anyway. No signal is lost:
    /// those that come too soon have one sync together.
    pub fn add(&self, now: Instant) -> Option<Duration> {
        let last = self.last_sync_at.lock();
        let mut last = last.unwrap_or_else(PoisonError::into_inner);
        if last.is_some_and(|last| last > now) {
            return None;
        }
        let pause = last.map_or(Duration::ZERO, |last| {
            PAUSE.saturating_sub(now.saturating_duration_since(last))
        });
        *last = Some(now + pause);
        Some(pause)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thousand_signals_lead_to_two_syncs_a_minute() {
        let signals = ReceivedWakeSignals::new();
        let start = Instant::now();
        let mut syncs = Vec::new();
        for number in 0..1_000 {
            let at = Duration::from_millis(number * 60);
            if let Some(pause) = signals.add(start + at) {
                syncs.push(at + pause);
            }
        }
        assert_eq!(syncs, [0, 30, 60].map(Duration::from_secs));
        let later = signals.add(start + Duration::from_secs(500));
        assert_eq!(later, Some(Duration::ZERO));
    }

    #[test]
    fn a_signal_as_the_sync_starts_gets_a_sync_of_its_own() {
        let signals = ReceivedWakeSignals::new();
        let now = Instant::now();
        assert_eq!(signals.add(now), Some(Duration::ZERO));
        assert_eq!(signals.add(now), Some(PAUSE));
        assert_eq!(signals.add(now + PAUSE), Some(PAUSE));
    }
}
