//! Rules for reminders.

use crate::{
    quiet_hours::QuietHours,
    reminder::{NotificationAccess, ReminderPreferences, ReminderProblem},
};

/// Half a day. So a reminder never comes before the day before.
const MAX_LEAD_MINUTES: u16 = 12 * 60;

/// Decides what may be set.
#[derive(Debug)]
pub struct ReminderRules;

impl ReminderRules {
    /// What is wrong with the preferences, if anything is.
    pub fn check(preferences: &ReminderPreferences) -> Result<(), ReminderProblem> {
        if preferences.event_lead_minutes > MAX_LEAD_MINUTES {
            return Err(ReminderProblem::LeadTimeOutOfRange);
        }
        let summary = preferences.morning_summary_at;
        if summary.is_some_and(|time| QuietHours::contain(preferences, time)) {
            return Err(ReminderProblem::MorningSummaryInQuietHours);
        }
        Ok(())
    }

    /// Whether anything can be shown at all, late or not.
    pub fn may_notify(access: NotificationAccess) -> bool {
        access != NotificationAccess::NotAllowed
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::time;

    use super::*;
    use crate::reminder::USUAL_PREFERENCES;

    #[test]
    fn the_defaults_are_valid() {
        let defaults = USUAL_PREFERENCES;
        assert_eq!(ReminderRules::check(&defaults), Ok(()));
        assert!(defaults.is_push_on);
        assert_eq!(defaults.morning_summary_at, Some(time(7, 0, 0, 0)));
    }

    #[test]
    fn the_morning_summary_is_not_in_the_quiet_hours() {
        let check = |summary| {
            ReminderRules::check(&ReminderPreferences {
                morning_summary_at: summary,
                ..USUAL_PREFERENCES
            })
        };
        let in_quiet_hours = Err(ReminderProblem::MorningSummaryInQuietHours);
        assert_eq!(check(Some(time(6, 59, 0, 0))), in_quiet_hours);
        assert_eq!(check(None), Ok(()));
    }

    #[test]
    fn half_a_day_is_the_longest_lead_time() {
        let check = |event_lead_minutes| {
            ReminderRules::check(&ReminderPreferences {
                event_lead_minutes,
                ..USUAL_PREFERENCES
            })
        };
        assert_eq!(check(0), Ok(()));
        assert_eq!(check(720), Ok(()));
        assert_eq!(check(721), Err(ReminderProblem::LeadTimeOutOfRange));
    }

    #[test]
    fn a_late_notification_is_better_than_none() {
        assert!(ReminderRules::may_notify(NotificationAccess::Allowed));
        assert!(ReminderRules::may_notify(NotificationAccess::Inexact));
        assert!(!ReminderRules::may_notify(NotificationAccess::NotAllowed));
    }
}
