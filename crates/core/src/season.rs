//! Seasons as reasons to think of something: plain data without behaviour.

use serde::Deserialize;

/// Names what something is due for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}

/// A season and how long before it something is to be thought of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct SeasonChoice {
    pub season: Season,
    pub months_before: u8,
}
