//! The reference meaning of the snapshots a walk reaches: `Ref(S, p)`,
//! what the reference interpreter of `sequences` answers at path p for the
//! inputs of snapshot S, with one reference kept for each distinct inputs;
//! what a fresh reference resolves and answers for a demand, and the boxes
//! it makes; and what a demand opened on an edited snapshot must work out
//! again, by what the snapshot it was edited from kept and read. Each
//! purpose has references of its own, since asking a reference one thing
//! answers more paths in it.

use std::collections::{BTreeMap, BTreeSet};
use std::iter;

use reify_eval_core::{KindId, Read};

use crate::sequences::answer_reads::agrees;
use crate::sequences::design::{Decl, Inputs, Key, ModelPath};
use crate::sequences::expected::{Expect, Expected, Out};
use crate::sequences::reference::Reference;
use crate::sequences::seen::Seen;

#[derive(Default)]
pub struct Meaning {
    answering: BTreeMap<Inputs, Reference>,
    declaring: BTreeMap<Inputs, Reference>,
    fresh: BTreeMap<Inputs, BTreeMap<BTreeSet<ModelPath>, Fresh>>,
}

/// A fresh reference that has answered a demand, the paths it answered,
/// the kind of each node among them, and the volume of each box it made,
/// by the path that answered it.
struct Fresh {
    reference: Reference,
    answered: BTreeSet<ModelPath>,
    nodes: BTreeMap<ModelPath, KindId>,
    boxes: BTreeMap<ModelPath, i64>,
}

impl Fresh {
    fn answering(inputs: &Inputs, demand: &BTreeSet<ModelPath>) -> Self {
        let mut reference = Reference::new(inputs.clone());
        for path in demand {
            answered(&mut reference, path);
        }
        let answered_paths: BTreeSet<ModelPath> = reference.paths_answered().cloned().collect();
        let mut boxes = BTreeMap::new();
        for path in &answered_paths {
            if let Expect::Value(Out::Shape { volume }) = answered(&mut reference, path).outcome {
                boxes.insert(path.clone(), volume);
            }
        }
        let declared = answered_paths.iter().filter_map(|path| {
            let decl = reference.declared(path)?;
            Some((path.clone(), decl.kind.id()))
        });
        Self {
            nodes: declared.collect(),
            reference,
            answered: answered_paths,
            boxes,
        }
    }
}

/// What a demand opened on a snapshot S' edited from S must work out
/// again, where it inherits what the live requests on S demand and read
/// (the sets of P8): I, the paths those requests keep that the demand
/// reaches through what S read; C', the paths a fresh reference of S'
/// answers for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rework {
    /// I.
    pub reached: BTreeSet<ModelPath>,
    /// C' less I: paths the demand needs that S kept none of on its way.
    pub unreached: BTreeSet<ModelPath>,
    /// The paths of I and C' one of whose direct reads in S differs in
    /// S': an input it read, the answer of a node it read, its own
    /// declaration, or that of a declarer it read a passed binding through.
    pub changed: BTreeSet<ModelPath>,
    /// The paths of I that read an input that differs in S', directly or
    /// through other paths of I.
    pub downstream: BTreeSet<ModelPath>,
    /// Whether the live requests on S keep every path the demand names.
    pub demand_kept: bool,
}

impl Rework {
    /// The most paths a core may resolve answering the demand, from rest:
    /// each it needs and did not reach, and each it reached whose reads
    /// changed.
    pub fn bound(&self) -> u64 {
        let paths = self.unreached.len() + self.changed.len();
        u64::try_from(paths).expect("a count fits u64")
    }

    /// Whether the live requests on S keep each path the demand names and
    /// nothing it reaches read anything that changed: no work is due.
    pub fn nothing_changed(&self) -> bool {
        self.demand_kept && self.changed.is_empty()
    }
}

/// What the node at a path read in a reference: the inputs it named, a
/// root's own included; the nodes it read; the declarers it read passed
/// bindings through; and its parent, whose answer declares it.
struct Reads {
    inputs: Vec<Key>,
    nodes: Vec<ModelPath>,
    declarers: Vec<ModelPath>,
    parent: Option<ModelPath>,
}

impl Reads {
    fn of(reference: &Reference, path: &ModelPath) -> Self {
        let root = path.parent().is_none();
        let own = root.then(|| Key::Root(path.root.clone()));
        let named = reference.inputs_read_by(path).cloned();
        let nodes = reference.reached_by(path).iter().map(|read| read.path());
        Self {
            inputs: own.into_iter().chain(named).collect(),
            nodes: nodes.cloned().collect(),
            declarers: reference.read_through_by(path).cloned().collect(),
            parent: path.parent().map(|(parent, _)| parent),
        }
    }

    /// Every path it read: the nodes, the declarers and the parent.
    fn paths(&self) -> impl Iterator<Item = &ModelPath> {
        let read = self.nodes.iter().chain(&self.declarers);
        read.chain(&self.parent)
    }
}

impl Meaning {
    /// `Ref(S, p)`: what the reference interpreter answers at `path` for
    /// `inputs`, as an answer is seen.
    pub fn answer(&mut self, inputs: &Inputs, path: &ModelPath) -> Seen {
        if !self.answering.contains_key(inputs) {
            let reference = Reference::new(inputs.clone());
            self.answering.insert(inputs.clone(), reference);
        }
        let reference = self.answering.get_mut(inputs).expect("kept above");
        Seen::of_expected(&answered(reference, path).outcome)
    }

    /// Whether `told`, what `Core::reads` gave at the answer at `path` for
    /// `inputs`, agrees with the record of what its node read in the
    /// reference that answers there (`answer_reads::agrees`); that record
    /// where it does not.
    pub fn reads_agree(
        &mut self,
        inputs: &Inputs,
        path: &ModelPath,
        told: &[Read],
    ) -> Result<(), Vec<Read>> {
        let _worked_out = self.answer(inputs, path);
        let reference = &self.answering[inputs];
        match agrees(told, reference, path) {
            true => Ok(()),
            false => Err(reference.reads_of(path).to_vec()),
        }
    }

    /// How many paths a fresh reference resolves answering `demand` for
    /// `inputs` (`Reference::paths_resolved`).
    pub fn resolved_answering(&mut self, inputs: &Inputs, demand: &[ModelPath]) -> u64 {
        let resolved = self.fresh(inputs, demand).reference.paths_resolved();
        u64::try_from(resolved).expect("a count fits u64")
    }

    /// The paths a fresh reference answers for `inputs` answering each of
    /// `demanded` (`Reference::paths_answered`).
    pub fn answered_for<'a>(
        &mut self,
        inputs: &Inputs,
        demanded: impl IntoIterator<Item = &'a ModelPath>,
    ) -> &BTreeSet<ModelPath> {
        &self.fresh(inputs, demanded).answered
    }

    /// Every path read, as a node or through a declarer it read a passed
    /// binding through, by a path a fresh reference answers for `inputs`
    /// answering each of `demanded`: what those answers, kept, keep by
    /// their reads alone.
    pub fn read_by_answered<'a>(
        &mut self,
        inputs: &Inputs,
        demanded: impl IntoIterator<Item = &'a ModelPath>,
    ) -> BTreeSet<ModelPath> {
        let fresh = self.fresh(inputs, demanded);
        let read = fresh.answered.iter().flat_map(|path| {
            let reads = Reads::of(&fresh.reference, path);
            reads.nodes.into_iter().chain(reads.declarers)
        });
        read.collect()
    }

    /// The kind of each node a fresh reference answers for `inputs`
    /// answering each of `demanded`, by its path: the paths of
    /// `answered_for` at which a node is declared.
    pub fn nodes_answered<'a>(
        &mut self,
        inputs: &Inputs,
        demanded: impl IntoIterator<Item = &'a ModelPath>,
    ) -> &BTreeMap<ModelPath, KindId> {
        &self.fresh(inputs, demanded).nodes
    }

    /// The volume of each box a fresh reference makes for `inputs`
    /// answering each of `demanded`, by the path that answers it.
    pub fn boxes_for<'a>(
        &mut self,
        inputs: &Inputs,
        demanded: impl IntoIterator<Item = &'a ModelPath>,
    ) -> &BTreeMap<ModelPath, i64> {
        &self.fresh(inputs, demanded).boxes
    }

    /// What `demand`, opened on `edited`, a snapshot edited from `source`,
    /// must work out again, where the live requests on `source` demand
    /// `kept_by`.
    pub fn rework(
        &mut self,
        source: &Inputs,
        kept_by: &BTreeSet<ModelPath>,
        edited: &Inputs,
        demand: &[ModelPath],
    ) -> Rework {
        let kept = self.fresh(source, kept_by);
        let demand_kept = demand.iter().all(|path| kept.answered.contains(path));
        let starts = demand.iter().filter(|path| kept.answered.contains(*path));
        let reached = reachable(&kept.reference, &kept.answered, starts);
        let reads: BTreeMap<ModelPath, Reads> = reached
            .iter()
            .map(|path| (path.clone(), Reads::of(&kept.reference, path)))
            .collect();
        let needed = self.fresh(edited, demand).answered.clone();
        let both = reads.iter().filter(|(path, _)| needed.contains(*path));
        let mut changed = BTreeSet::new();
        for (path, read) in both {
            if self.reads_differ(source, edited, path, read) {
                changed.insert(path.clone());
            }
        }
        Rework {
            unreached: needed.difference(&reached).cloned().collect(),
            changed,
            downstream: downstream(&reads, &inputs_changed(source, edited)),
            demand_kept,
            reached,
        }
    }

    /// Whether what the node at `path` read in `source`, `read`, differs
    /// in `edited`.
    fn reads_differ(
        &mut self,
        source: &Inputs,
        edited: &Inputs,
        path: &ModelPath,
        read: &Reads,
    ) -> bool {
        let input_differs = read
            .inputs
            .iter()
            .any(|key| source.get(key) != edited.get(key));
        if input_differs {
            return true;
        }
        let mut nodes = read.nodes.iter();
        if nodes.any(|node| self.answer(source, node) != self.answer(edited, node)) {
            return true;
        }
        let mut declared = iter::once(path).chain(&read.declarers);
        declared.any(|place| self.declaration(source, place) != self.declaration(edited, place))
    }

    /// The declaration of the node at `path` for `inputs`, if one is
    /// declared there.
    fn declaration(&mut self, inputs: &Inputs, path: &ModelPath) -> Option<Decl> {
        if !self.declaring.contains_key(inputs) {
            let reference = Reference::new(inputs.clone());
            self.declaring.insert(inputs.clone(), reference);
        }
        let reference = self.declaring.get_mut(inputs).expect("kept above");
        reference
            .declaration_at(path)
            .unwrap_or_else(|invalid| panic!("a family's design declares within i64: {invalid:?}"))
    }

    fn fresh<'a>(
        &mut self,
        inputs: &Inputs,
        demanded: impl IntoIterator<Item = &'a ModelPath>,
    ) -> &Fresh {
        if !self.fresh.contains_key(inputs) {
            self.fresh.insert(inputs.clone(), BTreeMap::new());
        }
        let by_demand = self.fresh.get_mut(inputs).expect("kept above");
        let demand = demanded.into_iter().cloned().collect();
        by_demand
            .entry(demand)
            .or_insert_with_key(|demand| Fresh::answering(inputs, demand))
    }
}

/// The paths of `kept` reachable from `starts` through what each read in
/// `reference`.
fn reachable<'a>(
    reference: &Reference,
    kept: &BTreeSet<ModelPath>,
    starts: impl Iterator<Item = &'a ModelPath>,
) -> BTreeSet<ModelPath> {
    let mut reached = BTreeSet::new();
    let mut next: Vec<ModelPath> = starts.cloned().collect();
    while let Some(path) = next.pop() {
        if kept.contains(&path) && reached.insert(path.clone()) {
            next.extend(Reads::of(reference, &path).paths().cloned());
        }
    }
    reached
}

/// The keys at which `source` and `edited` hold different inputs.
fn inputs_changed(source: &Inputs, edited: &Inputs) -> BTreeSet<Key> {
    let keys = source.keys().chain(edited.keys());
    let changed = keys.filter(|key| source.get(*key) != edited.get(*key));
    changed.cloned().collect()
}

/// The paths of `reads` that read an input of `changed`, directly or
/// through other paths of `reads`.
fn downstream(reads: &BTreeMap<ModelPath, Reads>, changed: &BTreeSet<Key>) -> BTreeSet<ModelPath> {
    let mut downstream = BTreeSet::new();
    loop {
        let reads_changed = |read: &Reads| {
            let input = read.inputs.iter().any(|key| changed.contains(key));
            input || read.paths().any(|path| downstream.contains(path))
        };
        let more: Vec<ModelPath> = reads
            .iter()
            .filter(|(path, read)| !downstream.contains(*path) && reads_changed(read))
            .map(|(path, _)| path.clone())
            .collect();
        if more.is_empty() {
            return downstream;
        }
        downstream.extend(more);
    }
}

/// What `reference` answers at `path`.
///
/// # Panics
///
/// Where the answer is past i64: a family's design keeps every answer
/// within it.
fn answered(reference: &mut Reference, path: &ModelPath) -> Expected {
    reference
        .answer(path)
        .unwrap_or_else(|invalid| panic!("a family's design answers within i64, but {invalid:?}"))
}

mod tests {
    use std::collections::BTreeSet;

    use super::Meaning;
    use crate::sequences::design::{Inputs, ModelPath, index, int, named, path, step};
    use crate::sequences::seen::Seen;
    use crate::snapshot_function::families::{
        a_picker_leaving_a_costly_arm, two_cells_one_reading_the_other,
    };
    use crate::snapshot_function::family::Family;

    #[test]
    fn the_meaning_of_a_path_is_the_reference_s_answer_for_the_snapshot_s_inputs() {
        let family = two_cells_one_reading_the_other();
        let mut meaning = Meaning::default();
        let y = path("top", [step("y")]);
        let a = int(1);
        assert_eq!(family.inputs.get(&named("a")), Some(&a));
        assert_eq!(meaning.answer(&family.inputs, &y), Seen::Int(11));
        let edited = family.edited(&family.inputs, family.edit_ids().next().expect("an edit"));
        assert_eq!(meaning.answer(&edited, &y), Seen::Int(12));
    }

    #[test]
    fn a_fresh_reference_resolves_the_root_and_each_path_a_demand_reads() {
        let family = two_cells_one_reading_the_other();
        let mut meaning = Meaning::default();
        let (x, y) = (path("top", [step("x")]), path("top", [step("y")]));
        assert_eq!(meaning.resolved_answering(&family.inputs, &[]), 0);
        assert_eq!(
            meaning.resolved_answering(&family.inputs, std::slice::from_ref(&x)),
            2
        );
        assert_eq!(
            meaning.resolved_answering(&family.inputs, std::slice::from_ref(&y)),
            3
        );
        let answered = meaning.answered_for(&family.inputs, [&y]);
        assert!(
            answered.contains(&x) && answered.contains(&y),
            "{answered:?}"
        );
    }

    fn member(name: &str) -> ModelPath {
        path("top", [step(name)])
    }

    fn members(names: &[&str]) -> BTreeSet<ModelPath> {
        names.iter().map(|name| member(name)).collect()
    }

    fn arm(at: u64) -> ModelPath {
        path("top", [step("arms"), index(at)])
    }

    /// `family`'s initial inputs edited by its edit under `label`.
    fn edited_by(family: &Family, label: &str) -> Inputs {
        family.edited(&family.inputs, family.edit_labelled(label))
    }

    #[test]
    fn a_demand_its_source_never_kept_reaches_nothing_and_needs_every_path_it_reads() {
        let family = two_cells_one_reading_the_other();
        let edited = edited_by(&family, "u := 1");
        let mut meaning = Meaning::default();
        let rework = meaning.rework(&family.inputs, &members(&["x"]), &edited, &[member("y")]);
        assert!(rework.reached.is_empty(), "{rework:?}");
        let mut needed = members(&["x", "y"]);
        needed.insert(path("top", []));
        assert_eq!(rework.unreached, needed);
        assert_eq!(rework.bound(), 3);
        assert!(!rework.nothing_changed());
    }

    #[test]
    fn a_picker_turned_to_another_arm_is_changed_and_the_arm_it_left_is_not_reworked() {
        let family = a_picker_leaving_a_costly_arm();
        let edited = edited_by(&family, "d := 1 and bs := 3");
        let mut meaning = Meaning::default();
        let r = member("r");
        let kept_by = members(&["r"]);
        let rework = meaning.rework(&family.inputs, &kept_by, &edited, &[r]);
        assert!(rework.reached.contains(&arm(0)), "{rework:?}");
        assert_eq!(rework.changed, members(&["f", "r"]));
        assert_eq!(rework.unreached, BTreeSet::from([arm(1)]));
        assert_eq!(rework.bound(), 3);
        assert_eq!(rework.downstream, [member("f"), member("r"), arm(0)].into());
    }

    #[test]
    fn an_edit_nothing_kept_read_leaves_nothing_to_rework() {
        let family = a_picker_leaving_a_costly_arm();
        let edited = edited_by(&family, "u := 1");
        let mut meaning = Meaning::default();
        let kept_by = members(&["r"]);
        let rework = meaning.rework(&family.inputs, &kept_by, &edited, &[member("r")]);
        assert!(rework.nothing_changed(), "{rework:?}");
        assert_eq!(rework.bound(), 0);
        assert!(rework.downstream.is_empty());
    }
}
