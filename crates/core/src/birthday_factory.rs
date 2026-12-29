//! Creating birthdays for the calendar.

use jiff::civil::Date;

use crate::{
    birthday::{Birthday, BirthdayDraft, BirthdaySource, YearlyDate},
    event_identifiers::EventIdentifiers,
    household::EventId,
    local_time::LocalTime,
};

/// Creates a birthday from a checked draft.
#[derive(Debug)]
pub struct BirthdayFactory;

impl BirthdayFactory {
    /// Somebody the household knows has the same birthday on every device.
    /// `drawn` is for everybody else: two of them may share a name.
    pub fn create(draft: BirthdayDraft, drawn: EventId, local_time: &LocalTime) -> Birthday {
        let BirthdayDraft {
            person_id,
            birthday,
            title,
            gift,
            name: _,
        } = draft;
        Birthday {
            event_id: person_id.map_or(drawn, EventIdentifiers::from_person),
            person_id,
            source: BirthdaySource {
                title,
                first_day: find_first_day(birthday, local_time.today),
                gift,
                added_on: local_time.today,
            },
            created_at: local_time.now,
        }
    }
}

/// Without a year it is in the last leap year. Otherwise February 29 could
/// not come back. The next year without one, 2100, is far enough away.
fn find_first_day(YearlyDate { day, month, year }: YearlyDate, today: Date) -> Date {
    let last_leap_year = today.year() - today.year().rem_euclid(4);
    let year = year.unwrap_or(last_leap_year);
    // A checked draft has no other day.
    Date::new(year, month, day).unwrap_or(today)
}

#[cfg(test)]
pub(crate) mod test_data {
    use jiff::civil::{Date, date};

    use crate::{
        birthday::{BirthdayDraft, GiftPlan, YearlyDate},
        household::Timestamp,
        local_time::LocalTime,
    };

    pub const TODAY: Date = date(2026, 12, 29);

    pub fn on(today: Date) -> LocalTime {
        LocalTime {
            now: Timestamp { unix_millis: 7 },
            today,
            time_zone: "Europe/Berlin".into(),
        }
    }

    pub fn draft(day: i8, month: i8, year: Option<i16>) -> BirthdayDraft {
        BirthdayDraft {
            person_id: None,
            name: "Mia".into(),
            birthday: YearlyDate { day, month, year },
            title: "Birthday of Mia".into(),
            gift: Some(GiftPlan {
                title: "Gift for Mia".into(),
                days_before: 14,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::{test_data::*, *};
    use crate::household::MemberId;

    const DRAWN: EventId = EventId::from_bytes([9; 16]);

    fn create(draft: BirthdayDraft, today: Date) -> Birthday {
        BirthdayFactory::create(draft, DRAWN, &on(today))
    }

    #[test]
    fn it_begins_on_the_day_of_birth() {
        let expected = Birthday {
            event_id: DRAWN,
            person_id: None,
            source: BirthdaySource {
                title: "Birthday of Mia".into(),
                first_day: date(2019, 3, 1),
                gift: draft(1, 3, None).gift,
                added_on: TODAY,
            },
            created_at: on(TODAY).now,
        };
        assert_eq!(create(draft(1, 3, Some(2019)), TODAY), expected);
    }

    #[test]
    fn without_a_year_it_begins_in_a_leap_year() {
        for (today, year) in [
            (TODAY, 2024),
            (date(2028, 1, 1), 2028),
            (date(2027, 12, 31), 2024),
        ] {
            for (day, month) in [(29, 2), (31, 12)] {
                let birthday = create(draft(day, month, None), today);
                assert_eq!(birthday.source.first_day, date(year, month, day));
            }
        }
    }

    #[test]
    fn only_somebody_known_is_the_same_on_every_device() {
        let of = |number| BirthdayDraft {
            person_id: Some(MemberId::from_bytes([number; 16])),
            ..draft(1, 3, None)
        };
        let create = |draft, drawn| {
            let drawn = EventId::from_bytes([drawn; 16]);
            BirthdayFactory::create(draft, drawn, &on(TODAY)).event_id
        };
        assert_eq!(create(of(1), 8), create(of(1), 9));
        assert_ne!(create(of(1), 8), create(of(2), 8));
        assert_ne!(create(draft(1, 3, None), 8), create(draft(1, 3, None), 9));
    }
}
