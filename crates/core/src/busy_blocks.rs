//! Choosing among busy blocks.

use std::collections::BTreeSet;

use crate::{event::BusyBlock, event_draft::EventEntry, household::MemberId};

/// Looks through the blocks of the household.
#[derive(Debug)]
pub struct BusyBlocks;

impl BusyBlocks {
    /// Without my blocks whose events I see anyway.
    pub fn remove_own(
        mut blocks: Vec<BusyBlock>,
        entries: &[EventEntry],
        me: MemberId,
    ) -> Vec<BusyBlock> {
        let entries = entries.iter();
        let own: BTreeSet<_> = entries.filter_map(|entry| entry.event.busy_id).collect();
        blocks.retain(|block| block.member_id != me || !own.contains(&block.busy_id));
        blocks
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        event::{BusyTime, test_data::*},
        event_draft::EventVisibility,
        household::BusyId,
    };

    #[test]
    fn my_block_disappears_behind_its_event() {
        let block = |busy, member| BusyBlock {
            busy_id: BusyId::from_bytes([busy; 16]),
            member_id: MemberId::from_bytes([member; 16]),
            time: BusyTime::Days {
                first_day: DAY,
                last_day: DAY,
            },
            label: None,
        };
        let event = |busy_id| EventEntry {
            event: crate::event::Event {
                busy_id,
                ..full_event()
            },
            visibility: EventVisibility::BusyOnly,
        };
        let entries = [event(None), event(Some(BusyId::from_bytes([9; 16])))];
        // Another member took the identifier of my block.
        let blocks = vec![block(9, 1), block(8, 1), block(9, 2)];
        let left = BusyBlocks::remove_own(blocks.clone(), &entries, MemberId::from_bytes([1; 16]));
        assert_eq!(left, blocks[1..]);
    }
}
