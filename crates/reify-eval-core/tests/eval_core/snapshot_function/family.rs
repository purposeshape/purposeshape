//! A family of snapshots of one small design, in the model of
//! `sequences::design`: the inputs of its initial snapshot, the edits a
//! host may make and the demands it may ask, each under a label, the paths
//! the closing probe compares, what its design holds, and what it says of
//! its work: which nodes are one computation, which rules of `runs` are
//! asserted on it, and how many solve bodies an edit starts. A snapshot
//! is its inputs. The snapshots a session made are numbered in the order
//! made, the initial one first, and each is said in words by the edits that
//! first made it from the initial one.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use reify_eval_core::{KindId, Link, Path, StepKey};

use crate::sequences::design::{Bind, Decl, Inputs, Key, ModelPath, ToyKind, Val};

#[derive(Clone)]
pub struct Family {
    pub name: &'static str,
    /// The inputs of the initial snapshot.
    pub inputs: Inputs,
    pub edits: Vec<Edit>,
    pub demands: Vec<Demand>,
    /// Every path the closing probe compares, demanded or not.
    pub compared: Vec<ModelPath>,
    pub design: Design,
    /// The groups of nodes that are one computation in every snapshot the
    /// family can reach, or across its snapshots.
    pub one_computation: Vec<OneComputation>,
    /// The rules of `runs` asserted on the family; the others are counted.
    pub asserted: BTreeSet<Rule>,
    /// For each edit of a family with a solve, how many solve bodies start
    /// when the solve is asked again on a snapshot the edit makes (R7).
    pub solve_runs: BTreeMap<EditId, u64>,
}

/// A rule of the work checks of `runs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rule {
    /// A fresh evaluation runs a body for each node the reference works
    /// out, one per computation.
    R0,
    /// Nothing is filed that no fresh evaluation of a held demand files.
    R1,
    /// Every body that completes files a result of its own.
    R2,
    /// No run is lost while the host has taken no demand away.
    R3,
    /// Exactly the bodies fresh evaluations need, each once.
    R4,
    /// Nothing wanted, nothing done.
    R5,
    /// A box is made once per stretch of need.
    R6,
    /// A solve runs as often as its family says.
    R7,
}

impl Rule {
    pub const ALL: [Rule; 8] = [
        Rule::R0,
        Rule::R1,
        Rule::R2,
        Rule::R3,
        Rule::R4,
        Rule::R5,
        Rule::R6,
        Rule::R7,
    ];
}

/// Nodes that are one computation: equal kinds reading equal contents. A
/// group of one path is a node that is one computation with itself on
/// another snapshot.
#[derive(Debug, Clone)]
pub struct OneComputation {
    pub paths: Vec<ModelPath>,
    pub kind: KindId,
    pub sort: Sort,
}

/// How the nodes of one computation come to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    /// They read the same places: the second lookup joins or follows the
    /// first run, and one body runs.
    Joining,
    /// Two of them can be bodies at once: twins, one reading the other and
    /// asked for the reader first; passers, whose equal reads resolve to
    /// places answered at different times; or as the family says.
    MayRunTogether,
}

/// What a family's design holds, which decides how far its walks are
/// judged on budgets and on work done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Design {
    /// A call, a view-opener, a ring, or an edit of a limit setting: what
    /// a fresh reference resolves for a demand is not what a core must, so
    /// the budget rules that need it and the work checks are not applied.
    NotPlain,
    /// Only cells, scopes, guards, collections, shapes and measures, with a
    /// node a reader can leave more than one read below that reader. The
    /// core spares only what a reader that leaves reads directly, so the
    /// boxes no demand needed are counted and no work is judged.
    PlainWithADeepBranch,
    /// Plain, and no node a reader can leave lies more than one read below
    /// that reader: the work checks judge its walks.
    Plain,
}

impl Design {
    pub fn is_plain(self) -> bool {
        self != Design::NotPlain
    }
}

/// Input changes under a label; a value of none removes the input.
#[derive(Clone)]
pub struct Edit {
    pub label: &'static str,
    pub changes: Vec<(Key, Option<Val>)>,
}

/// Paths under a label; there may be none.
#[derive(Clone)]
pub struct Demand {
    pub label: &'static str,
    pub paths: Vec<ModelPath>,
}

/// One of a family's edits, by its place in the family's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EditId(pub usize);

/// One of a family's demands, by its place in the family's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DemandId(pub usize);

/// What a request demands: one of the family's demands, or, for a request
/// of the closing probe, every compared path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Asks {
    Demand(DemandId),
    EveryComparedPath,
}

/// A snapshot a session made, by its place in the order made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SnapshotNo(pub usize);

impl fmt::Display for SnapshotNo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "snapshot {}", self.0 + 1)
    }
}

impl Family {
    pub fn edit_ids(&self) -> impl Iterator<Item = EditId> {
        (0..self.edits.len()).map(EditId)
    }

    pub fn demand_ids(&self) -> impl Iterator<Item = DemandId> {
        (0..self.demands.len()).map(DemandId)
    }

    pub fn edit(&self, edit: EditId) -> &Edit {
        &self.edits[edit.0]
    }

    /// The edit under `label`.
    ///
    /// # Panics
    ///
    /// If the family has none.
    pub fn edit_labelled(&self, label: &str) -> EditId {
        let mut edits = self.edit_ids();
        let found = edits.find(|edit| self.edit(*edit).label == label);
        found.unwrap_or_else(|| panic!("{} has no edit {label}", self.name))
    }

    /// The demand under `label`.
    ///
    /// # Panics
    ///
    /// If the family has none.
    pub fn demand_labelled(&self, label: &str) -> DemandId {
        let mut demands = self.demand_ids();
        let found = demands.find(|demand| self.demands[demand.0].label == label);
        found.unwrap_or_else(|| panic!("{} has no demand {label}", self.name))
    }

    /// The paths a request asking `asks` demands.
    pub fn paths(&self, asks: Asks) -> &[ModelPath] {
        match asks {
            Asks::Demand(demand) => &self.demands[demand.0].paths,
            Asks::EveryComparedPath => &self.compared,
        }
    }

    /// What a request asking `asks` demands, in words.
    pub fn asked(&self, asks: Asks) -> &'static str {
        match asks {
            Asks::Demand(demand) => self.demands[demand.0].label,
            Asks::EveryComparedPath => "every compared path",
        }
    }

    /// The model path a request asking `asks` demands as `path`, if it
    /// demands it.
    pub fn demanded(&self, asks: Asks, path: &Path) -> Option<&ModelPath> {
        let paths = self.paths(asks).iter();
        paths.into_iter().find(|model| model.to_core() == *path)
    }

    /// `path` in words: as a demand or the probe names it, or else as the
    /// core shows it.
    pub fn path_in_words(&self, path: &Path) -> String {
        let demanded = self.demands.iter().flat_map(|demand| &demand.paths);
        let mut known = demanded.chain(&self.compared);
        known
            .find(|model| model.to_core() == *path)
            .map_or_else(|| format!("{path:?}"), shown)
    }

    /// The inputs `edit` makes of `inputs`.
    pub fn edited(&self, inputs: &Inputs, edit: EditId) -> Inputs {
        let mut edited = inputs.clone();
        for (key, value) in &self.edit(edit).changes {
            match value {
                Some(value) => edited.insert(key.clone(), value.clone()),
                None => edited.remove(key),
            };
        }
        edited
    }

    /// The groups of nodes that are one computation.
    pub fn one_computation(&self) -> &[OneComputation] {
        &self.one_computation
    }

    /// Whether `rule` is asserted on the family's walks.
    pub fn asserts(&self, rule: Rule) -> bool {
        self.asserted.contains(&rule)
    }

    /// How many solve bodies start when the solve is asked again on a
    /// snapshot `edit` makes, where the family says.
    pub fn solve_runs(&self, edit: EditId) -> Option<u64> {
        self.solve_runs.get(&edit).copied()
    }

    /// Whether `kind` is the kind of a group whose members may run
    /// together, which the rules that judge each kind leave out.
    pub fn exempts(&self, kind: KindId) -> bool {
        let groups = self.one_computation().iter();
        let mut together = groups.filter(|group| group.sort == Sort::MayRunTogether);
        together.any(|group| group.kind == kind)
    }

    /// Whether a node of the design, as it starts or as an edit makes it,
    /// runs sections on the toy kernel: a shape or a measure.
    pub fn has_sections(&self) -> bool {
        let changes = self.edits.iter().flat_map(|edit| &edit.changes);
        let edited = changes.filter_map(|(_, value)| value.as_ref());
        self.inputs.values().chain(edited).any(holds_a_section)
    }
}

fn holds_a_section(value: &Val) -> bool {
    match value {
        Val::Members(members) => members.values().any(declares_a_section),
        Val::Decl(decl) => declares_a_section(decl),
        Val::Calls(sites) => sites.iter().any(|site| declares_a_section(&site.callee)),
        _ => false,
    }
}

fn declares_a_section(decl: &Decl) -> bool {
    let bound = decl.bindings.values().any(|bind| match bind {
        Bind::Constant(value) => holds_a_section(value),
        _ => false,
    });
    matches!(
        decl.kind,
        ToyKind::Shape(_) | ToyKind::Measure | ToyKind::Slow
    ) || bound
}

/// `path` as its root and each step's name, bracketed index or chain,
/// joined by "/".
pub fn shown(path: &ModelPath) -> String {
    let steps = path.steps.iter().map(|step| match step.key() {
        StepKey::Name(name) => name.to_string(),
        StepKey::Index(index) => format!("[{index}]"),
        StepKey::Chain(links) => links.iter().map(link_shown).collect::<Vec<_>>().join("."),
    });
    let root = [path.root.clone()].into_iter();
    root.chain(steps).collect::<Vec<_>>().join("/")
}

/// A call site as `site[n]`, an iteration index as `each[i]`, a set's
/// element as `element[key]`.
fn link_shown(link: &Link) -> String {
    match link {
        Link::Site(site) => format!("site[{site}]"),
        Link::Iteration(index) => format!("each[{index}]"),
        Link::Element(key) => format!("element[{key:032x}]"),
    }
}

/// The snapshots of a family a session has made, in the order made, the
/// initial one first.
pub struct Made {
    snapshots: Vec<MadeSnapshot>,
}

struct MadeSnapshot {
    inputs: Inputs,
    /// The edits that first made it from the initial snapshot, in order.
    route: Vec<EditId>,
}

impl Made {
    pub fn new(family: &Family) -> Self {
        let initial = MadeSnapshot {
            inputs: family.inputs.clone(),
            route: Vec::new(),
        };
        Self {
            snapshots: vec![initial],
        }
    }

    pub fn count(&self) -> usize {
        self.snapshots.len()
    }

    pub fn inputs(&self, snapshot: SnapshotNo) -> &Inputs {
        &self.snapshots[snapshot.0].inputs
    }

    /// The snapshot made before with `inputs`, if there is one.
    pub fn find(&self, inputs: &Inputs) -> Option<SnapshotNo> {
        let at = self
            .snapshots
            .iter()
            .position(|made| made.inputs == *inputs);
        at.map(SnapshotNo)
    }

    /// The snapshot `edit` makes of `from`: the one made before with its
    /// inputs, or else a new one.
    pub fn edited(&mut self, family: &Family, from: SnapshotNo, edit: EditId) -> SnapshotNo {
        let inputs = family.edited(self.inputs(from), edit);
        if let Some(made) = self.find(&inputs) {
            return made;
        }
        let mut route = self.snapshots[from.0].route.clone();
        route.push(edit);
        self.snapshots.push(MadeSnapshot { inputs, route });
        SnapshotNo(self.snapshots.len() - 1)
    }

    /// `snapshot` in words: the initial one, edited by each edit that first
    /// made it, in order.
    pub fn described(&self, family: &Family, snapshot: SnapshotNo) -> String {
        let route = &self.snapshots[snapshot.0].route;
        let labels: Vec<_> = route.iter().map(|edit| family.edit(*edit).label).collect();
        match labels.is_empty() {
            true => String::from("the initial snapshot"),
            false => format!(
                "the initial snapshot edited by {}",
                labels.join(", then by ")
            ),
        }
    }
}

mod tests {
    use reify_eval_core::{Link, Space, Step};

    use super::{EditId, Made, SnapshotNo, shown};
    use crate::sequences::design::{int, named, path};
    use crate::snapshot_function::families::two_cells_one_reading_the_other;

    #[test]
    fn an_edit_sets_and_removes_the_inputs_it_names_and_leaves_the_others() {
        let family = two_cells_one_reading_the_other();
        let set = family.edited(&family.inputs, EditId(0));
        assert_eq!(set.get(&named("a")), Some(&int(2)));
        assert_eq!(set.get(&named("b")), family.inputs.get(&named("b")));
        let mut removed = family;
        removed.edits[0].changes[0].1 = None;
        let edited = removed.edited(&removed.inputs, EditId(0));
        assert_eq!(edited.get(&named("a")), None);
        assert_eq!(edited.len() + 1, removed.inputs.len());
    }

    #[test]
    fn an_edit_back_to_inputs_made_before_is_that_snapshot_and_a_new_one_is_numbered_next() {
        let family = two_cells_one_reading_the_other();
        let mut made = Made::new(&family);
        let (a_is_2, a_is_1, u_is_1) = (EditId(0), EditId(1), EditId(2));
        assert_eq!(made.edited(&family, SnapshotNo(0), a_is_2), SnapshotNo(1));
        assert_eq!(made.edited(&family, SnapshotNo(1), a_is_1), SnapshotNo(0));
        assert_eq!(made.edited(&family, SnapshotNo(1), u_is_1), SnapshotNo(2));
        assert_eq!(
            made.described(&family, SnapshotNo(2)),
            "the initial snapshot edited by a := 2, then by u := 1"
        );
        assert_eq!(made.count(), 3);
    }

    #[test]
    fn a_path_is_shown_by_its_names_its_bracketed_indices_and_the_links_of_a_chain() {
        let chain = |links: &[Link]| Step::chain(Space::Default, links.iter().copied());
        let down = |steps: Vec<Step>| shown(&path("top", steps));
        assert_eq!(down(vec![Step::named("m"), Step::index(3)]), "top/m/[3]");
        assert_eq!(
            down(vec![Step::named("m"), chain(&[Link::Site(1)])]),
            "top/m/site[1]"
        );
        assert_eq!(
            down(vec![
                chain(&[Link::Site(2), Link::Iteration(0)]),
                Step::named("c")
            ]),
            "top/site[2].each[0]/c"
        );
    }

    #[test]
    fn a_design_of_cells_runs_no_section() {
        assert!(!two_cells_one_reading_the_other().has_sections());
    }
}
