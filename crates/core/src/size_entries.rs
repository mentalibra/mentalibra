//! All sizes, wherever they were written down.

use crate::{
    completion_rules::CompletionRules,
    household::{MemberId, SizeId},
    next_step::TaskOrigin,
    question::Answer,
    size::{SizeEntry, SizeKind},
    task_draft::TaskEntry,
    task_identifiers::TaskIdentifiers,
    visibility::Visibility,
};

/// Brings the sizes somebody typed together with those from answers.
#[derive(Debug)]
pub struct SizeEntries;

impl SizeEntries {
    /// Answers are not written down once more: whoever takes one back takes the
    /// size back as well. While two answers contradict each other, neither
    /// counts.
    pub fn merge(mut sizes: Vec<SizeEntry>, tasks: &[TaskEntry]) -> Vec<SizeEntry> {
        // What somebody had is still true once the task is in the trash.
        let shared = tasks.iter();
        let shared = shared.filter(|entry| entry.visibility == Visibility::Shared);
        sizes.extend(shared.flat_map(list_answers));
        sizes
    }

    /// The size somebody has now, as far as anybody knows.
    pub fn find_latest<'a>(
        sizes: &'a [SizeEntry],
        person_id: MemberId,
        kind: &SizeKind,
    ) -> Option<&'a SizeEntry> {
        let own = sizes.iter();
        let own = own.filter(|size| size.person_id == person_id && size.kind == *kind);
        own.max_by_key(|size| (size.measured_on, size.created_at, size.size_id))
    }
}

fn list_answers(entry: &TaskEntry) -> Vec<SizeEntry> {
    let task = &entry.task;
    let settled = CompletionRules::select_settled(&task.completions).into_iter();
    let sizes = settled.filter_map(|completion| match completion.answer? {
        Answer::NewSize {
            person_id,
            kind,
            value,
        } => Some(SizeEntry {
            size_id: size_id_of(entry, completion.number),
            person_id,
            kind,
            value,
            measured_on: completion.on,
            created_at: completion.at,
            is_from_answer: true,
        }),
        Answer::Yes | Answer::No | Answer::SizeFits => None,
    });
    sizes.collect()
}

fn size_id_of(entry: &TaskEntry, number: u32) -> SizeId {
    TaskIdentifiers::from_answer(TaskOrigin {
        task_id: entry.task.task_id,
        number,
    })
}

#[cfg(test)]
mod tests {
    use jiff::civil::{Date, date};

    use super::*;
    use crate::{
        household::{DeviceId, Timestamp},
        question::test_data::new_size,
        size::test_data::{draft, entry},
        task::{Completion, test_data::completion},
        task_draft::test_data::task_entry,
    };

    const MAY: Date = date(2026, 5, 1);

    fn answered(value: &str) -> TaskEntry {
        let mut entry = task_entry(1, Visibility::Shared);
        entry.task.completions = vec![Completion {
            answer: Some(new_size(value)),
            ..completion(1, MAY)
        }];
        entry
    }

    #[test]
    fn a_size_from_an_answer_is_there_as_long_as_the_answer() {
        let sizes = SizeEntries::merge(vec![entry(1)], &[answered("32")]);
        assert_eq!(sizes.len(), 2);
        assert_eq!(sizes[0], entry(1));
        let SizeEntry {
            value,
            measured_on,
            is_from_answer,
            ..
        } = &sizes[1];
        assert_eq!((value.as_str(), *measured_on), ("32", MAY));
        assert!(is_from_answer);
        let mut open = answered("32");
        open.task.completions[0].answer = Some(Answer::SizeFits);
        let mut private = answered("32");
        private.visibility = Visibility::Private;
        let mut disputed = answered("32");
        disputed.task.completions.push(Completion {
            device_id: DeviceId::from_bytes([9; 16]),
            answer: Some(new_size("33")),
            ..completion(1, MAY)
        });
        let tasks = [open, private, disputed];
        assert_eq!(SizeEntries::merge(Vec::new(), &tasks), []);
    }

    #[test]
    fn the_latest_size_is_the_one_of_the_last_day_and_the_last_input() {
        let size = |number, value: &str, measured_on, unix_millis| SizeEntry {
            value: value.to_owned(),
            measured_on,
            created_at: Timestamp { unix_millis },
            ..entry(number)
        };
        let sizes = [
            size(1, "30", date(2026, 1, 1), 9),
            size(2, "31", MAY, 2),
            size(3, "32", MAY, 1),
            SizeEntry {
                kind: SizeKind::Clothes,
                ..size(4, "122", date(2026, 9, 1), 1)
            },
            SizeEntry {
                person_id: MemberId::from_bytes([8; 16]),
                ..size(5, "42", date(2026, 9, 1), 1)
            },
        ];
        let find = |kind| {
            let latest = SizeEntries::find_latest(&sizes, draft().person_id, &kind);
            latest.map(|size| size.value.as_str())
        };
        assert_eq!(find(SizeKind::Shoes), Some("31"));
        assert_eq!(find(SizeKind::Clothes), Some("122"));
        assert_eq!(find(SizeKind::Other("Helmet".to_owned())), None);
    }
}
