//! Which phones have to be woken, and how often.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use mentalibra_core::household::{AreaId, DeviceId};

/// Ten quick changes wake a phone once, and nobody uses up the free service.
const PAUSE_BETWEEN_SIGNALS: Duration = Duration::from_secs(60);

/// A phone that has to hear of something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueSignal {
    pub device_id: DeviceId,
    areas: BTreeSet<AreaId>,
}

/// The signals for now, and when to look again.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DueSignals {
    pub signals: Vec<DueSignal>,
    pub next_in: Option<Duration>,
}

/// Remembers the signals of this process. Clones share them. A restart
/// forgets them; the regular sync makes up for that.
#[derive(Debug, Clone, Default)]
pub struct WakeSignals {
    partners: Arc<Mutex<BTreeMap<DeviceId, Partner>>>,
}

#[derive(Debug, Default)]
struct Partner {
    /// Areas with changes of this device that it does not have yet.
    missing: BTreeSet<AreaId>,
    last_signal_at: Option<Instant>,
}

impl WakeSignals {
    /// After a sync, or an attempt: `news` are the areas this device had
    /// changed before, `synced` those the other one has now. Only a finished
    /// exchange counts, not the mere connection.
    pub fn note_sync(
        &self,
        device_id: DeviceId,
        news: impl IntoIterator<Item = AreaId>,
        synced: &[AreaId],
    ) {
        let mut partners = self.partners();
        let missing = &mut partners.entry(device_id).or_default().missing;
        missing.extend(news);
        missing.retain(|area_id| !synced.contains(area_id));
    }

    /// The signals that are due for these phones. They count as sent for the
    /// pause, whatever becomes of them.
    pub fn take_due(&self, phones: &[DeviceId], now: Instant) -> DueSignals {
        let mut partners = self.partners();
        let mut due = DueSignals::default();
        for (device_id, partner) in &mut *partners {
            if partner.missing.is_empty() || !phones.contains(device_id) {
                continue;
            }
            let pause = partner.last_signal_at.map_or(Duration::ZERO, |last| {
                PAUSE_BETWEEN_SIGNALS.saturating_sub(now.saturating_duration_since(last))
            });
            if pause.is_zero() {
                partner.last_signal_at = Some(now);
                due.signals.push(DueSignal {
                    device_id: *device_id,
                    areas: partner.missing.clone(),
                });
            } else {
                due.next_in = Some(due.next_in.map_or(pause, |next| next.min(pause)));
            }
        }
        due
    }

    /// The push service has taken the signal: the phone will have a look.
    pub fn note_sent(&self, signal: &DueSignal) {
        if let Some(partner) = self.partners().get_mut(&signal.device_id) {
            partner
                .missing
                .retain(|area_id| !signal.areas.contains(area_id));
        }
    }

    fn partners(&self) -> MutexGuard<'_, BTreeMap<DeviceId, Partner>> {
        self.partners.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(number: u8) -> DeviceId {
        DeviceId::from_bytes([number; 16])
    }

    fn area(number: u8) -> AreaId {
        AreaId::from_bytes([number; 16])
    }

    fn seconds(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn devices(due: &DueSignals) -> Vec<DeviceId> {
        due.signals.iter().map(|signal| signal.device_id).collect()
    }

    #[test]
    fn only_who_lacks_something_is_woken() {
        let signals = WakeSignals::default();
        signals.note_sync(device(1), [area(1)], &[area(1)]);
        signals.note_sync(device(2), [area(1), area(2)], &[area(2)]);
        signals.note_sync(device(3), [], &[]);
        signals.note_sync(device(4), [area(1)], &[]);
        let phones = [device(1), device(2), device(3)];
        let due = signals.take_due(&phones, Instant::now());
        assert_eq!(devices(&due), [device(2)]);
        assert_eq!(due.next_in, None);
        signals.note_sync(device(4), [], &[area(1)]);
        let due = signals.take_due(&[device(4)], Instant::now());
        assert_eq!(due, DueSignals::default(), "it got everything later");
    }

    #[test]
    fn quick_changes_are_bundled() {
        let signals = WakeSignals::default();
        let start = Instant::now();
        let take = |after| signals.take_due(&[device(1), device(2)], start + seconds(after));
        signals.note_sync(device(1), [area(1)], &[]);
        let due = take(0);
        assert_eq!(devices(&due), [device(1)]);
        signals.note_sent(&due.signals[0]);
        assert_eq!(take(1), DueSignals::default(), "one change, one signal");

        signals.note_sync(device(1), [area(1)], &[]);
        signals.note_sync(device(1), [area(1)], &[]);
        assert_eq!(take(20).next_in, Some(seconds(40)));
        // Somebody else does not have to wait.
        signals.note_sync(device(2), [area(1)], &[]);
        let due = take(30);
        assert_eq!(devices(&due), [device(2)]);
        assert_eq!(due.next_in, Some(seconds(30)));
        signals.note_sync(device(2), [area(1)], &[]);
        assert_eq!(take(31).next_in, Some(seconds(29)), "the first of both");
        assert_eq!(devices(&take(60)), [device(1)]);
    }

    #[test]
    fn a_signal_that_was_not_taken_is_tried_again_after_the_pause() {
        let signals = WakeSignals::default();
        let start = Instant::now();
        signals.note_sync(device(1), [area(1)], &[]);
        assert_eq!(signals.take_due(&[device(1)], start).signals.len(), 1);
        let again = signals.take_due(&[device(1)], start + seconds(5));
        assert_eq!(again.signals, []);
        assert_eq!(again.next_in, Some(seconds(55)));
        let again = signals.take_due(&[device(1)], start + seconds(60));
        assert_eq!(again.signals.len(), 1);
    }

    #[test]
    fn what_changes_while_a_signal_is_sent_is_not_forgotten() {
        let signals = WakeSignals::default();
        let start = Instant::now();
        signals.note_sync(device(1), [area(1)], &[]);
        let due = signals.take_due(&[device(1)], start);
        signals.note_sync(device(1), [area(2)], &[]);
        signals.note_sent(&due.signals[0]);
        let next = signals.take_due(&[device(1)], start + seconds(60));
        assert_eq!(next.signals[0].areas, BTreeSet::from([area(2)]));
        let stranger = DueSignal {
            device_id: device(9),
            areas: BTreeSet::new(),
        };
        signals.note_sent(&stranger);
    }
}
