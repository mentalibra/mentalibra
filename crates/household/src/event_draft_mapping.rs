//! Turns what a page sends about an event into a draft, and back.

use mentalibra_core::{
    event::{BusyReason, EventRecurrence, EventRule},
    event_draft::{EventDraft, EventEntry, EventRhythmDraft, EventVisibility},
    household::MemberId,
};

use crate::dialog::{EventInput, EventRhythmInput};

/// Spaces around the texts are left out, and a place that is empty then. The
/// page hands back identifiers it was given. Anything else names nobody.
impl From<EventInput> for EventDraft {
    fn from(input: EventInput) -> Self {
        let person_ids = input.person_ids.iter();
        let place = input.place.map(|place| place.trim().to_owned());
        Self {
            title: input.title.trim().to_owned(),
            place: place.filter(|place| !place.is_empty()),
            time: input.time,
            rhythm: input
                .rhythm
                .map(|EventRhythmInput { rhythm, last_date }| EventRhythmDraft {
                    rhythm: rhythm.into(),
                    last_date,
                }),
            person_ids: person_ids.filter_map(|id| MemberId::parse(id)).collect(),
            visibility: input.visibility,
            busy_reason: if input.visibility == EventVisibility::BusyOnly {
                input.busy_reason
            } else {
                BusyReason::BusyOnly
            },
        }
    }
}

/// What the form begins with. The times are those where the event takes place.
impl From<&EventEntry> for EventInput {
    fn from(entry: &EventEntry) -> Self {
        let event = &entry.event;
        Self {
            title: event.title.clone(),
            place: event.place.clone(),
            time: event.time.clone(),
            rhythm: event.recurrence.as_ref().and_then(rhythm_in),
            person_ids: event.person_ids.iter().map(ToString::to_string).collect(),
            visibility: entry.visibility,
            busy_reason: event.busy_reason,
        }
    }
}

fn rhythm_in(EventRecurrence { rule, last_date }: &EventRecurrence) -> Option<EventRhythmInput> {
    match rule {
        EventRule::Rhythm(recurrence) => Some(EventRhythmInput {
            rhythm: recurrence.into(),
            last_date: *last_date,
        }),
        EventRule::Imported(_) => None,
    }
}
