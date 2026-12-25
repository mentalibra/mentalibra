//! Moving a task between the family area and the own private one.

use automerge::{ObjId, ROOT, ReadDoc, transaction::Transactable};

use crate::{
    area_schema as schema,
    document_fields::{child, copy_map, put, text},
    household::AreaDocument,
    task::Task,
    task_document_mapper::TaskDocumentMapper,
};

/// Moves tasks in two steps, because the two areas are two files: first both
/// have the task, then the old one goes.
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

impl TaskMove {
    /// Copies the task into the private area, with everything that is stored
    /// about it, and brings it up to date there. Until the move is finished
    /// the family still has it.
    ///
    /// # Panics
    /// If the family area does not have the task.
    pub fn copy_to_private(areas: &MovedAreas, task: &Task) -> AreaDocument {
        let field = schema::task_key(task.task_id);
        let old = child(&areas.family.document, &ROOT, &field).expect("the task was just read");
        let mut private = areas.private.clone();
        let new = copy_entry(&areas.family, &old, &mut private, &field);
        put(&mut private.document, &new, schema::MOVED_FROM, name(&old));
        TaskDocumentMapper::write(private, task)
    }

    /// The same the other way round. The private area has to be saved first:
    /// it says where the task went.
    ///
    /// # Panics
    /// If the private area does not have the task.
    pub fn copy_to_family(areas: &MovedAreas, task: &Task) -> MovedAreas {
        let MovedAreas {
            mut family,
            mut private,
        } = areas.clone();
        let field = schema::task_key(task.task_id);
        let old = child(&private.document, &ROOT, &field).expect("the task was just read");
        let new = copy_entry(&private, &old, &mut family, &field);
        put(&mut private.document, &old, schema::MOVED_TO, name(&new));
        MovedAreas {
            family: TaskDocumentMapper::write(family, task),
            private,
        }
    }

    /// The areas without the old copies whose new ones have arrived. Leaves
    /// out an area that stays as it is.
    pub fn finish(areas: &MovedAreas) -> Vec<AreaDocument> {
        let MovedAreas { family, private } = areas;
        let (mut from_family, mut from_private) = (Vec::new(), Vec::new());
        let tasks = private.document.keys(ROOT);
        for field in tasks.filter(|field| field.starts_with(schema::TASK)) {
            let hidden = child(&private.document, &ROOT, &field);
            let shared = child(&family.document, &ROOT, &field);
            let Some((hidden, shared)) = hidden.zip(shared) else {
                continue;
            };
            let is_marked = |mark| text(&private.document, &hidden, mark) == Some(name(&shared));
            if is_marked(schema::MOVED_TO) {
                from_private.push(field);
            } else if is_marked(schema::MOVED_FROM) {
                from_family.push(field);
            }
        }
        [(family, from_family), (private, from_private)]
            .into_iter()
            .filter(|(_, fields)| !fields.is_empty())
            .map(|(area, fields)| remove(area.clone(), &fields))
            .collect()
    }
}

fn remove(mut area: AreaDocument, fields: &[String]) -> AreaDocument {
    for field in fields {
        area.document
            .delete(&ROOT, field)
            .expect("a map loses any key");
    }
    area
}

/// Leaves out the marks of an earlier move: they are nobody else's business,
/// and those in the family area could come from anybody.
fn copy_entry(from: &AreaDocument, old: &ObjId, to: &mut AreaDocument, field: &str) -> ObjId {
    let new = copy_map(&from.document, old, &mut to.document, field);
    for mark in [schema::MOVED_FROM, schema::MOVED_TO] {
        to.document.delete(&new, mark).expect("a map loses any key");
    }
    new
}

/// Every map of a document has a name that no other one ever gets, the same
/// on all devices.
fn name(map: &ObjId) -> String {
    map.to_string()
}

#[cfg(test)]
mod tests {
    use automerge::{AutoCommit, ObjType};
    use jiff::civil::date;

    use super::*;
    use crate::{
        household::{AreaId, MemberId},
        task::test_data::{completion, once},
        task_draft::test_data::task_entry,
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

    fn finish(areas: MovedAreas) -> MovedAreas {
        let mut finished = areas.clone();
        for area in TaskMove::finish(&areas) {
            if area.area_id == areas.family.area_id {
                finished.family = area;
            } else {
                finished.private = area;
            }
        }
        assert!(TaskMove::finish(&finished).is_empty());
        finished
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

        let changed = Task {
            title: "Changed".into(),
            ..task()
        };
        areas.private = TaskMove::copy_to_private(&areas, &changed);
        assert_eq!(list(&areas.family), [task()]);
        let areas = finish(areas);
        assert_eq!(list(&areas.family), []);
        assert_eq!(list(&areas.private), std::slice::from_ref(&changed));

        let areas = TaskMove::copy_to_family(&areas, &task());
        assert_eq!(list(&areas.private), [changed]);
        let areas = finish(areas);
        assert_eq!(list(&areas.private), []);
        assert_eq!(list(&areas.family), [task()]);
        let new = entry(&areas.family);
        let document = &areas.family.document;
        assert_eq!(text(document, &new, "color").as_deref(), Some("green"));
        let (_, steps) = document.get(&new, "steps").unwrap().unwrap();
        assert_eq!(document.get(&steps, 0).unwrap().unwrap().0, "first".into());
        for mark in [schema::MOVED_FROM, schema::MOVED_TO] {
            assert_eq!(text(document, &new, mark), None);
        }
    }

    #[test]
    fn another_own_device_waits_for_the_new_copy_before_it_removes_the_old_one() {
        let mut before = in_family();
        before.private = TaskMove::copy_to_private(&before, &task());
        let before = finish(before);
        // It moves back. The private area arrives first, or the family area.
        let moved = TaskMove::copy_to_family(&before, &task());
        let early = MovedAreas {
            family: before.family.clone(),
            private: moved.private.clone(),
        };
        assert!(TaskMove::finish(&early).is_empty());
        let other = MovedAreas {
            family: moved.family.clone(),
            private: before.private,
        };
        assert!(TaskMove::finish(&other).is_empty());
        let finished = finish(moved);
        assert_eq!(list(&finished.family), [task()]);
        assert_eq!(list(&finished.private), []);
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
        areas.private = TaskMove::copy_to_private(&areas, &task());
        let areas = finish(areas);
        assert_eq!(list(&areas.family), []);
        assert_eq!(list(&areas.private), [task()]);

        // A copy with the same key that nobody moved here stays as well.
        let family = TaskDocumentMapper::write(areas.family, &task());
        let areas = MovedAreas { family, ..areas };
        assert!(TaskMove::finish(&areas).is_empty());
    }
}
