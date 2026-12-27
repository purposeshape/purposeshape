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

use reify_eval_core::{Kind, KindId, Read};

use crate::sequences::answer_reads::agrees;
use crate::sequences::design::{Decl, Inputs, Key, ModelPath};
use crate::sequences::expected::{Expect, Expected, Out};
use crate::sequences::reference::Reference;
use crate::sequences::seen::Seen;
use crate::toy::{Dies, Measure, NondetShape, Shape, Solve};

#[derive(Default)]
pub struct Meaning {
    answering: BTreeMap<Inputs, Reference>,
    declaring: BTreeMap<Inputs, Reference>,
    fresh: BTreeMap<Inputs, BTreeMap<BTreeSet<ModelPath>, Fresh>>,
    /// What `excusable` gave, by what it was asked: a walk's sessions open
    /// the same demands on the same snapshots again and again.
    excused: BTreeMap<ExcusedFor, Excusable>,
}

/// What `Meaning::excusable` is asked: the sources, what the live
/// requests demand, the edited snapshot and the demand.
type ExcusedFor = (Vec<Inputs>, BTreeSet<ModelPath>, Inputs, Vec<ModelPath>);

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

/// What the rule's stated exception (contract 4.4) may excuse the core
/// for, after a demand opened on a snapshot S' edited from S, as the
/// reference bounds it (PRD docs/prds/evaluation-core-one-cheap-look.md,
/// section 8). It rests on K, the kept nodes that read something changed.
/// A node is kept if the demand reaches it through what S read, as in I
/// (`Rework::reached`), which is what is kept when the walk starts,
/// `kept::take_over` having let go what only S's demand kept; or through
/// what a snapshot S was edited from read, on the way, since an index
/// whose walk had not ended still holds that snapshot's entries. It is in
/// K if one of its direct reads there differs in S' from any of them, or
/// its answer does: a view-opener's trials' reads are not among its own
/// (`Reference::reads_of`), and the core's entry reads what its views read
/// outside them. Only a node of K can have a cheap part, wait, and be
/// wanted again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Excusable {
    /// The nodes of K by kind: the most bodies of a kind that may be
    /// dropped for want of a demanded path (R3), each node's once.
    bodies: BTreeMap<KindId, u64>,
    /// The nodes of K by kind that a fresh reference of S' does not answer
    /// for the demand, of a kind whose body can run to its end with no
    /// costly step (`always_costly`): the most results of a kind a cheap
    /// part may file for nobody (R4, R1). A body that made a box, called
    /// the kernel or started trials filed no cheap part's result.
    filed: BTreeMap<KindId, u64>,
    /// In paths (P8): each node of K once, for its cheap part's resolution
    /// or its second one, with each path it reads in S' outside I, which
    /// its cheap part may resolve and a demanded reader resolve again.
    paths: u64,
}

impl Excusable {
    /// The most bodies of `kind` that may be dropped for want of a
    /// demanded path.
    pub fn bodies_of(&self, kind: KindId) -> u64 {
        self.bodies.get(&kind).copied().unwrap_or(0)
    }

    /// The most results of `kind` that cheap parts may file for nobody.
    pub fn filed_of(&self, kind: KindId) -> u64 {
        self.filed.get(&kind).copied().unwrap_or(0)
    }

    /// The most paths the stated exception may resolve.
    pub fn paths(&self) -> u64 {
        self.paths
    }

    /// This and `other`, for two demands opened one after the other.
    pub fn add(&mut self, other: &Excusable) {
        for (kind, bodies) in &other.bodies {
            *self.bodies.entry(*kind).or_default() += bodies;
        }
        for (kind, filed) in &other.filed {
            *self.filed.entry(*kind).or_default() += filed;
        }
        self.paths += other.paths;
    }
}

/// Whether every body of `kind` takes a costly step (contract 4.4) before
/// it can file a result: a section (a shape's box, a measure's or dies'
/// kernel call) or the start of its trials' bodies (a solve). Such a
/// body's result is never a cheap part's.
fn always_costly(kind: KindId) -> bool {
    let costly = [Shape::ID, NondetShape::ID, Measure::ID, Dies::ID, Solve::ID];
    costly.contains(&kind)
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
        let (_, expected) = self.answering_at(inputs, path);
        Seen::of_expected(&expected.outcome)
    }

    /// The reference kept for answering `inputs`, once it has answered at
    /// `path`, with what it answered there. What a reference records of
    /// the reads at a path is there only once it has answered there, so a
    /// caller that reads those records takes the reference from here.
    fn answering_at(&mut self, inputs: &Inputs, path: &ModelPath) -> (&Reference, Expected) {
        if !self.answering.contains_key(inputs) {
            let reference = Reference::new(inputs.clone());
            self.answering.insert(inputs.clone(), reference);
        }
        let reference = self.answering.get_mut(inputs).expect("kept above");
        let expected = answered(reference, path);
        (&*reference, expected)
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
        let (reference, _) = self.answering_at(inputs, path);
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

    /// What the stated exception may excuse after `demand`, opened on
    /// `edited`, a snapshot edited from `sources[0]`, where the live
    /// requests on it demand `kept_by` and each later one of `sources` is
    /// the snapshot the one before it was edited from (`Excusable`).
    pub fn excusable(
        &mut self,
        sources: &[&Inputs],
        kept_by: &BTreeSet<ModelPath>,
        edited: &Inputs,
        demand: &[ModelPath],
    ) -> Excusable {
        let asked: ExcusedFor = (
            sources.iter().map(|from| (*from).clone()).collect(),
            kept_by.clone(),
            edited.clone(),
            demand.to_vec(),
        );
        if let Some(excused) = self.excused.get(&asked) {
            return excused.clone();
        }
        let excused = self.work_out_excusable(sources, kept_by, edited, demand);
        self.excused.insert(asked, excused.clone());
        excused
    }

    /// `excusable`, worked out.
    fn work_out_excusable(
        &mut self,
        sources: &[&Inputs],
        kept_by: &BTreeSet<ModelPath>,
        edited: &Inputs,
        demand: &[ModelPath],
    ) -> Excusable {
        let source = sources[0];
        let keepers: BTreeSet<ModelPath> = kept_by.iter().chain(demand).cloned().collect();
        let mut reads: BTreeMap<ModelPath, Reads> = BTreeMap::new();
        for from in sources {
            let kept = self.fresh(from, &keepers);
            let starts = demand.iter().filter(|path| kept.answered.contains(*path));
            for path in reachable(&kept.reference, &kept.answered, starts) {
                let read = Reads::of(&kept.reference, &path);
                reads.entry(path).or_insert(read);
            }
        }
        let reached: BTreeSet<ModelPath> = reads.keys().cloned().collect();
        let needed = self.fresh(edited, demand).answered.clone();
        let mut excusable = Excusable::default();
        for (path, read) in &reads {
            let changed = sources.iter().any(|from| {
                self.reads_differ(from, edited, path, read)
                    || self.answer(from, path) != self.answer(edited, path)
            });
            if !changed {
                continue;
            }
            let declared = self.declaration(edited, path);
            let declared = declared.or_else(|| self.declaration(source, path));
            if let Some(decl) = declared {
                let kind = decl.kind.id();
                *excusable.bodies.entry(kind).or_default() += 1;
                if !needed.contains(path) && !always_costly(kind) {
                    *excusable.filed.entry(kind).or_default() += 1;
                }
            }
            let (answering_edited, _) = self.answering_at(edited, path);
            let in_edited = Reads::of(answering_edited, path);
            let outside: BTreeSet<&ModelPath> = in_edited
                .paths()
                .filter(|read| !reached.contains(*read))
                .collect();
            let outside = u64::try_from(outside.len()).expect("a count fits u64");
            excusable.paths += 1 + outside;
        }
        excusable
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

    use reify_eval_core::{Kind, KindId};

    use super::Meaning;
    use crate::sequences::design::{Inputs, ModelPath, index, int, named, path, step};
    use crate::sequences::seen::Seen;
    use crate::snapshot_function::families::{
        a_picker_leaving_a_costly_arm, a_picker_leaving_an_arm_two_reads_over_a_shape,
        two_cells_apart, two_cells_one_reading_the_other,
    };
    use crate::snapshot_function::family::Family;
    use crate::toy::{Cell, Measure, Shape};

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

    /// What `excusable` gives for the demand `demand`, opened on what
    /// `family`'s edit under `label` makes of its initial inputs, where the
    /// live requests there demand `kept_by`: the most bodies of each of
    /// `kinds` that may be dropped, the most results of each that cheap
    /// parts may file for nobody, and the most paths.
    fn excused(
        family: &Family,
        label: &str,
        kept_by: &[&str],
        demand: &[&str],
        kinds: &[KindId],
    ) -> (Vec<u64>, Vec<u64>, u64) {
        let edited = edited_by(family, label);
        let demand: Vec<ModelPath> = demand.iter().map(|name| member(name)).collect();
        let mut meaning = Meaning::default();
        let kept_by = members(kept_by);
        let excusable = meaning.excusable(&[&family.inputs], &kept_by, &edited, &demand);
        let bodies = kinds.iter().map(|kind| excusable.bodies_of(*kind));
        let filed = kinds.iter().map(|kind| excusable.filed_of(*kind));
        (bodies.collect(), filed.collect(), excusable.paths())
    }

    /// The bound section 8 item (3) rests on, pinned on its own rather
    /// than through the checks that read it: each kept node the demand
    /// reaches whose read changed is one body and one path. In "two cells,
    /// one reading the other", a := 2 changes the input x reads, and so
    /// x's answer, which y reads.
    #[test]
    fn each_node_the_demand_reaches_whose_read_changed_is_one_body_and_one_path() {
        let family = two_cells_one_reading_the_other();
        let cells = [Cell::ID];
        let x_alone = excused(&family, "a := 2", &["y"], &["x"], &cells);
        assert_eq!(x_alone, (vec![1], vec![0], 1), "x alone");
        let x_and_y = excused(&family, "a := 2", &["y"], &["y"], &cells);
        assert_eq!(x_and_y, (vec![2], vec![0], 2), "x and y");
    }

    /// A kept node none of whose reads changed gives nothing. In "two
    /// cells apart", a := 2 changes what x reads and nothing y reads, and
    /// u := 1 changes nothing any node reads.
    #[test]
    fn a_kept_node_whose_reads_did_not_change_gives_nothing() {
        let family = two_cells_apart();
        let (both, cells) = (["x", "y"], [Cell::ID]);
        let x_not_y = excused(&family, "a := 2", &both, &both, &cells);
        assert_eq!(x_not_y, (vec![1], vec![0], 1), "x, not y");
        let nothing = excused(&family, "u := 1", &both, &both, &cells);
        assert_eq!(nothing, (vec![0], vec![0], 0), "nothing read changed");
    }

    /// A node that only what the live requests demand keeps gives nothing
    /// (Finding 2 put to Leo on 2026-12-17: no allowance for the nodes the
    /// new demand does not keep): K is reached from the demand opened,
    /// never from the live requests' demand. In "two cells apart" they
    /// demand x and y, a := 2 changes what x reads, and the demand opened
    /// is y alone, whose reads did not change.
    #[test]
    fn a_node_only_the_live_requests_keep_gives_nothing() {
        let family = two_cells_apart();
        let excused = excused(&family, "a := 2", &["x", "y"], &["y"], &[Cell::ID]);
        assert_eq!(excused, (vec![0], vec![0], 0));
    }

    /// Of the nodes of K, only one that a fresh reference of the edited
    /// snapshot does not answer for the demand, of a kind whose body can
    /// end with no costly step, may file a cheap part's result for nobody.
    /// In "a picker leaving an arm two reads over a shape", d := 1 and
    /// bs := 3 turn r from arms/[0] to arms/[1]. The cells f, r and
    /// arms/[0], the measure mid and the shape box are all of K. Only
    /// arms/[0], the cell r has left, may file for nobody: f and r are
    /// needed, and mid and box always take a costly step. Each is one
    /// path, and r reads arms/[1], which the source did not read, one more.
    #[test]
    fn only_a_cheap_node_the_edited_snapshot_does_not_need_may_file_for_nobody() {
        let family = a_picker_leaving_an_arm_two_reads_over_a_shape();
        let kinds = [Cell::ID, Measure::ID, Shape::ID];
        let label = "d := 1 and bs := 3";
        let (bodies, filed, paths) = excused(&family, label, &["r"], &["r"], &kinds);
        assert_eq!(bodies, [3, 1, 1], "f, r and arms/[0]; mid; box");
        assert_eq!(filed, [1, 0, 0], "arms/[0] alone");
        assert_eq!(paths, 6, "five nodes, and arms/[1] once more");
    }
}
