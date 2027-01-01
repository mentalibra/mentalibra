//! The stored form of when a task is due.

use std::{collections::BTreeMap, num::NonZeroU16};

use jiff::civil::Weekday;

use crate::{
    area_schema as schema,
    task::{DueTime, Recurrence, Rhythm, TaskDue},
};

/// Writes a due date as fields that make sense only together.
#[derive(Debug)]
pub(crate) struct TaskDueCodec;

impl TaskDueCodec {
    pub fn encode(due: &TaskDue) -> Vec<(&'static str, String)> {
        let mut fields = vec![
            (schema::NUMBER, due.number.to_string()),
            (schema::DATE, due.date.to_string()),
            (schema::RHYTHM_DATE, due.rhythm_date.to_string()),
        ];
        if let Some(DueTime { time, time_zone }) = &due.time {
            fields.push((schema::TIME, time.to_string()));
            fields.push((schema::TIME_ZONE, time_zone.clone()));
        }
        if let Some(recurrence) = &due.recurrence {
            let (rhythm, weekdays) = encode_rhythm(&recurrence.rhythm);
            fields.push((schema::START, recurrence.start.to_string()));
            fields.push((schema::EVERY, recurrence.every.to_string()));
            fields.push((schema::RHYTHM, rhythm.to_owned()));
            fields.extend(weekdays.map(|weekdays| (schema::WEEKDAYS, weekdays)));
        }
        if due.lead_days > 0 {
            fields.push((schema::LEAD_DAYS, due.lead_days.to_string()));
        }
        fields
    }

    /// `None` if anything in it is broken or unknown: half a due date would be a
    /// wrong one.
    pub fn decode(fields: &BTreeMap<String, String>) -> Option<TaskDue> {
        let field = |key: &str| fields.get(key).cloned();
        let has = |key: &str| fields.contains_key(key);
        let time = if has(schema::TIME) {
            Some(DueTime {
                time: field(schema::TIME)?.parse().ok()?,
                time_zone: field(schema::TIME_ZONE)?,
            })
        } else {
            None
        };
        let recurrence = if has(schema::RHYTHM) {
            Some(Recurrence {
                start: field(schema::START)?.parse().ok()?,
                every: field(schema::EVERY)?.parse::<NonZeroU16>().ok()?,
                rhythm: decode_rhythm(&field(schema::RHYTHM)?, field(schema::WEEKDAYS))?,
            })
        } else {
            None
        };
        let due = TaskDue {
            number: field(schema::NUMBER)?
                .parse()
                .ok()
                .filter(|&number| number > 0)?,
            date: field(schema::DATE)?.parse().ok()?,
            rhythm_date: field(schema::RHYTHM_DATE)?.parse().ok()?,
            time,
            recurrence,
            lead_days: match field(schema::LEAD_DAYS) {
                Some(days) => days.parse().ok()?,
                None => 0,
            },
        };
        // Whatever this app would not write itself comes from a newer one.
        (Self::encode(&due).len() == fields.len()).then_some(due)
    }
}

/// The weekdays as numbers in a row, 1 for Monday.
fn encode_rhythm(rhythm: &Rhythm) -> (&'static str, Option<String>) {
    match rhythm {
        Rhythm::Days => ("days", None),
        Rhythm::Weeks { weekdays } => {
            let numbers = weekdays.iter().map(|day| day.to_monday_one_offset());
            ("weeks", Some(numbers.map(|day| day.to_string()).collect()))
        }
        Rhythm::Months => ("months", None),
        Rhythm::Years => ("years", None),
    }
}

fn decode_rhythm(name: &str, weekdays: Option<String>) -> Option<Rhythm> {
    match name {
        "days" => Some(Rhythm::Days),
        "weeks" => {
            let weekdays: Option<Vec<_>> = weekdays?
                .chars()
                .map(|day| {
                    let number = i8::try_from(day.to_digit(10)?).ok()?;
                    Weekday::from_monday_one_offset(number).ok()
                })
                .collect();
            let weekdays = weekdays.filter(|weekdays| !weekdays.is_empty())?;
            Some(Rhythm::Weeks { weekdays })
        }
        "months" => Some(Rhythm::Months),
        "years" => Some(Rhythm::Years),
        _ => None,
    }
}
