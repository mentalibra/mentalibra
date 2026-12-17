//! The brake on guessing the app PIN.

use mentalibra_core::household::Timestamp;
use mentalibra_store::keys::PinAttemptRecord;

/// Failed attempts that are free. The next one starts a wait.
pub const FREE_ATTEMPTS: u32 = 4;

/// How long to wait after each failed attempt beyond the free ones.
pub const WAIT_MILLIS: i64 = 30_000;

/// No attempt is allowed for this many more seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaitSeconds(pub u32);

/// Counts failed PIN attempts. Never deletes anything: a child playing with
/// the phone must not destroy the household.
#[derive(Debug)]
pub struct PinAttempts;

impl PinAttempts {
    /// Whether an attempt is allowed at `now`.
    pub fn check_attempts(record: &PinAttemptRecord, now: Timestamp) -> Result<(), WaitSeconds> {
        let Some(until) = record.wait_until else {
            return Ok(());
        };
        // A clock set back must not lock anyone out for longer.
        let remaining = (until.unix_millis - now.unix_millis).min(WAIT_MILLIS);
        if remaining <= 0 {
            return Ok(());
        }
        let seconds = (remaining + 999) / 1000;
        Err(WaitSeconds(
            u32::try_from(seconds).expect("at most 30 seconds"),
        ))
    }

    /// The record after one more failed attempt at `now`.
    pub fn note_failed_attempt(record: PinAttemptRecord, now: Timestamp) -> PinAttemptRecord {
        let failed = record.failed.saturating_add(1);
        let wait_until = (failed > FREE_ATTEMPTS).then_some(Timestamp {
            unix_millis: now.unix_millis + WAIT_MILLIS,
        });
        PinAttemptRecord { failed, wait_until }
    }

    /// The record after the right PIN.
    pub fn forget_attempts() -> PinAttemptRecord {
        PinAttemptRecord::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Timestamp = Timestamp {
        unix_millis: 1_800_000_000_000,
    };

    fn at(millis: i64) -> Timestamp {
        Timestamp {
            unix_millis: START.unix_millis + millis,
        }
    }

    fn after_failures(count: u32) -> PinAttemptRecord {
        (0..count).fold(PinAttemptRecord::default(), |record, _| {
            PinAttempts::note_failed_attempt(record, START)
        })
    }

    #[test]
    fn four_failed_attempts_are_free() {
        let record = after_failures(4);
        assert_eq!(record.failed, 4);
        assert_eq!(PinAttempts::check_attempts(&record, START), Ok(()));
    }

    #[test]
    fn fifth_and_every_later_failure_means_30_seconds() {
        for failures in [5, 6, 20] {
            let record = after_failures(failures);
            assert_eq!(
                PinAttempts::check_attempts(&record, START),
                Err(WaitSeconds(30)),
                "{failures}"
            );
            assert_eq!(
                PinAttempts::check_attempts(&record, at(WAIT_MILLIS)),
                Ok(())
            );
        }
    }

    #[test]
    fn remaining_seconds_are_rounded_up() {
        let record = after_failures(5);
        assert_eq!(
            PinAttempts::check_attempts(&record, at(1)),
            Err(WaitSeconds(30))
        );
        assert_eq!(
            PinAttempts::check_attempts(&record, at(29_000)),
            Err(WaitSeconds(1))
        );
        assert_eq!(
            PinAttempts::check_attempts(&record, at(29_999)),
            Err(WaitSeconds(1))
        );
    }

    #[test]
    fn clock_set_back_never_means_more_than_30_seconds() {
        let record = after_failures(5);
        assert_eq!(
            PinAttempts::check_attempts(&record, at(-3_600_000)),
            Err(WaitSeconds(30))
        );
    }

    #[test]
    fn right_pin_starts_counting_again() {
        let record = PinAttempts::forget_attempts();
        assert_eq!(record, PinAttemptRecord::default());
        let record = (0..4).fold(record, |r, _| PinAttempts::note_failed_attempt(r, START));
        assert_eq!(PinAttempts::check_attempts(&record, START), Ok(()));
    }

    #[test]
    fn counter_does_not_overflow() {
        let record = PinAttemptRecord {
            failed: u32::MAX,
            wait_until: None,
        };
        assert_eq!(
            PinAttempts::note_failed_attempt(record, START).failed,
            u32::MAX
        );
    }
}
