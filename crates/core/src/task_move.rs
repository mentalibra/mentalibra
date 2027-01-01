//! Moving a task between the family area and the own private one.

use std::collections::BTreeSet;

use automerge::{ObjId, ROOT, ReadDoc};

use crate::{
    area_schema as schema,
    document_fields::{child, commit, copy_map, delete, put, text, values},
    household::{AreaDocument, TaskId},
    next_task_document_mapper::NextTaskDocumentMapper,
    task::Task,
    task_document_mapper::TaskDocumentMapper,
};

/// Moves tasks in several steps, because the two areas are two files: first
/// both have the task, then the old one goes.
///
/// What is still to be removed is written into the private area, which no
/// other member can change. So any own device can finish a move that was cut
/// short, and nobody can make it remove anything else.
#[derive(Debug)]
pub struct TaskMove;

/// The areas a task moves between.
#[derive(Debug, Clone)]
pub struct MovedAreas {
    pub family: AreaDocument,
    pub private: AreaDocument,
}

impl MovedAreas {
    /// Puts a changed area in place of the old one.
    pub(crate) fn replace(&mut self, area: AreaDocument) {
        if area.area_id == self.family.area_id {
            self.family = area;
        } else {
            self.private = area;
        }
    }
}

impl TaskMove {
    /// Moves the task into the private area, with everything that is stored
    /// about it, and brings it up to date there. Returns what is to be saved,
    /// in this order.
    ///
    /// # Panics
    /// If the family area does not have the task.
    pub fn to_private(areas: &MovedAreas, task: &Task) -> Vec<AreaDocument> {
        let field = schema::task_key(task.task_id);
        let old = child(&areas.family.document, &ROOT, &field).expect("the task was just read");
        let mut private = areas.private.clone();
        let new = copy_map(&areas.family.document, &old, &mut private.document, &field);
        // Marks in the family area could come from anybody.
        remove_values(&mut private, &new, &[schema::MOVED_TO]);
        put(&mut private.document, &new, schema::MOVED_FROM, name(&old));
        let task = without_next_steps(task);
        finish_after(areas, vec![TaskDocumentMapper::write(private, &task)])
    }

    /// The same the other way round. The family gets only what this app knows
    /// and showed, neither what the task was before nor what a newer app
    /// wrote: its area keeps everything that ever was in it.
    ///
    /// The private area is saved first: it says where the task went. Whatever
    /// the family has under this key by now is replaced.
    ///
    pub fn to_family(areas: &MovedAreas, task: &Task) -> Vec<AreaDocument> {
        let MovedAreas {
            mut family,
            mut private,
        } = areas.clone();
        let field = schema::task_key(task.task_id);
        remove_values(&mut family, &ROOT, &[&field]);
        let task = without_next_steps(task);
        let family = TaskDocumentMapper::write(family, &task);
        let new = child(&family.document, &ROOT, &field).expect("the task was just written");
        // Two own devices may have made it private at the same time. None of
        // the copies must stay and hide that the task is shared by now.
        for old in maps(&areas.private, &field) {
            put(&mut private.document, &old, schema::MOVED_TO, name(&new));
        }
        finish_after(areas, vec![private, family])
    }

    /// The areas without the old copies whose new ones have arrived. Leaves
    /// out an area that stays as it is.
    pub fn finish(areas: &MovedAreas) -> Vec<AreaDocument> {
        let MovedAreas { family, private } = areas;
        let mut finished = areas.clone();
        let (mut has_new_family, mut has_new_private) = (false, false);
        let tasks = private.document.keys(ROOT);
        for field in tasks.filter(|field| field.starts_with(schema::TASK)) {
            let shared = maps(family, &field);
            // Only what the family really sees can replace the private copy.
            // Another member may have made it unreadable, or have put another
            // one in front of it.
            let arrived = child(&family.document, &ROOT, &field)
                .filter(|shared| text(&family.document, shared, schema::TITLE).is_some());
            let is_old = |hidden: &ObjId| {
                let marks = marks_of(private, hidden, schema::MOVED_TO);
                arrived
                    .as_ref()
                    .is_some_and(|arrived| marks.contains(&name(arrived)))
            };
            // Two own devices may have moved it at the same time. Then there
            // is one copy of each, and the last one is the one that shows.
            let hidden = maps(private, &field);
            let current: Vec<_> = hidden.iter().filter(|hidden| !is_old(hidden)).collect();
            if hidden.last().is_some_and(is_old) {
                has_new_private = true;
                match current.last() {
                    Some(current) => {
                        let document = &mut finished.private.document;
                        copy_map(&private.document, current, document, &field);
                    }
                    None => finished.private = remove_task(finished.private, &field),
                }
            }
            let sources: BTreeSet<_> = current
                .iter()
                .flat_map(|hidden| marks_of(private, hidden, schema::MOVED_FROM))
                .collect();
            if shared.iter().any(|shared| sources.contains(&name(shared))) {
                has_new_family = true;
                finished.family = remove_task(finished.family, &field);
            }
        }
        let private = has_new_private.then_some(finished.private);
        let family = has_new_family.then_some(finished.family);
        private.into_iter().chain(family).map(commit).collect()
    }
}

/// What was done stays with the task, but what followed from it stays in the
/// area it is in. Otherwise it would be there twice.
fn without_next_steps(task: &Task) -> Task {
    let mut task = task.clone();
    for completion in &mut task.completions {
        completion.next_steps.clear();
        completion.answer = None;
    }
    task
}

/// What follows from the task goes on without it.
fn remove_task(area: AreaDocument, field: &str) -> AreaDocument {
    let task_id = field.strip_prefix(schema::TASK).and_then(TaskId::parse);
    let mut area = match task_id {
        Some(task_id) => NextTaskDocumentMapper::detach(area, task_id),
        None => area,
    };
    remove_values(&mut area, &ROOT, &[field]);
    area
}

/// The steps, and those that remove the old copy after them.
fn finish_after(areas: &MovedAreas, steps: Vec<AreaDocument>) -> Vec<AreaDocument> {
    let mut areas = areas.clone();
    // Each is saved on its own, and may be synced before the next one is.
    let mut steps: Vec<_> = steps.into_iter().map(commit).collect();
    for area in &steps {
        areas.replace(area.clone());
    }
    steps.extend(TaskMove::finish(&areas));
    steps
}

/// Also if there are none.
fn remove_values(area: &mut AreaDocument, map: &ObjId, keys: &[&str]) {
    for key in keys {
        delete(&mut area.document, map, key);
    }
}

/// All maps under the key. The last one is the one that shows, the others lost
/// against it.
fn maps(area: &AreaDocument, field: &str) -> Vec<ObjId> {
    values(&area.document, &ROOT, field)
        .filter(|(value, _)| value.is_object())
        .map(|(_, map)| map)
        .collect()
}

/// The names of the maps that a copy replaces or was replaced by.
fn marks_of(area: &AreaDocument, map: &ObjId, mark: &str) -> Vec<String> {
    values(&area.document, map, mark)
        .filter_map(|(name, _)| name.into_string().ok())
        .collect()
}

/// Every map of a document has a name that no other one ever gets, the same
/// on all devices.
fn name(map: &ObjId) -> String {
    map.to_string()
}

#[cfg(test)]
mod tests {
    use automerge::{AutoCommit, ObjType, transaction::Transactable};
    use jiff::civil::date;

    use super::*;
    use crate::{
        household::{AreaId, MemberId},
        next_step::test_data::after_listing,
        task::{
            Completion,
            test_data::{completion, once},
        },
        task_draft::test_data::task_entry,
        task_offer::test_data::task_offer,
        visibility::Visibility,
    };

    const KEY: &str = "task:01010101010101010101010101010101";

    fn task() -> Task {
        let mut task = task_entry(1, Visibility::Shared).task;
        task.person_ids.insert(MemberId::from_bytes([3; 16]));
        task.completions = vec![completion(1, date(2026, 12, 24))];
        task.due = Some(once(date(2026, 12, 24)));
        task
    }

    fn areas() -> MovedAreas {
        let area = |number| AreaDocument {
            area_id: AreaId::from_bytes([number; 16]),
            document: AutoCommit::new(),
        };
        MovedAreas {
            family: area(1),
            private: area(2),
        }
    }

    fn in_family() -> MovedAreas {
        let areas = areas();
        MovedAreas {
            family: TaskDocumentMapper::write(areas.family, &task()),
            ..areas
        }
    }

    fn list(area: &AreaDocument) -> Vec<Task> {
        let entries = TaskDocumentMapper::list(area, Visibility::Shared).into_iter();
        entries.map(|entry| entry.task).collect()
    }

    fn entry(area: &AreaDocument) -> ObjId {
        child(&area.document, &ROOT, KEY).unwrap()
    }

    /// The areas after all steps were saved.
    fn after(areas: &MovedAreas, steps: Vec<AreaDocument>) -> MovedAreas {
        let mut areas = areas.clone();
        for area in steps {
            areas.replace(area);
        }
        areas
    }

    fn finish(areas: &MovedAreas) -> MovedAreas {
        let finished = after(areas, TaskMove::finish(areas));
        assert!(TaskMove::finish(&finished).is_empty());
        finished
    }

    fn to_private(areas: &MovedAreas, task: &Task) -> MovedAreas {
        after(areas, TaskMove::to_private(areas, task))
    }

    fn to_family(areas: &MovedAreas, task: &Task) -> MovedAreas {
        after(areas, TaskMove::to_family(areas, task))
    }

    /// The same areas on another own device.
    fn fork(areas: &mut MovedAreas) -> MovedAreas {
        let fork = |area: &mut AreaDocument| AreaDocument {
            area_id: area.area_id,
            document: area.document.fork(),
        };
        MovedAreas {
            family: fork(&mut areas.family),
            private: fork(&mut areas.private),
        }
    }

    /// Both devices know everything the other one did.
    fn sync(one: &mut MovedAreas, other: &mut MovedAreas) {
        receive_private(one, other);
        receive_private(other, one);
        receive_family(one, other);
        receive_family(other, one);
    }

    fn receive_private(to: &mut MovedAreas, from: &mut MovedAreas) {
        let (to, from) = (&mut to.private.document, &mut from.private.document);
        to.merge(from).unwrap();
    }

    fn receive_family(to: &mut MovedAreas, from: &mut MovedAreas) {
        let (to, from) = (&mut to.family.document, &mut from.family.document);
        to.merge(from).unwrap();
    }

    fn titled(title: &str) -> Task {
        Task {
            title: title.into(),
            ..task()
        }
    }

    #[test]
    fn an_offer_stays_behind_when_a_task_becomes_private() {
        let areas = areas();
        let offered = Task {
            offers: vec![task_offer(1)],
            notes: "Size 31".into(),
            ..task()
        };
        let areas = MovedAreas {
            family: TaskDocumentMapper::write(areas.family, &offered),
            ..areas
        };
        let mine = Task {
            offers: vec![],
            ..offered
        };
        let areas = to_private(&areas, &mine);
        assert_eq!(list(&areas.private), std::slice::from_ref(&mine));
        let shown = Task {
            notes: "Blue".into(),
            ..mine
        };
        let areas = to_family(&areas, &shown);
        assert_eq!(list(&areas.family), [shown]);
    }

    #[test]
    fn what_follows_from_a_task_stays_where_it_is() {
        let mut done = task();
        done.completions[0].next_steps = after_listing();
        let next = |area: &AreaDocument| {
            let tasks = list(area).into_iter();
            let next = tasks.filter(|task| task.origin.is_some());
            next.map(|task| (task.task_id, task.title, task.due.unwrap().date))
                .collect::<Vec<_>>()
        };
        let areas = areas();
        let areas = MovedAreas {
            family: TaskDocumentMapper::write(areas.family, &done),
            ..areas
        };
        let followed = next(&areas.family);
        assert_eq!(followed.len(), 3);
        let areas = to_private(&areas, &done);
        assert_eq!(next(&areas.family), followed);
        assert_eq!(list(&areas.family).len(), 3);
        assert_eq!(list(&areas.private), [task()]);
        // Done once more, and shared again.
        let mut again = task();
        again.completions.push(Completion {
            next_steps: after_listing(),
            ..completion(2, date(2026, 12, 30))
        });
        let areas = MovedAreas {
            private: TaskDocumentMapper::write(areas.private, &again),
            ..areas
        };
        let followed_privately = next(&areas.private);
        let areas = to_family(&areas, &again);
        assert_eq!(next(&areas.private), followed_privately);
        assert_eq!(list(&areas.private).len(), 3);
        assert_eq!(next(&areas.family), followed);
        assert_eq!(list(&areas.family).len(), 4);
    }

    #[test]
    fn a_task_goes_back_and_forth_with_everything_in_it() {
        let mut areas = in_family();
        // A newer app wrote these.
        let old = entry(&areas.family);
        let document = &mut areas.family.document;
        put(document, &old, "color", "green");
        let steps = document.put_object(&old, "steps", ObjType::List).unwrap();
        document.insert(&steps, 0, "first").unwrap();

        let changed = titled("Changed");
        let steps = TaskMove::to_private(&areas, &changed);
        assert_eq!(steps.len(), 2);
        // First both have it, so that it is never gone.
        assert_eq!(list(&steps[0]), std::slice::from_ref(&changed));
        assert_eq!(list(&steps[1]), []);
        let areas = after(&areas, steps);
        let new = entry(&areas.private);
        let document = &areas.private.document;
        assert_eq!(text(document, &new, "color").as_deref(), Some("green"));
        let (_, steps) = document.get(&new, "steps").unwrap().unwrap();
        assert_eq!(document.get(&steps, 0).unwrap().unwrap().0, "first".into());

        let steps = TaskMove::to_family(&areas, &task());
        assert_eq!(steps.len(), 3);
        assert_eq!(list(&steps[0]), [changed]);
        assert_eq!(list(&steps[1]), [task()]);
        assert_eq!(list(&steps[2]), []);
        assert!(TaskMove::finish(&after(&areas, steps)).is_empty());
    }

    #[test]
    fn the_family_never_gets_what_the_task_was_before_or_what_nobody_saw() {
        let mut areas = in_family();
        areas = to_private(&areas, &titled("A secret present"));
        let old = entry(&areas.private);
        put(&mut areas.private.document, &old, "color", "secret green");
        areas = to_family(&areas, &titled("Go to town"));
        // Not even in what its area remembers of earlier times.
        let changes = areas.family.document.get_changes(&[]);
        let history = format!(
            "{:?}",
            changes
                .iter()
                .map(|change| change.decode())
                .collect::<Vec<_>>()
        );
        assert!(history.contains("Go to town"));
        for word in ["ecret", "moved_"] {
            assert!(!history.contains(word), "{word}");
        }
    }

    #[test]
    fn another_own_device_waits_for_the_new_copy_before_it_removes_the_old_one() {
        let before = to_private(&in_family(), &task());
        // It moves back. The private area arrives first, or the family area.
        let steps = TaskMove::to_family(&before, &task());
        let early = after(&before, steps[..1].to_vec());
        assert!(TaskMove::finish(&early).is_empty());
        let other = after(&before, steps[1..2].to_vec());
        assert!(TaskMove::finish(&other).is_empty());
        let finished = finish(&after(&before, steps[..2].to_vec()));
        assert_eq!(list(&finished.family), [task()]);
        assert_eq!(list(&finished.private), []);
    }

    #[test]
    fn a_task_moved_back_elsewhere_survives_the_late_end_of_the_first_move() {
        // Which copy wins depends on the names of the devices.
        for actors in [[1, 2], [2, 1]] {
            let mut one = to_private(&in_family(), &task());
            let mut other = fork(&mut one);
            for (areas, actor) in [(&mut one, actors[0]), (&mut other, actors[1])] {
                areas.private.document.set_actor(vec![actor].into());
                areas.family.document.set_actor(vec![actor].into());
            }
            // One device shares it, but cannot remove its private copy.
            one = after(&one, TaskMove::to_family(&one, &task())[..2].to_vec());
            // The other one hears only of the family area and moves it back.
            receive_family(&mut other, &mut one);
            let shown = MovedAreas {
                private: areas().private,
                ..other.clone()
            };
            assert_eq!(list(&shown.family), [task()]);
            other = to_private(&other, &titled("Moved back"));
            assert_eq!(list(&other.family), []);
            // That arrives without the removal from the family area.
            receive_private(&mut one, &mut other);
            one = finish(&one);
            assert_eq!(list(&one.private), [titled("Moved back")]);
            assert_eq!(list(&one.family), []);
            sync(&mut one, &mut other);
            for areas in [one, other] {
                let areas = finish(&areas);
                assert_eq!(list(&areas.private), [titled("Moved back")]);
                assert_eq!(list(&areas.family), []);
            }
        }
    }

    #[test]
    fn a_task_shared_on_two_devices_at_once_is_shared_once() {
        let mut one = to_private(&in_family(), &task());
        let mut other = fork(&mut one);
        one = to_family(&one, &titled("One"));
        other = to_family(&other, &titled("Other"));
        sync(&mut one, &mut other);
        assert_eq!(list(&one.private), []);
        assert_eq!(list(&one.family), list(&other.family));
        assert_eq!(list(&one.family).len(), 1);
    }

    #[test]
    fn marks_in_the_family_area_remove_nothing_private() {
        let mut areas = in_family();
        let shared = entry(&areas.family);
        // Another member hopes that the task never becomes private.
        put(
            &mut areas.family.document,
            &shared,
            schema::MOVED_TO,
            name(&shared),
        );
        let areas = to_private(&areas, &task());
        assert_eq!(list(&areas.family), []);
        assert_eq!(list(&areas.private), [task()]);

        // A copy with the same key that nobody moved here stays as well.
        let family = TaskDocumentMapper::write(areas.family, &task());
        let areas = MovedAreas { family, ..areas };
        assert!(TaskMove::finish(&areas).is_empty());
    }

    #[test]
    fn a_member_who_breaks_the_new_copy_does_not_delete_the_private_one() {
        let before = to_private(&in_family(), &task());
        let mut moved = after(&before, TaskMove::to_family(&before, &task())[..2].to_vec());
        let shared = entry(&moved.family);
        put(&mut moved.family.document, &shared, schema::TITLE, 1);
        assert!(TaskMove::finish(&moved).is_empty());
        assert_eq!(list(&moved.private), [task()]);
    }

    #[test]
    fn a_task_made_private_on_two_devices_at_once_can_be_shared_again() {
        for actors in [[1, 2], [2, 1]] {
            let mut one = in_family();
            let mut other = fork(&mut one);
            for (areas, actor) in [(&mut one, actors[0]), (&mut other, actors[1])] {
                areas.private.document.set_actor(vec![actor].into());
            }
            one = to_private(&one, &titled("One"));
            other = to_private(&other, &titled("Other"));
            sync(&mut one, &mut other);
            assert_eq!(maps(&one.private, KEY).len(), 2);
            assert!(TaskMove::finish(&one).is_empty());
            one = to_family(&one, &titled("Shared"));
            assert_eq!(list(&one.private), []);
            assert_eq!(list(&one.family), [titled("Shared")]);
        }
    }

    #[test]
    fn of_several_private_copies_the_one_that_shows_stays() {
        // One of three own devices shares its copy. Which copy wins depends on
        // the names of the devices.
        for sharing in [1, 2, 3] {
            let mut base = areas();
            let mut devices: Vec<_> = (1..=3)
                .map(|actor| {
                    let mut areas = fork(&mut base);
                    areas.private.document.set_actor(vec![actor].into());
                    let task = titled(&actor.to_string());
                    areas.private = TaskDocumentMapper::write(areas.private, &task);
                    areas
                })
                .collect();
            let shared = &mut devices[sharing - 1];
            // The private copy is still there.
            *shared = after(shared, TaskMove::to_family(shared, &task())[..2].to_vec());
            let mut all = areas();
            for device in &mut devices {
                receive_private(&mut all, device);
                receive_family(&mut all, device);
            }
            let finished = after(&all, TaskMove::finish(&all));
            assert!(TaskMove::finish(&finished).is_empty());
            let expected = if sharing == 3 { "2" } else { "3" };
            assert_eq!(list(&finished.private), [titled(expected)]);
        }
    }

    #[test]
    fn a_member_who_puts_another_copy_in_front_does_not_delete_the_private_one() {
        for (actor, is_in_front) in [(1, false), (200, true)] {
            let mut mine = areas();
            mine.family.document.set_actor(vec![100].into());
            mine.private = TaskDocumentMapper::write(mine.private, &task());
            let mut theirs = fork(&mut mine);
            theirs.family.document.set_actor(vec![actor].into());
            theirs.family = TaskDocumentMapper::write(theirs.family, &titled("Something else"));
            // Sharing is cut short before the private copy goes.
            mine = after(&mine, TaskMove::to_family(&mine, &task())[..2].to_vec());
            receive_family(&mut mine, &mut theirs);
            // Both began at the same time, so the name of the device decides.
            assert_eq!(list(&mine.family) != [task()], is_in_front);
            let finished = finish(&mine);
            let expected = if is_in_front { vec![task()] } else { vec![] };
            assert_eq!(list(&finished.private), expected);
        }
    }

    #[test]
    fn a_member_who_puts_a_plain_value_in_front_does_not_delete_the_private_one() {
        for (actor, is_in_front) in [(1, false), (200, true)] {
            let mut mine = areas();
            mine.family.document.set_actor(vec![100].into());
            mine.private = TaskDocumentMapper::write(mine.private, &task());
            let mut theirs = fork(&mut mine);
            theirs.family.document.set_actor(vec![actor].into());
            put(&mut theirs.family.document, &ROOT, KEY, "no task");
            mine = after(&mine, TaskMove::to_family(&mine, &task())[..2].to_vec());
            receive_family(&mut mine, &mut theirs);
            assert_eq!(list(&mine.family).is_empty(), is_in_front);
            let finished = finish(&mine);
            // In one of the two areas it can be seen.
            assert_eq!(list(&finished.private).is_empty(), !is_in_front);
        }
    }

    #[test]
    fn what_a_member_shares_afterwards_is_not_what_was_made_private() {
        let before = in_family();
        // The family area still has the task, and somebody replaces it.
        let mut areas = after(
            &before,
            TaskMove::to_private(&before, &task())[..1].to_vec(),
        );
        remove_values(&mut areas.family, &ROOT, &[KEY]);
        areas.family = TaskDocumentMapper::write(areas.family, &titled("Shared anew"));
        assert!(TaskMove::finish(&areas).is_empty());
        assert_eq!(list(&areas.private), [task()]);
        assert_eq!(list(&areas.family), [titled("Shared anew")]);
    }

    #[test]
    fn a_second_copy_from_another_member_is_no_way_to_keep_a_task_shared() {
        for actor in [1, 200] {
            let mut mine = areas();
            let mut theirs = fork(&mut mine);
            theirs.family.document.set_actor(vec![actor].into());
            mine.family = TaskDocumentMapper::write(mine.family, &task());
            mine = after(&mine, TaskMove::to_private(&mine, &task())[..1].to_vec());
            // Whichever of the two wins hides the other one.
            theirs.family = TaskDocumentMapper::write(theirs.family, &titled("Still here"));
            receive_family(&mut mine, &mut theirs);
            let finished = finish(&mine);
            assert_eq!(list(&finished.private), [task()]);
            assert_eq!(list(&finished.family), []);
        }
    }

    #[test]
    fn a_device_that_got_one_step_can_take_the_next() {
        let mut start = in_family();
        start.family.document.commit();
        let private = to_private(&start, &task());
        for (areas, steps) in [
            (start.clone(), TaskMove::to_private(&start, &task())),
            (private.clone(), TaskMove::to_family(&private, &task())),
        ] {
            let mut other = areas.clone();
            for mut step in steps {
                let is_family = step.area_id == other.family.area_id;
                let area = if is_family {
                    &mut other.family
                } else {
                    &mut other.private
                };
                area.document.merge(&mut step.document).unwrap();
            }
            assert_eq!(list(&other.family).len() + list(&other.private).len(), 1);
        }
    }
}
