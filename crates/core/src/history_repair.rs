//! Brings two versions of an area together whose histories contradict each
//! other: both hold a different change with the same author and number.
//!
//! Every change keeps its content. The contradicting ones get different
//! authors, and whatever builds on them follows. Which change keeps its author
//! depends only on the changes themselves, so every device ends up with the
//! same history, whoever syncs first and with whom.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    rc::Rc,
};

use automerge::{
    ActorId, AutoCommit, Change, ChangeHash,
    legacy::{ElementId, Key, ObjectId, OpId, SortedVec},
};
use sha2::{Digest, Sha256};

use crate::{
    area_merge::{MergeProblem, MergedArea},
    household::AreaDocument,
};

/// Domain of the hashes that give a change a new author.
const AUTHOR_CONTEXT: &[u8] = b"mentalibra/history-repair/author/1";

/// Tells changes apart that have the same author and number.
#[derive(Debug)]
pub struct HistoryRepair;

impl HistoryRepair {
    /// Keeps the changes of both versions and resolves every contradiction.
    pub fn resolve_contradictions(
        mut mine: AreaDocument,
        mut other: AreaDocument,
    ) -> Result<MergedArea, MergeProblem> {
        let mine_first = mine.document.get_changes(&[]);
        let changes = collect_changes(mine_first, other.document.get_changes(&[]));
        let names = settle_names(&changes)?;
        let mut document = AutoCommit::new();
        document
            .apply_changes(rewrite(&changes, &names))
            .map_err(|error| MergeProblem::Rejected(error.to_string()))?;
        Ok(MergedArea {
            document: AreaDocument {
                area_id: mine.area_id,
                document,
            },
            is_repaired: true,
        })
    }
}

/// Renames until no two different changes have the same name.
///
/// Even long chains take fewer rounds than there are changes. The limit is for
/// what nobody thought of: whoever writes the changes must not keep this
/// device busy without end.
fn settle_names(changes: &[Entry]) -> Result<Names, MergeProblem> {
    let mut names = Names::new(changes.len());
    for _ in 0..=changes.len() {
        let named = names.apply(changes);
        let losers = find_losers(changes, &named);
        if losers.is_empty() {
            return Ok(names);
        }
        names.rename(&losers, changes, &named);
    }
    Err(MergeProblem::Rejected("too many contradictions".into()))
}

/// A change of the common history, before anything was renamed.
struct Entry {
    change: Change,
    /// The changes it builds on, as positions in the list.
    parents: Vec<usize>,
    /// What it says, whatever it and the others are called.
    fingerprint: ChangeHash,
}

/// The changes of both versions, each once, and none before its parents.
fn collect_changes(mine: Vec<Change>, other: Vec<Change>) -> Vec<Entry> {
    let mut positions: HashMap<ChangeHash, usize> = HashMap::new();
    let mut entries: Vec<Entry> = Vec::new();
    for change in mine.into_iter().chain(other) {
        if positions.contains_key(&change.hash()) {
            continue;
        }
        let parents = change.deps().iter().map(|parent| positions[parent]);
        let parents = parents.collect();
        positions.insert(change.hash(), entries.len());
        entries.push(Entry {
            fingerprint: hash_content(&change),
            change,
            parents,
        });
    }
    entries
}

/// The hash the change would have if it stood alone and everybody had the
/// same name.
fn hash_content(change: &Change) -> ChangeHash {
    let nobody = ActorId::from([0; 16]);
    let mut alone = change.decode();
    rename_operations(&mut alone.operations, |id| id.1 = nobody.clone());
    alone.actor_id = nobody;
    alone.seq = 1;
    alone.deps = Vec::new();
    Change::from(alone).hash()
}

/// Two operations of different authors may get the same name here. Automerge
/// does not write the same one twice.
fn rename_operations(operations: &mut [automerge::legacy::Op], rename: impl Fn(&mut OpId)) {
    for operation in operations {
        if let ObjectId::Id(id) = &mut operation.obj {
            rename(id);
        }
        if let Key::Seq(ElementId::Id(id)) = &mut operation.key {
            rename(id);
        }
        let replaced = std::mem::replace(&mut operation.pred, SortedVec::new());
        let renamed = replaced.into_iter().map(|mut id| {
            rename(&mut id);
            id
        });
        operation.pred = renamed.collect::<BTreeSet<_>>().into_iter().collect();
    }
}

/// An author goes on under another name.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Rename {
    first_operation: u64,
    actor: ActorId,
}

/// Renames by the name a change came with. They count for that change and what
/// the same author wrote later. Names that were given here are never looked up
/// again: somebody may have foreseen them.
type Renames = BTreeMap<Name, Rename>;

/// What a change is called after the renames so far.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Name {
    actor: ActorId,
    number: u64,
}

/// A change under its current name. Two of them are the same change if they
/// are equal: one of them may only have been renamed on another device.
#[derive(Debug)]
struct NamedChange {
    name: Name,
    identity: [u8; 32],
}

/// The renames of every change, in the order of the changes.
struct Names {
    /// The new author of a change that lost its name, by position.
    lost: Vec<Renames>,
    /// What counts for a change: the renames of its history and its own.
    renames: Vec<Rc<Renames>>,
}

impl Names {
    fn new(count: usize) -> Self {
        Self {
            lost: vec![Renames::new(); count],
            renames: vec![Rc::default(); count],
        }
    }

    /// Lets every change take over the renames of its history.
    fn apply(&mut self, changes: &[Entry]) -> Vec<NamedChange> {
        let mut named: Vec<NamedChange> = Vec::with_capacity(changes.len());
        for (position, entry) in changes.iter().enumerate() {
            let renames = self.inherit(position, &entry.parents);
            let name = find_name(&entry.change, &renames);
            let mut parents: Vec<_> = entry.parents.iter().map(|at| named[*at].identity).collect();
            parents.sort_unstable();
            let mut identity = Sha256::new();
            identity.update(name.actor.to_bytes());
            identity.update(name.number.to_le_bytes());
            identity.update(entry.fingerprint);
            identity.update(parents.concat());
            named.push(NamedChange {
                name,
                identity: identity.finalize().into(),
            });
            self.renames[position] = renames;
        }
        named
    }

    fn inherit(&self, position: usize, parents: &[usize]) -> Rc<Renames> {
        let own = &self.lost[position];
        let mut inherited = parents.iter().map(|parent| &self.renames[*parent]);
        let first = inherited.next().cloned().unwrap_or_default();
        let others: Vec<_> = inherited.filter(|other| **other != first).collect();
        if others.is_empty() && own.is_empty() {
            return first;
        }
        let mut all = (*first).clone();
        for renames in others {
            all.extend(renames.iter().map(|(name, to)| (name.clone(), to.clone())));
        }
        all.extend(own.clone());
        Rc::new(all)
    }

    /// Gives these changes a new author, the same one on every device.
    fn rename(&mut self, losers: &[usize], changes: &[Entry], named: &[NamedChange]) {
        for position in losers {
            let entry = &changes[*position];
            let name = &named[*position].name;
            let mut author = Sha256::new();
            author.update(AUTHOR_CONTEXT);
            author.update(name.actor.to_bytes());
            author.update(entry.fingerprint);
            let change = &entry.change;
            let rename = Rename {
                first_operation: change.start_op().get(),
                actor: ActorId::from(&author.finalize()[..16]),
            };
            self.lost[*position].insert(original_name(change), rename);
        }
    }
}

fn original_name(change: &Change) -> Name {
    Name {
        actor: change.actor_id().clone(),
        number: change.seq(),
    }
}

fn find_name(change: &Change, renames: &Renames) -> Name {
    let original = original_name(change);
    match renames.range(..=&original).next_back() {
        Some((from, rename)) if from.actor == original.actor => Name {
            actor: rename.actor.clone(),
            number: original.number - from.number + 1,
        },
        _ => original,
    }
}

/// Lets a reference to an operation follow the renames.
fn follow(id: &mut OpId, renames: &Renames) {
    let mut of_author = renames.iter().filter(|(from, _)| from.actor == id.1);
    let last = of_author.rfind(|(_, rename)| rename.first_operation <= id.0);
    if let Some((_, rename)) = last {
        id.1 = rename.actor.clone();
    }
}

/// What decides who keeps a name: the smaller fingerprint, then the identity.
type Claim = (ChangeHash, [u8; 32]);

/// The changes that have to give up their name now.
///
/// Contradictions that build on another one wait: resolving that one may give
/// them a new name or show that they are the same change. If all of them wait
/// for each other, the smallest name goes first.
fn find_losers(changes: &[Entry], named: &[NamedChange]) -> Vec<usize> {
    let mut claims: BTreeMap<&Name, BTreeMap<Claim, Vec<usize>>> = BTreeMap::new();
    for (position, change) in named.iter().enumerate() {
        let claim = (changes[position].fingerprint, change.identity);
        let claims = claims.entry(&change.name).or_default();
        claims.entry(claim).or_default().push(position);
    }
    claims.retain(|_, claims| claims.len() > 1);
    let contested: HashSet<usize> = claims
        .values()
        .flat_map(|claims| claims.values().flatten().copied())
        .collect();
    let mut is_waiting = vec![false; changes.len()];
    for (position, entry) in changes.iter().enumerate() {
        let mut parents = entry.parents.iter();
        is_waiting[position] =
            parents.any(|parent| is_waiting[*parent] || contested.contains(parent));
    }
    let is_first = |claims: &BTreeMap<_, Vec<usize>>| {
        let mut positions = claims.values().flatten();
        positions.all(|position: &usize| !is_waiting[*position])
    };
    let mut next: Vec<_> = claims.values().filter(|claims| is_first(claims)).collect();
    if next.is_empty() {
        next = claims.values().take(1).collect();
    }
    let losers = next.into_iter().flat_map(|claims| claims.values().skip(1));
    losers.flatten().copied().collect()
}

/// The changes under their final names.
fn rewrite(changes: &[Entry], names: &Names) -> Vec<Change> {
    let mut rewritten: Vec<Change> = Vec::with_capacity(changes.len());
    for (entry, renames) in changes.iter().zip(&names.renames) {
        if renames.is_empty() {
            rewritten.push(entry.change.clone());
            continue;
        }
        let mut change = entry.change.decode();
        rename_operations(&mut change.operations, |id| follow(id, renames));
        let name = find_name(&entry.change, renames);
        change.actor_id = name.actor;
        change.seq = name.number;
        change.deps = entry
            .parents
            .iter()
            .map(|at| rewritten[*at].hash())
            .collect();
        change.deps.sort_unstable();
        rewritten.push(Change::from(change));
    }
    rewritten
}

#[cfg(test)]
mod tests {
    use automerge::{ObjId, ObjType, ROOT, ReadDoc, transaction::Transactable};

    use super::*;
    use crate::{area_merge::AreaMerge, household::AreaId};

    /// Draws the same numbers on every run.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, sides: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            usize::try_from(self.0 >> 16).unwrap() % sides
        }

        fn draw_actor(&mut self) -> ActorId {
            let bytes: Vec<u8> = (0..16).map(|_| self.roll(256) as u8).collect();
            ActorId::from(bytes)
        }
    }

    fn area(document: AutoCommit) -> AreaDocument {
        AreaDocument {
            area_id: AreaId::from_bytes([1; 16]),
            document,
        }
    }

    fn merge(one: &AutoCommit, other: &AutoCommit) -> AutoCommit {
        let merged = AreaMerge::run(area(one.clone()), area(other.clone()));
        merged.unwrap().document.document
    }

    fn founded() -> AutoCommit {
        let mut document = AutoCommit::new().with_actor(ActorId::from([1u8; 16]));
        document.put_object(ROOT, "text", ObjType::Text).unwrap();
        document.commit();
        document
    }

    fn with_note(document: &AutoCommit, author: u8, note: &str) -> AutoCommit {
        let mut document = document.clone();
        document.set_actor(ActorId::from([author; 16]));
        document.put(ROOT, note, note).unwrap();
        document.commit();
        document
    }

    fn has(document: &AutoCommit, note: &str) -> bool {
        document.get(ROOT, note).unwrap().is_some()
    }

    /// Whether both have exactly the same history.
    fn is_same(one: &mut AutoCommit, other: &mut AutoCommit) -> bool {
        one.get_heads() == other.get_heads()
    }

    fn text_of(document: &AutoCommit) -> ObjId {
        document.get(ROOT, "text").unwrap().unwrap().1
    }

    #[test]
    fn both_devices_end_up_with_the_same_history() {
        let common = founded();
        let phone = with_note(&with_note(&common, 7, "one"), 2, "milk");
        let laptop = with_note(&with_note(&common, 7, "other"), 3, "bread");
        let mut here = merge(&phone, &laptop);
        let mut there = merge(&laptop, &phone);
        assert!(is_same(&mut here, &mut there));
        for note in ["one", "milk", "other", "bread"] {
            assert!(has(&here, note), "{note}");
        }
        // Nothing more happens afterwards.
        let again = AreaMerge::run(area(here.clone()), area(there)).unwrap();
        assert!(!again.is_repaired);
        let mut again = again.document.document;
        assert!(is_same(&mut again, &mut here));
        let mut loaded = AutoCommit::load(&here.save()).unwrap();
        assert!(is_same(&mut loaded, &mut here));
    }

    #[test]
    fn whatever_builds_on_a_renamed_change_still_finds_it() {
        let common = founded();
        let write = |author: u8, list: &str| {
            let mut document = common.clone();
            document.set_actor(ActorId::from([7u8; 16]));
            let task = document.put_object(ROOT, list, ObjType::Map).unwrap();
            document.put(&task, "title", "draft").unwrap();
            let text = text_of(&document);
            document.splice_text(&text, 0, 0, list).unwrap();
            document.commit();
            // The same writer goes on, then another one changes it.
            document.put(&task, "note", "more").unwrap();
            document.commit();
            document.set_actor(ActorId::from([author; 16]));
            document.put(&task, "title", "done").unwrap();
            document.splice_text(&text, 1, 1, "-").unwrap();
            document.commit();
            document
        };
        let merged = merge(&write(2, "abc"), &write(3, "xyz"));
        for list in ["abc", "xyz"] {
            let titles = merged.get(ROOT, list).unwrap().unwrap().1;
            let read = |key| merged.get_all(&titles, key).unwrap();
            assert_eq!(read("title").len(), 1, "the draft was replaced");
            assert_eq!(read("title")[0].0.as_str(), Some("done"));
            assert_eq!(read("note")[0].0.as_str(), Some("more"));
        }
        let text = merged.text(text_of(&merged)).unwrap();
        assert!(["a-cx-z", "x-za-c"].contains(&text.as_str()), "{text}");
    }

    #[test]
    fn a_third_version_leads_to_the_same_history_in_any_order() {
        let common = founded();
        let versions: Vec<AutoCommit> = (0..3)
            .map(|index| {
                let forged = with_note(&common, 7, &format!("version {index}"));
                with_note(&forged, 10 + index, &format!("note {index}"))
            })
            .collect();
        let mut expected = merge(&merge(&versions[0], &versions[1]), &versions[2]);
        for index in 0..3 {
            assert!(has(&expected, &format!("version {index}")));
            assert!(has(&expected, &format!("note {index}")));
        }
        for [first, second, third] in [[1, 2, 0], [2, 0, 1], [2, 1, 0]] {
            let pair = merge(&versions[first], &versions[second]);
            let mut all = merge(&versions[third], &pair);
            assert!(is_same(&mut all, &mut expected));
            // A device that was off all the time brings nothing new.
            let mut late = merge(&all, &versions[first]);
            assert!(is_same(&mut late, &mut expected));
        }
    }

    #[test]
    fn a_name_that_was_foreseen_is_resolved_as_well() {
        let common = founded();
        let mut one = with_note(&common, 7, "one");
        let mut other = with_note(&common, 7, "other");
        let known: HashSet<ActorId> = authors(&mut one)
            .union(&authors(&mut other))
            .cloned()
            .collect();
        let mut merged = merge(&one, &other);
        let given = authors(&mut merged)
            .difference(&known)
            .next()
            .unwrap()
            .clone();
        // Somebody takes the name in advance, on both sides.
        for forged_side in [true, false] {
            let mut forged = if forged_side {
                one.clone()
            } else {
                other.clone()
            };
            forged.set_actor(given.clone());
            forged.put(ROOT, "taken", true).unwrap();
            forged.commit();
            let rest = if forged_side { &other } else { &one };
            let mut here = merge(&forged, rest);
            let mut there = merge(rest, &forged);
            assert!(is_same(&mut here, &mut there));
            for note in ["one", "other", "taken"] {
                assert!(has(&here, note), "{note}");
            }
        }
    }

    fn authors(document: &mut AutoCommit) -> HashSet<ActorId> {
        let changes = document.get_changes(&[]);
        changes
            .iter()
            .map(|change| change.actor_id().clone())
            .collect()
    }

    #[test]
    fn contradictions_that_wait_for_each_other_are_resolved() {
        let common = founded();
        // Each side builds one contradiction on the other one.
        let one = with_note(&with_note(&common, 7, "a7"), 8, "a8");
        let other = with_note(&with_note(&common, 8, "b8"), 7, "b7");
        let mut here = merge(&one, &other);
        let mut there = merge(&other, &one);
        assert!(is_same(&mut here, &mut there));
        for note in ["a7", "a8", "b7", "b8"] {
            assert!(has(&here, note), "{note}");
        }
    }

    #[test]
    fn a_long_chain_of_contradictions_is_resolved() {
        let write_chain = |side: &str| {
            (0..30).fold(founded(), |document, step| {
                with_note(&document, 100 + step, &format!("{side} {step}"))
            })
        };
        let merged = merge(&write_chain("one"), &write_chain("other"));
        for step in 0..30 {
            assert!(has(&merged, &format!("one {step}")));
            assert!(has(&merged, &format!("other {step}")));
        }
    }

    #[test]
    fn the_same_words_in_another_place_are_told_apart() {
        // The same change twice, on different ground: only the parents differ.
        let common = founded();
        let mut versions = (2..5).map(|author| {
            let ground = with_note(&common, author, "ground");
            with_note(&ground, 7, "same")
        });
        let [one, two, three] = [(); 3].map(|()| versions.next().unwrap());
        let mut here = merge(&merge(&one, &two), &three);
        let mut there = merge(&three, &merge(&two, &one));
        assert!(is_same(&mut here, &mut there));
        assert_eq!(here.get_changes(&[]).len(), 7);
    }

    #[test]
    fn a_change_with_the_same_operation_from_two_authors_can_be_compared() {
        let common = founded();
        // Two devices write the same value in the same step.
        let mut both = with_note(&common, 2, "value");
        both.merge(&mut with_note(&common, 3, "value")).unwrap();
        let one = with_note(&with_note(&both, 7, "value"), 7, "one");
        let other = with_note(&both, 7, "other");
        let merged = merge(&one, &other);
        assert!(has(&merged, "one") && has(&merged, "other"));
    }

    #[test]
    fn devices_find_together_whatever_one_of_them_forges() {
        for seed in 1..=25 {
            Neighborhood::new(seed).run();
        }
    }

    /// Honest devices that sync by chance, and a forger among them.
    struct Neighborhood {
        dice: Dice,
        devices: Vec<AutoCommit>,
        notes: Vec<String>,
    }

    impl Neighborhood {
        fn new(seed: u64) -> Self {
            let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let count = 2 + dice.roll(3);
            Self {
                devices: (0..count).map(|_| founded().fork()).collect(),
                notes: Vec::new(),
                dice,
            }
        }

        fn run(mut self) {
            for step in 0..40 {
                let device = self.dice.roll(self.devices.len());
                match self.dice.roll(6) {
                    0..=2 => self.write(device, step),
                    3 | 4 => {
                        let other = self.dice.roll(self.devices.len());
                        self.sync(device, other);
                    }
                    _ => self.forge(device, step),
                }
            }
            let last = self.devices.len() - 1;
            for device in (0..last).chain((0..last).rev()) {
                self.sync(device, device + 1);
            }
            let mut first = self.devices[0].clone();
            for device in &mut self.devices {
                assert!(is_same(device, &mut first));
            }
            let text = first.text(text_of(&first)).unwrap();
            for note in &self.notes {
                assert!(has(&first, note), "{note}");
                assert!(text.contains(note), "{note} in {text}");
            }
        }

        fn write(&mut self, device: usize, step: usize) {
            let actor = self.dice.draw_actor();
            let document = &mut self.devices[device];
            document.set_actor(actor);
            let note = format!("<{step}>");
            document.put(ROOT, &note, true).unwrap();
            let text = text_of(document);
            document.splice_text(&text, 0, 0, &note).unwrap();
            document.commit();
            self.notes.push(note);
        }

        fn sync(&mut self, one: usize, other: usize) {
            let here = merge(&self.devices[one], &self.devices[other]);
            let there = merge(&self.devices[other], &self.devices[one]);
            self.devices[one] = here;
            self.devices[other] = there;
            let [mut here, mut there] = [one, other].map(|at| self.devices[at].clone());
            assert!(is_same(&mut here, &mut there));
        }

        /// Another version of a change somebody else wrote.
        fn forge(&mut self, device: usize, step: usize) {
            let mut document = self.devices[device].clone();
            let mut changes = document.get_changes(&[]);
            changes.retain(|change| !change.deps().is_empty());
            if changes.is_empty() {
                return;
            }
            let change = &changes[self.dice.roll(changes.len())];
            let mut forged = document.fork_at(change.deps()).unwrap();
            forged.set_actor(change.actor_id().clone());
            for _ in 0..=self.dice.roll(2) {
                forged.put(ROOT, "forged", step as i64).unwrap();
                forged.commit();
            }
            let victim = self.dice.roll(self.devices.len());
            self.devices[victim] = merge(&self.devices[victim], &forged);
        }
    }
}
