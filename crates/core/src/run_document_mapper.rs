//! Translates between runs and the family document.

use automerge::{AutoCommit, ScalarValue};
use serde::{Deserialize, Serialize};

use crate::{
    area_schema as schema,
    entry_fields::{EntryFields, Fields},
    event_time_codec::{from_json, to_json},
    household::{AreaDocument, PlanId, StepId, Timestamp},
    run::{BegunStep, RoutineRun, RunKey, RunPlan, StepExtension},
    run_plan_codec::RunPlanCodec,
    run_rules::RunRules,
};

const STEP: &str = "step:";
const EXTRA: &str = "extra:";
const PLAN: &str = "plan";
const FINISHED: &str = "finished";
const SKIPPED: &str = "skipped";

/// Writes and reads runs. Every tap is a value of its own at the root, so that
/// two phones can begin the same run at the same time.
#[derive(Debug)]
pub struct RunDocumentMapper;

/// When somebody tapped, and with which plan in view.
#[derive(Serialize, Deserialize)]
struct StoredTap {
    at: i64,
    plan: String,
    /// Only where the key does not say it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    step: Option<String>,
}

impl RunDocumentMapper {
    /// Empty if nobody has tapped. `usual` is what the routine says: it counts
    /// until the run has a plan of its own.
    pub fn read(area: &AreaDocument, key: RunKey, usual: RunPlan) -> RoutineRun {
        let fields = read_fields(&area.document, key);
        let begun = fields.iter().filter_map(|(field, value)| {
            let step_id = StepId::parse(field.strip_prefix(STEP)?)?;
            let tap: StoredTap = from_json(value.as_str()?)?;
            to_begun(step_id, &tap)
        });
        let extensions = fields.iter().filter_map(|(field, value)| {
            let (step_id, minutes) = field.strip_prefix(EXTRA)?.split_once(':')?;
            let minutes = minutes.parse().ok()?;
            RunRules::is_possible_extension(minutes).then_some(StepExtension {
                step_id: StepId::parse(step_id)?,
                minutes,
                plan_id: PlanId::parse(value.as_str()?)?,
            })
        });
        let finished = fields.get(FINISHED).and_then(|value| {
            let tap: StoredTap = from_json(value.as_str()?)?;
            to_begun(StepId::parse(tap.step.as_deref()?)?, &tap)
        });
        let plan = fields.get(PLAN).and_then(|value| {
            let plan = RunPlanCodec::decode(value.as_str()?)?;
            RunRules::is_possible_plan(&plan, &usual).then_some(plan)
        });
        RoutineRun {
            key,
            begun: begun.collect(),
            extensions: extensions.collect(),
            finished,
            is_skipped: fields.get(SKIPPED) == Some(&true.into()),
            plan: plan.unwrap_or(usual),
        }
    }

    /// Writes only what differs from what is there, so that whatever somebody
    /// taps elsewhere at the same time is kept, and so is what this app cannot
    /// read.
    pub fn write(mut area: AreaDocument, run: &RoutineRun) -> AreaDocument {
        let stored = read_fields(&area.document, run.key);
        let wanted = to_fields(run);
        let begun = Self::read(&area, run.key, run.plan.clone()).begun;
        let begun = begun.iter().map(|begun| step_field(begun.step_id));
        let undone = begun.filter(|field| !wanted.contains_key(field));
        let undone: Vec<_> = undone.map(|field| (field, None)).collect();
        let new = wanted.into_iter();
        let new = new.filter(|(field, value)| stored.get(field) != Some(value));
        let changes = new.map(|(field, value)| (field, Some(value))).chain(undone);
        let prefix = schema::run_prefix(run.key);
        EntryFields::write(&mut area.document, &prefix, changes);
        area
    }
}

fn step_field(step_id: StepId) -> String {
    format!("{STEP}{step_id}")
}

fn read_fields(document: &AutoCommit, key: RunKey) -> Fields {
    EntryFields::read(document, &schema::run_prefix(key))
}

fn to_begun(step_id: StepId, tap: &StoredTap) -> Option<BegunStep> {
    Some(BegunStep {
        step_id,
        at: Timestamp {
            unix_millis: tap.at,
        },
        plan_id: PlanId::parse(&tap.plan)?,
    })
}

fn to_fields(run: &RoutineRun) -> Fields {
    let tap = |begun: &BegunStep, step: Option<String>| {
        let plan = begun.plan_id.to_string();
        let at = begun.at.unix_millis;
        ScalarValue::from(to_json(&StoredTap { at, plan, step }))
    };
    let begun = run.begun.iter();
    let begun = begun.map(|begun| (step_field(begun.step_id), tap(begun, None)));
    let extensions = run.extensions.iter().map(|extension| {
        let field = format!("{EXTRA}{}:{}", extension.step_id, extension.minutes);
        (field, extension.plan_id.to_string().into())
    });
    let finished = run.finished.iter().map(|finished| {
        let step = finished.step_id.to_string();
        (FINISHED.to_owned(), tap(finished, Some(step)))
    });
    let skipped = run.is_skipped.then(|| (SKIPPED.to_owned(), true.into()));
    let plan = (PLAN.to_owned(), RunPlanCodec::encode(&run.plan).into());
    let fields = begun.chain(extensions).chain(finished);
    fields.chain(skipped).chain([plan]).collect()
}

#[cfg(test)]
mod tests {
    use automerge::{ROOT, ReadDoc};

    use super::*;
    use crate::{
        document_fields::put,
        household_document_mapper::test_data::founding_documents,
        routine::{Routine, test_data::*},
        run::{RunProgress, RunState, test_data::*},
        run_plan_factory::RunPlanFactory,
        run_schedule::RunSchedule,
        run_update::RunUpdate,
    };

    fn family() -> AreaDocument {
        founding_documents().remove(0)
    }

    fn fork(area: &mut AreaDocument) -> AreaDocument {
        AreaDocument {
            area_id: area.area_id,
            document: area.document.fork(),
        }
    }

    fn read(area: &AreaDocument) -> RoutineRun {
        RunDocumentMapper::read(area, planned().key, planned().plan)
    }

    fn change(area: AreaDocument, change: impl FnOnce(RoutineRun) -> RoutineRun) -> AreaDocument {
        let run = change(read(&area));
        RunDocumentMapper::write(area, &run)
    }

    fn start(area: AreaDocument, number: u8, minute: i8) -> AreaDocument {
        change(area, |run| {
            RunUpdate::start_step(run, step_id(number), clock(18, minute)).unwrap()
        })
    }

    fn extend(area: AreaDocument, minutes: u16) -> AreaDocument {
        change(area, |run| {
            RunUpdate::extend_step(run, step_id(3), minutes).unwrap()
        })
    }

    fn finish(area: AreaDocument, minute: i8) -> AreaDocument {
        change(area, |run| {
            RunUpdate::finish(run, clock(18, minute)).unwrap()
        })
    }

    fn see(area: &AreaDocument) -> RunProgress {
        RunSchedule::build(&read(area), clock(18, 59))
    }

    /// What every order of the meetings of these phones comes to.
    fn meet(mut phones: Vec<AreaDocument>) -> RunProgress {
        let mut seen = Vec::new();
        for first in 0..phones.len() {
            for is_turned in [false, true] {
                let mut others: Vec<_> =
                    (0..phones.len()).filter(|other| *other != first).collect();
                if is_turned {
                    others.reverse();
                }
                let mut meeting = fork(&mut phones[first]);
                for other in others {
                    let document = &mut phones[other].document;
                    meeting.document.merge(document).unwrap();
                }
                seen.push(see(&meeting));
            }
        }
        assert!(seen.iter().all(|progress| *progress == seen[0]));
        seen.remove(0)
    }

    #[test]
    fn a_run_is_read_as_it_was_written() {
        let mut run = planned();
        assert_eq!(read(&family()), run);
        for (number, minute) in [(1, 0), (2, 30)] {
            run = RunUpdate::start_step(run, step_id(number), clock(18, minute)).unwrap();
        }
        run = RunUpdate::extend_step(run, step_id(3), 30).unwrap();
        run = RunUpdate::skip(RunUpdate::finish(run, clock(18, 50)).unwrap());
        let area = RunDocumentMapper::write(family(), &run);
        assert_eq!(read(&area), run);
        let undone = RunUpdate::undo_step(run, step_id(2));
        let area = RunDocumentMapper::write(area, &undone);
        assert_eq!(read(&area), undone);
    }

    #[test]
    fn a_run_belongs_to_its_routine_and_day() {
        let area = start(family(), 1, 0);
        let mut key = planned().key;
        key.day = key.day.tomorrow().unwrap();
        let tomorrow = RunDocumentMapper::read(&area, key, planned().plan);
        assert_eq!(tomorrow, RoutineRun { key, ..planned() });
    }

    #[test]
    fn writing_the_same_again_changes_nothing() {
        let mut area = finish(extend(start(family(), 1, 0), 30), 10);
        let before = area.document.get_heads();
        let mut area = change(area, |run| run);
        assert_eq!(area.document.get_heads(), before);
    }

    #[test]
    fn a_run_keeps_the_plan_it_began_with() {
        let area = start(family(), 1, 0);
        let later = Routine {
            steps: vec![step(7, "Something else", 5)],
            ..evening()
        };
        let usual = RunPlanFactory::create(&later, DAY).unwrap();
        let read = |area| RunDocumentMapper::read(area, planned().key, usual.clone()).plan;
        assert_eq!(read(&area), planned().plan);
        assert_eq!(read(&family()), usual);
    }

    #[test]
    fn two_who_tap_at_once_skip_nothing_and_add_nothing_twice() {
        let mut area = start(start(family(), 1, 0), 2, 10);
        let other = fork(&mut area);
        let one = extend(start(area, 3, 30), 30);
        let other = extend(start(other, 3, 31), 30);
        let progress = meet(vec![one, other]);
        assert_eq!(progress.state, RunState::Running);
        assert_eq!(progress.steps[2].state, crate::run::RunStepState::Current);
        assert_eq!(progress.steps[2].extra_minutes, 30);
    }

    #[test]
    fn two_can_begin_the_same_run() {
        let mut area = family();
        let other = start(fork(&mut area), 2, 20);
        let progress = meet(vec![start(area, 1, 0), other]);
        let current = progress.steps.iter().map(|step| step.state);
        let current: Vec<_> = current.collect();
        assert_eq!(current[0], crate::run::RunStepState::Done);
        assert_eq!(current[1], crate::run::RunStepState::Current);
    }

    #[test]
    fn contradictions_end_the_same_everywhere() {
        let mut area = start(family(), 1, 0);
        let finished = finish(fork(&mut area), 20);
        let gone_on = start(fork(&mut area), 2, 5);
        let undone = change(fork(&mut area), |run| RunUpdate::undo_step(run, step_id(1)));
        let skipped = change(fork(&mut area), RunUpdate::skip);
        let copy = |area: &mut AreaDocument| fork(area);
        let (mut finished, mut gone_on) = (finished, gone_on);
        let (mut undone, mut skipped) = (undone, skipped);
        let progress = meet(vec![copy(&mut finished), copy(&mut gone_on)]);
        assert_eq!(progress.state, RunState::Running);
        let progress = meet(vec![copy(&mut finished), copy(&mut undone)]);
        assert_eq!(progress.state, RunState::Finished);
        let progress = meet(vec![copy(&mut skipped), copy(&mut undone)]);
        assert_eq!(progress.state, RunState::Skipped);
        let progress = meet(vec![skipped, gone_on, undone]);
        assert_eq!(progress.state, RunState::Running);
    }

    #[test]
    fn two_versions_of_the_plan_do_not_reopen_a_finished_run() {
        let with_steps = |steps: Vec<_>| {
            let routine = Routine { steps, ..evening() };
            RunPlanFactory::create(&routine, DAY).unwrap()
        };
        let (eat, read) = (step(2, "Eat", 40), step(5, "Read", 30));
        let plans = [vec![eat.clone(), read.clone()], vec![read, eat]].map(with_steps);
        // Which of both plans counts in the end depends on the identifiers of
        // the devices, so both have to be the one that finishes.
        for turn in [0, 1] {
            let mut area = family();
            let begin = |area, plan: &RunPlan, number| {
                let run = RunDocumentMapper::read(&area, planned().key, plan.clone());
                let run = RunUpdate::start_step(run, step_id(number), clock(18, 0)).unwrap();
                RunDocumentMapper::write(area, &run)
            };
            let (own, others) = (&plans[turn], &plans[1 - turn]);
            let first_own = [2, 5][turn];
            let last_own = [5, 2][turn];
            let one = begin(fork(&mut area), own, first_own);
            let one = finish(begin(one, own, last_own), 30);
            let other = begin(area, others, last_own);
            assert_eq!(meet(vec![one, other]).state, RunState::Finished);
        }
    }

    #[test]
    fn whatever_another_device_writes_does_no_harm() {
        let mut area = start(family(), 1, 0);
        let id = step_id(3);
        let plan_id = planned().plan.plan_id;
        let far = RunPlan {
            goal: Timestamp { unix_millis: 5 },
            ..planned().plan
        };
        let prefix = schema::run_prefix(planned().key);
        for (field, value) in [
            ("plan".to_owned(), RunPlanCodec::encode(&far)),
            ("finished".into(), "{}".into()),
            ("finished:x".into(), "{}".into()),
            ("skipped".into(), "yes".into()),
            ("step:nonsense".into(), "{}".into()),
            (format!("step:{id}"), r#"{"at":1,"plan":"?"}"#.into()),
            (format!("extra:{id}:1000000"), plan_id.to_string()),
            (format!("extra:{id}:241"), plan_id.to_string()),
            (format!("extra:{id}:-5"), plan_id.to_string()),
            (format!("extra:{id}:5"), "?".into()),
            (format!("extra:{id}"), plan_id.to_string()),
        ] {
            put(
                &mut area.document,
                &ROOT,
                &format!("{prefix}{field}"),
                value,
            );
        }
        let expected = RunUpdate::start_step(planned(), step_id(1), clock(18, 0));
        assert_eq!(Some(read(&area)), expected);
        let count = |area: &AreaDocument| area.document.keys(ROOT).count();
        let before = count(&area);
        // A newer app may understand it.
        let area = change(area, |run| RunUpdate::undo_step(run, step_id(1)));
        assert_eq!(count(&area), before - 1);
    }
}
