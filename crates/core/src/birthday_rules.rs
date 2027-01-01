//! What a birthday has to be like.

use jiff::civil::Date;

use crate::{
    birthday::{BirthdayDraft, BirthdayProblem, YearlyDate},
    event_rules::MAX_TEXT_CHARS,
    local_time::LocalTime,
};

const FIRST_YEAR: i16 = 1900;
/// One in which every day exists.
const LEAP_YEAR: i16 = 2000;
const MAX_DAYS_BEFORE: u16 = 180;

/// Checks birthdays before they are added.
#[derive(Debug)]
pub struct BirthdayRules;

impl BirthdayRules {
    pub fn check(draft: &BirthdayDraft, local_time: &LocalTime) -> Result<(), BirthdayProblem> {
        if draft.name.is_empty() {
            return Err(BirthdayProblem::NameMissing);
        }
        let gift = draft.gift.as_ref();
        let titles = [Some(&draft.title), gift.map(|gift| &gift.title)];
        let is_too_long = |title: &String| title.chars().count() > MAX_TEXT_CHARS;
        if titles.into_iter().flatten().any(is_too_long) {
            return Err(BirthdayProblem::NameTooLong);
        }
        if !is_birthday(draft.birthday, local_time) {
            return Err(BirthdayProblem::NoSuchDate);
        }
        if gift.is_some_and(|gift| !(1..=MAX_DAYS_BEFORE).contains(&gift.days_before)) {
            return Err(BirthdayProblem::LeadOutOfRange);
        }
        Ok(())
    }
}

fn is_birthday(YearlyDate { day, month, year }: YearlyDate, local_time: &LocalTime) -> bool {
    let date = Date::new(year.unwrap_or(LEAP_YEAR), month, day);
    date.is_ok_and(|date| date.year() >= FIRST_YEAR && date <= local_time.today)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::birthday_factory::test_data::*;

    fn check(draft: &BirthdayDraft) -> Result<(), BirthdayProblem> {
        BirthdayRules::check(draft, &on(TODAY))
    }

    #[test]
    fn a_name_and_a_day_are_enough() {
        assert_eq!(check(&draft(1, 3, None)), Ok(()));
        let without_gift = BirthdayDraft {
            gift: None,
            ..draft(1, 3, Some(2019))
        };
        assert_eq!(check(&without_gift), Ok(()));
    }

    #[test]
    fn a_name_is_needed_and_not_too_long() {
        let base = || draft(1, 3, None);
        let nobody = BirthdayDraft {
            name: String::new(),
            ..base()
        };
        assert_eq!(check(&nobody), Err(BirthdayProblem::NameMissing));
        for (chars, expected) in [(200, Ok(())), (201, Err(BirthdayProblem::NameTooLong))] {
            let long = "ö".repeat(chars);
            let titled = BirthdayDraft {
                title: long.clone(),
                ..base()
            };
            assert_eq!(check(&titled), expected);
            let mut with_gift = base();
            with_gift.gift.as_mut().unwrap().title = long;
            assert_eq!(check(&with_gift), expected);
        }
    }

    #[test]
    fn the_day_exists_and_is_not_in_the_future() {
        for (day, month, year) in [
            (29, 2, None),
            (31, 12, None),
            (29, 2, Some(2024)),
            (1, 1, Some(1900)),
            (TODAY.day(), TODAY.month(), Some(TODAY.year())),
        ] {
            assert_eq!(check(&draft(day, month, year)), Ok(()));
        }
        let tomorrow = TODAY.tomorrow().unwrap();
        for (day, month, year) in [
            (30, 2, None),
            (29, 2, Some(2023)),
            (0, 1, None),
            (1, 13, None),
            (31, 12, Some(1899)),
            (tomorrow.day(), tomorrow.month(), Some(tomorrow.year())),
        ] {
            let outcome = check(&draft(day, month, year));
            assert_eq!(outcome, Err(BirthdayProblem::NoSuchDate));
        }
    }

    #[test]
    fn a_gift_needs_between_one_and_180_days() {
        for (days_before, expected) in [
            (0, Err(BirthdayProblem::LeadOutOfRange)),
            (1, Ok(())),
            (180, Ok(())),
            (181, Err(BirthdayProblem::LeadOutOfRange)),
        ] {
            let mut draft = draft(1, 3, None);
            draft.gift.as_mut().unwrap().days_before = days_before;
            assert_eq!(check(&draft), expected);
        }
    }
}
