//! The stored form of a value that somebody typed.

use automerge::ScalarValue;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::event_time_codec::{from_json, to_json};

/// A newer app also notes here what the value was based on.
#[derive(Serialize, Deserialize)]
struct EditedValue<T> {
    value: T,
}

pub(crate) fn edit(value: &impl Serialize) -> ScalarValue {
    to_json(&EditedValue { value }).into()
}

pub(crate) fn edited_in<T: DeserializeOwned>(text: &str) -> Option<T> {
    let EditedValue { value } = from_json(text)?;
    Some(value)
}
