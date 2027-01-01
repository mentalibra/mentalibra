//! How long somebody may think about an offer.

use crate::{
    follow_ups::USUAL_TIME, household::Timestamp, planned_reminders::to_timestamp,
    task_occurrence::LocalDue,
};

const DAY: i64 = 24 * 60 * 60_000;

/// Tells when no answer has come for long enough to say so.
#[derive(Debug)]
pub struct OfferWait;

impl OfferWait {
    /// After so many days, or halfway to when it is due if that is sooner.
    pub fn find_end(
        asked_at: Timestamp,
        due: Option<LocalDue>,
        days: u16,
        time_zone: &str,
    ) -> Timestamp {
        let due = due.and_then(|due| {
            let time = due.time.unwrap_or(USUAL_TIME);
            to_timestamp(due.date, time, time_zone)
        });
        let left = due.map(|due| due.unix_millis.saturating_sub(asked_at.unix_millis));
        let half = left.filter(|left| *left > 0).map(|left| left / 2);
        let longest = i64::from(days) * DAY;
        let wait = half.map_or(longest, |half| half.min(longest));
        Timestamp {
            unix_millis: asked_at.unix_millis.saturating_add(wait),
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::reminder::test_data::{TODAY, ZONE, clock, moment};

    #[test]
    fn it_ends_after_some_days_or_halfway_to_the_date() {
        let asked_at = moment(TODAY, 9, 0);
        let find = |due| OfferWait::find_end(asked_at, due, 3, ZONE);
        let due = |day, time| {
            Some(LocalDue {
                date: date(2027, 1, day),
                time,
            })
        };
        let longest = moment(date(2027, 1, 8), 9, 0);
        assert_eq!(find(None), longest);
        assert_eq!(find(due(30, None)), longest);
        assert_eq!(find(due(5, None)), moment(TODAY, 13, 0));
        assert_eq!(find(due(5, Some(clock(11, 0)))), moment(TODAY, 10, 0));
        // It was due already.
        assert_eq!(find(due(5, Some(clock(9, 0)))), longest);
        assert_eq!(find(due(4, None)), longest);
    }
}
