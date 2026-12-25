//! Rules for cared-for persons.

use jiff::tz::TimeZone;

use crate::{
    household::Timestamp,
    person::{CaredForPersonDraft, PersonProblem},
};

/// Decides what may be saved about a cared-for person.
#[derive(Debug)]
pub struct PersonRules;

impl PersonRules {
    /// The draft without surrounding spaces, or what is wrong with it.
    ///
    /// Somewhere it is already tomorrow, so that day still counts as today.
    pub fn check(
        draft: &CaredForPersonDraft,
        now: Timestamp,
    ) -> Result<CaredForPersonDraft, PersonProblem> {
        let name = draft.name.trim();
        if name.is_empty() {
            return Err(PersonProblem::NameMissing);
        }
        let tomorrow = jiff::Timestamp::from_millisecond(now.unix_millis)
            .ok()
            .and_then(|now| TimeZone::UTC.to_datetime(now).date().tomorrow().ok());
        if draft.birth_date.is_some() && tomorrow.is_some() && draft.birth_date > tomorrow {
            return Err(PersonProblem::BirthDateInFuture);
        }
        Ok(CaredForPersonDraft {
            name: name.to_owned(),
            birth_date: draft.birth_date,
        })
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::{Date, date};

    use super::*;

    /// 2026-12-25 23:00 UTC.
    const NOW: Timestamp = Timestamp {
        unix_millis: 1_798_239_600_000,
    };

    fn draft(name: &str, birth_date: Option<Date>) -> CaredForPersonDraft {
        let name = name.into();
        CaredForPersonDraft { name, birth_date }
    }

    #[test]
    fn a_name_is_enough_and_loses_the_spaces_around_it() {
        assert_eq!(
            PersonRules::check(&draft("  Mia Sample ", None), NOW),
            Ok(draft("Mia Sample", None))
        );
    }

    #[test]
    fn a_person_needs_a_name() {
        for name in ["", " \t"] {
            assert_eq!(
                PersonRules::check(&draft(name, None), NOW),
                Err(PersonProblem::NameMissing)
            );
        }
    }

    #[test]
    fn a_birth_date_is_not_in_the_future_anywhere() {
        let check = |day| PersonRules::check(&draft("Mia", Some(day)), NOW);
        for day in [
            date(2019, 5, 4),
            date(2026, 12, 25),
            // In Auckland it is the 26th already.
            date(2026, 12, 26),
        ] {
            assert_eq!(check(day), Ok(draft("Mia", Some(day))));
        }
        for day in [date(2026, 12, 27), date(2027, 1, 1)] {
            assert_eq!(check(day), Err(PersonProblem::BirthDateInFuture));
        }
    }

    #[test]
    fn a_clock_beyond_the_calendar_rejects_no_date() {
        let draft = draft("Mia", Some(date(2019, 5, 4)));
        for unix_millis in [i64::MIN, i64::MAX] {
            let now = Timestamp { unix_millis };
            assert_eq!(PersonRules::check(&draft, now), Ok(draft.clone()));
        }
    }
}
