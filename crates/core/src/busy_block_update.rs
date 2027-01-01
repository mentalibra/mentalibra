//! Changing a block after devices have met.

use crate::event::{BusyBlock, BusyTime};

/// Brings what the series leaves out by now into its block.
#[derive(Debug)]
pub(crate) struct BusyBlockUpdate;

impl BusyBlockUpdate {
    /// Only ever takes days away, and nothing else: this device may not know
    /// yet what another one of mine did.
    pub fn narrow(mut block: BusyBlock, wanted: &BusyTime) -> BusyBlock {
        if let (
            BusyTime::Recurring {
                recurrence,
                excluded_days,
                ..
            },
            BusyTime::Recurring {
                recurrence: wanted,
                excluded_days: wanted_days,
                ..
            },
        ) = (&mut block.time, wanted)
        {
            let dates = [recurrence.last_date, wanted.last_date];
            recurrence.last_date = dates.into_iter().flatten().min();
            excluded_days.extend(wanted_days);
        }
        block
    }
}
