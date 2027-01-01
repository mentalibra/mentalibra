//! What this device has already reminded of.

use std::collections::{HashMap, HashSet};

use crate::{
    household::Timestamp,
    planned_reminders::PlannedReminder,
    reminder::{DeviceReminders, HeldReminder, OpenOffer, ReminderKey, ReminderSubject, SeenOffer},
};

const HOUR: i64 = 60 * 60_000;

/// An entry may arrive from another device after its time, although this one
/// has reminded of something else since. It still counts for this long.
const LATEST_ARRIVAL: i64 = HOUR;

/// What was not shown may be allowed again soon. It stays due for a day.
const LONGEST_REFUSAL: i64 = 24 * HOUR;

/// Quiet hours move a reminder by up to a day, and somebody may set back the
/// clock by another one.
const LONGEST_MEMORY: i64 = 72 * HOUR;

/// Tells what is new from what was shown.
#[derive(Debug)]
pub struct ReminderHistory;

impl ReminderHistory {
    /// For a device that knows nothing yet. Nothing before `now` counts as
    /// missed: it would come as a surprise.
    pub const fn begin(now: Timestamp) -> DeviceReminders {
        DeviceReminders {
            is_silent: false,
            starts_at: now,
            last_check_at: now,
            shown: Vec::new(),
            held: Vec::new(),
            private_times: Vec::new(),
            seen_offers: Vec::new(),
        }
    }

    /// Remembers when each offer was there for the first time, and forgets
    /// those that are gone.
    pub fn see_offers(
        device: DeviceReminders,
        offers: &[OpenOffer],
        now: Timestamp,
    ) -> DeviceReminders {
        let find = |offer_id| {
            let mut seen = device.seen_offers.iter();
            seen.find(|seen| seen.offer_id == offer_id).copied()
        };
        let seen_offers = offers.iter().map(|offer| {
            let offer_id = offer.offer_id.to_bytes();
            find(offer_id).unwrap_or(SeenOffer {
                offer_id,
                seen_at: now,
                is_shown: false,
                is_shown_again: false,
            })
        });
        DeviceReminders {
            seen_offers: seen_offers.collect(),
            ..device
        }
    }

    /// After somebody has chosen other reminders, also nothing before `now`
    /// counts as missed.
    pub fn restart(mut device: DeviceReminders, now: Timestamp) -> DeviceReminders {
        device.starts_at = now;
        device.last_check_at = now;
        device
    }

    /// If the clock was set back since, reminders would stay out until then.
    pub fn adjust(mut device: DeviceReminders, now: Timestamp) -> DeviceReminders {
        device.starts_at = device.starts_at.min(now);
        device.last_check_at = device.last_check_at.min(now);
        for seen in &mut device.seen_offers {
            seen.seen_at = seen.seen_at.min(now);
        }
        device
    }

    /// Remembers that everything there was has been shown.
    pub fn add(device: DeviceReminders, shown: &[ReminderKey], now: Timestamp) -> DeviceReminders {
        remember(device, shown, now)
    }

    /// Remembers what was shown while the phone refused the rest.
    pub fn add_some(
        device: DeviceReminders,
        shown: &[ReminderKey],
        now: Timestamp,
    ) -> DeviceReminders {
        let last_check_at = device.last_check_at.max(before(now, LONGEST_REFUSAL));
        remember(device, shown, last_check_at)
    }

    /// Remembers what waits, before anything else is shown: after that, what
    /// was planned for a time before does not count as new any more.
    pub fn hold(device: DeviceReminders, held: Vec<HeldReminder>) -> DeviceReminders {
        DeviceReminders { held, ..device }
    }

    /// Leaves out what was shown. Private entries at the same time cannot be
    /// told apart, so they are counted.
    pub(crate) fn list_new(
        device: &DeviceReminders,
        planned: Vec<PlannedReminder>,
    ) -> Vec<PlannedReminder> {
        let start = before(device.last_check_at, LATEST_ARRIVAL).max(device.starts_at);
        // What waits counts from when it was to come, not from when it was
        // planned for: that may be days ago.
        let held_start = before(device.last_check_at, LATEST_ARRIVAL);
        let held = device.held.iter().filter(|held| held.until > held_start);
        let held: HashSet<ReminderKey> = held.map(|held| held.key).collect();
        let mut shown: HashMap<ReminderKey, usize> = HashMap::new();
        for key in &device.shown {
            *shown.entry(*key).or_default() += 1;
        }
        let mut is_new_entry = |planned: &PlannedReminder| match shown.get_mut(&planned.key) {
            Some(count) if *count > 0 => {
                *count -= 1;
                false
            }
            _ => planned.at > start || held.contains(&planned.key),
        };
        let is_new = |planned: &PlannedReminder| match planned.key.subject {
            ReminderSubject::Offer(offer_id) => is_new_offer(device, offer_id),
            ReminderSubject::Unanswered(offer_id) => {
                planned.at >= device.starts_at && !was_shown_again(device, offer_id)
            }
            _ => is_new_entry(planned),
        };
        planned.into_iter().filter(is_new).collect()
    }

    /// Whether the morning summary with this key, planned for `at`, was not
    /// shown yet.
    pub(crate) fn is_new_summary(
        device: &DeviceReminders,
        key: &ReminderKey,
        at: Timestamp,
    ) -> bool {
        at > device.starts_at && !device.shown.contains(key)
    }
}

/// Each comes once, however long it took to get here. What was there before
/// somebody chose other reminders is no news.
fn is_new_offer(device: &DeviceReminders, offer_id: [u8; 16]) -> bool {
    let mut seen = device.seen_offers.iter();
    seen.any(|seen| seen.offer_id == offer_id && !seen.is_shown && seen.seen_at >= device.starts_at)
}

fn was_shown_again(device: &DeviceReminders, offer_id: [u8; 16]) -> bool {
    let mut seen = device.seen_offers.iter();
    seen.any(|seen| seen.offer_id == offer_id && seen.is_shown_again)
}

fn remember(
    mut device: DeviceReminders,
    shown: &[ReminderKey],
    last_check_at: Timestamp,
) -> DeviceReminders {
    device.last_check_at = last_check_at;
    for seen in &mut device.seen_offers {
        let has = |subject| shown.iter().any(|key| key.subject == subject);
        seen.is_shown |= has(ReminderSubject::Offer(seen.offer_id));
        seen.is_shown_again |= has(ReminderSubject::Unanswered(seen.offer_id));
    }
    let is_offer = |key: &&ReminderKey| {
        matches!(
            key.subject,
            ReminderSubject::Offer(_) | ReminderSubject::Unanswered(_)
        )
    };
    device
        .shown
        .extend(shown.iter().filter(|key| !is_offer(key)));
    let forgotten = before(last_check_at, LONGEST_MEMORY);
    device.shown.retain(|key| key.begins > forgotten);
    device
}

fn before(at: Timestamp, millis: i64) -> Timestamp {
    Timestamp {
        unix_millis: at.unix_millis.saturating_sub(millis),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        household::OfferId,
        reminder::{ReminderItemKind, ReminderSubject},
    };

    const fn at(hours: i64) -> Timestamp {
        Timestamp {
            unix_millis: hours * HOUR,
        }
    }

    const fn key(hours: i64, subject: ReminderSubject) -> ReminderKey {
        ReminderKey {
            begins: at(hours),
            subject,
        }
    }

    const fn private(hours: i64) -> ReminderKey {
        key(hours, ReminderSubject::PrivateTask)
    }

    fn list_new(device: &DeviceReminders, keys: &[ReminderKey]) -> Vec<ReminderKey> {
        let planned = keys.iter().map(|key| PlannedReminder {
            key: *key,
            at: key.begins,
            kind: ReminderItemKind::Task,
            title: None,
            ends: None,
            held_since: None,
        });
        let new = ReminderHistory::list_new(device, planned.collect());
        new.into_iter().map(|planned| planned.key).collect()
    }

    #[test]
    fn nothing_before_the_start_was_missed() {
        let keys = [private(9), private(10), private(11)];
        let device = ReminderHistory::begin(at(10));
        assert_eq!(list_new(&device, &keys), [private(11)]);
        let mut device = ReminderHistory::begin(at(1));
        device.is_silent = true;
        let device = ReminderHistory::restart(device, at(10));
        assert_eq!(list_new(&device, &keys), [private(11)]);
        assert_eq!((device.last_check_at, device.is_silent), (at(10), true));
    }

    #[test]
    fn what_is_held_counts_however_long_ago_it_was() {
        let device = ReminderHistory::begin(at(30));
        let held = [(1, 31), (2, 30), (3, 29)].map(|(begins, until)| HeldReminder {
            key: private(begins),
            since: None,
            until: at(until),
        });
        let device = ReminderHistory::hold(device, held.to_vec());
        let keys = [private(1), private(2), private(3), private(4)];
        assert_eq!(list_new(&device, &keys), [private(1), private(2)]);
        // It was shown.
        let device = ReminderHistory::add(device, &[private(1)], at(30));
        assert_eq!(list_new(&device, &keys), [private(2)]);
    }

    fn offer(id: u8) -> OpenOffer {
        OpenOffer {
            offer_id: OfferId::from_bytes([id; 16]),
            task_id: None,
            title: "Shoes".into(),
            is_request: false,
            is_urgent: true,
            due: None,
            follow_up_days: 3,
        }
    }

    const fn question(id: u8) -> ReminderKey {
        key(0, ReminderSubject::Offer([id; 16]))
    }

    #[test]
    fn a_question_counts_from_when_it_got_here() {
        let device = ReminderHistory::begin(at(10));
        let device = ReminderHistory::see_offers(device, &[offer(1)], at(10));
        // Something else was shown since.
        let device = ReminderHistory::add(device, &[private(20)], at(20));
        let device = ReminderHistory::see_offers(device, &[offer(1), offer(2)], at(30));
        let seen: Vec<_> = device.seen_offers.iter().map(|seen| seen.seen_at).collect();
        assert_eq!(seen, [at(10), at(30)]);
        let keys = [question(1), question(2), question(3)];
        assert_eq!(list_new(&device, &keys), [question(1), question(2)]);

        let device = ReminderHistory::add(device, &[question(1), private(30)], at(30));
        assert_eq!(list_new(&device, &keys), [question(2)]);
        assert_eq!(device.shown, [private(20), private(30)]);
        // However long it takes: it is not shown again while it is there.
        let device = ReminderHistory::add(device, &[], at(500));
        let device = ReminderHistory::see_offers(device, &[offer(1)], at(500));
        assert_eq!(list_new(&device, &keys), []);
        assert_eq!(device.seen_offers.len(), 1);
    }

    #[test]
    fn an_unanswered_question_is_named_once_more_and_no_more() {
        let again = |hours| key(hours, ReminderSubject::Unanswered([1; 16]));
        let device = ReminderHistory::begin(at(10));
        let device = ReminderHistory::see_offers(device, &[offer(1)], at(10));
        assert_eq!(list_new(&device, &[again(20)]), [again(20)]);
        assert_eq!(list_new(&device, &[again(10)]), [again(10)]);
        assert_eq!(list_new(&device, &[again(9)]), [], "before the start");
        // The first time it was named does not count.
        let device = ReminderHistory::add(device, &[question(1)], at(20));
        let other = key(20, ReminderSubject::Unanswered([2; 16]));
        let device = ReminderHistory::add(device, &[other], at(20));
        assert_eq!(list_new(&device, &[again(15)]), [again(15)]);
        let device = ReminderHistory::add(device, &[again(15)], at(20));
        assert_eq!(device.shown, []);
        // Also if the date of the task has changed.
        let device = ReminderHistory::see_offers(device, &[offer(1)], at(30));
        assert_eq!(list_new(&device, &[again(40)]), []);
    }

    #[test]
    fn a_question_from_before_other_reminders_were_chosen_is_no_news() {
        let device = ReminderHistory::begin(at(10));
        let device = ReminderHistory::see_offers(device, &[offer(1)], at(11));
        let device = ReminderHistory::restart(device, at(12));
        assert_eq!(list_new(&device, &[question(1)]), []);
    }

    #[test]
    fn a_clock_that_was_set_back_does_not_hide_a_question() {
        let device = ReminderHistory::begin(at(100));
        let device = ReminderHistory::see_offers(device, &[offer(1)], at(100));
        let device = ReminderHistory::adjust(device, at(50));
        assert_eq!(device.seen_offers[0].seen_at, at(50));
        assert_eq!(list_new(&device, &[question(1)]), [question(1)]);
        let later = ReminderHistory::adjust(device, at(70));
        assert_eq!(later.seen_offers[0].seen_at, at(50));
    }

    #[test]
    fn a_summary_comes_once() {
        let summary = |hours| key(hours, ReminderSubject::MorningSummary);
        let is_new = |device: &DeviceReminders, hours| {
            ReminderHistory::is_new_summary(device, &summary(0), at(hours))
        };
        let device = ReminderHistory::begin(at(10));
        assert!(!is_new(&device, 10));
        assert!(is_new(&device, 11));
        let device = ReminderHistory::add(device, &[summary(24), private(0)], at(13));
        assert!(is_new(&device, 11));
        // Also if it is to come at another time now.
        let device = ReminderHistory::add(device, &[summary(0)], at(13));
        assert!(!is_new(&device, 11));
        assert!(!is_new(&device, 14));
    }

    #[test]
    fn what_arrives_late_counts_for_an_hour() {
        let [shown, other] = [[1; 16], [2; 16]].map(|id| key(10, ReminderSubject::Entry(id)));
        let device = ReminderHistory::begin(at(1));
        let mut device = ReminderHistory::add(device, &[shown], at(10));
        device.last_check_at.unix_millis += HOUR - 1;
        assert_eq!(list_new(&device, &[shown, other]), [other]);
        device.last_check_at.unix_millis += 1;
        assert_eq!(list_new(&device, &[shown, other]), []);
    }

    #[test]
    fn what_was_refused_stays_due_for_a_day() {
        let device = ReminderHistory::begin(at(1));
        let device = ReminderHistory::add_some(device, &[private(11)], at(20));
        assert_eq!(device.last_check_at, at(1));
        assert_eq!(
            list_new(&device, &[private(10), private(11)]),
            [private(10)]
        );
        let device = ReminderHistory::add_some(device, &[], at(34));
        assert_eq!(device.last_check_at, at(10));
        assert_eq!(list_new(&device, &[private(10)]), [private(10)]);
        let device = ReminderHistory::add_some(device, &[], at(35));
        assert_eq!(list_new(&device, &[private(10)]), []);
    }

    #[test]
    fn one_more_private_entry_at_the_same_time_is_new() {
        let device = ReminderHistory::begin(at(1));
        let device = ReminderHistory::add(device, &[private(10); 2], at(10));
        assert_eq!(list_new(&device, &[private(10); 2]), []);
        assert_eq!(list_new(&device, &[private(10); 3]), [private(10)]);
    }

    #[test]
    fn a_clock_that_is_set_back_repeats_nothing() {
        let device = ReminderHistory::begin(at(1));
        let device = ReminderHistory::add(device, &[private(30)], at(30));
        let device = ReminderHistory::add(device, &[private(53)], at(53));
        let device = ReminderHistory::add(device, &[private(54)], at(101));
        assert_eq!(device.shown, [private(30), private(53), private(54)]);
        let device = ReminderHistory::add(device, &[], at(102));
        assert_eq!(device.shown, [private(53), private(54)]);
        let device = ReminderHistory::adjust(device, at(40));
        assert_eq!((device.starts_at, device.last_check_at), (at(1), at(40)));
        let keys = [private(45), private(53), private(54)];
        assert_eq!(list_new(&device, &keys), [private(45)]);
        let device = ReminderHistory::adjust(device, at(0));
        assert_eq!((device.starts_at, device.last_check_at), (at(0), at(0)));
    }
}
