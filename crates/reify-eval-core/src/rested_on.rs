//! What a view-opener's trials rested on (contract 6, sixth bullet): the
//! last step of its chain. While its views are evaluated, each node of
//! their state that did not depend on the substitution, read by one that
//! did or by the opener itself, is a member with its content; so is each
//! snapshot input such a reader read. A declaration read counts: a path's
//! declaration is read from its parent's answer, and a passed-along
//! binding reads the declaration of each declarer it walks through, which
//! that declarer's parent's answer holds. Where the declarer is the opener
//! or above it, the step from its parent to it is the opener's own path
//! step, which no member pins, so its declaration is itself a member; so
//! is a root declarer's, which no parent's answer holds. The opener's own
//! reads through its views, and the refs of their substitutions, walk
//! only through declarers above it, whose declarations are members too,
//! read in the opener's own state.
//!
//! A node member is named from the opener: steps up to the nearest place
//! above both, then steps down, so a record applies at another place. A
//! declaration member is named by the steps up from the opener to its
//! node, and whether that node is a root: on a root a passed-along or
//! declarer binding names nothing, where below one it walks on to the
//! declarer. An input is named by its key, which the member its reader's
//! declaration came from pins, or that declaration where it is itself a
//! member. The record's frame pins what members do not: the opener's own
//! declaration, the limit settings, how far from the opener the nodes
//! that depended lie, the kind and version of each of them a kind
//! produced, and the outside engine of each section such a node's run
//! asked for or its lookup passed (proposed contract 6). A check never
//! runs a node that depended, so no key of its own carries that version or
//! engine; a member's does, since the checking core works the member out
//! again from its own recipe's key.
//!
//! A record holds only what the opener's own views read. So a run in whose
//! trials a view-opener opened a view of its own, which reads what no
//! record of the outer run sees, is filed nowhere; the inner opener's own
//! record is filed as any record (contract 6, "When nothing is filed").

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::content::Content;
use crate::engine::{EngineUse, Engines};
use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::hash::{Encoder, Hash128};
use crate::input::{Input, InputKey};
use crate::key::Key;
use crate::kinds::Kinds;
use crate::limits::Limits;
use crate::outcome::Outcome;
use crate::path_table::{PathId, PathTable};
use crate::recipe::Recipe;
use crate::reference::Ref;
use crate::step::Step;
use crate::substitution::Substitution;

/// A place a reader read: a node of its state, the declaration of a node
/// of its state, or a snapshot input.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Read {
    Node(PathId),
    Declaration(PathId),
    Input(InputKey),
}

/// A place an answer rests on in its state: a place it read, or the
/// children the run of a node of its state declared, each with its
/// declaration (contract 7.1), which that node's answer does not hold.
/// Only a view-opener's views read children, outside them; a record's
/// members and an entry's own reads are places read.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Site {
    Read(Read),
    Children(PathId),
}

impl Site {
    /// The sites of the node at `path`: its answer, its declaration and the
    /// children its run declared.
    pub fn of_node(path: PathId) -> [Site; 3] {
        [
            Site::Read(Read::Node(path)),
            Site::Read(Read::Declaration(path)),
            Site::Children(path),
        ]
    }
}

impl From<Read> for Site {
    fn from(read: Read) -> Self {
        Site::Read(read)
    }
}

/// What a view-opener's views read outside them (contract 4.4, 6), each
/// site with the content read there, in the order first read: each
/// snapshot input read in them, each declaration the opener read in its
/// own state, each answer a node under them took from its path in the
/// opener's own state, and, for each node above the opener that answered
/// under them so, the children its run declared, which its answer does
/// not hold and the paths below it are declared from. Everything else its
/// views answered was worked out from these, so where none of them
/// differs, nor anything the opener read before its first view, its run
/// would answer as it did.
pub(crate) type Outside = Arc<[(Site, Content)]>;

/// What a view-opener's trials rested on, kept on its answer where the
/// record of it was made: each member of that record as the place it names
/// from the opener, in the order first read; and what its views read
/// outside them.
#[derive(Clone)]
pub(crate) struct Trials {
    pub members: Arc<[Read]>,
    pub outside: Outside,
}

/// A member of a record, named apart from the place it was recorded at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Member {
    /// `up` steps above the opener, then `down`.
    Node {
        up: usize,
        down: Vec<Step>,
    },
    /// The declaration of the node `up` steps above the opener, which is
    /// a root exactly where `root` holds.
    Declaration {
        up: usize,
        root: bool,
    },
    Input(InputKey),
}

impl Member {
    /// The place this member names from the opener at `opener`, the
    /// inverse of `named`; none where there are fewer than `up` steps
    /// above it, or where a declaration member's node is a root and it was
    /// not, or the other way round.
    pub fn read_from(&self, opener: PathId, paths: &mut PathTable) -> Option<Read> {
        let above = |up: usize, paths: &PathTable| {
            (0..up).try_fold(opener, |at, _| Some(paths.parent(at)?.0))
        };
        match self {
            Member::Input(key) => Some(Read::Input(key.clone())),
            Member::Declaration { up, root } => above(*up, paths)
                .filter(|at| paths.parent(*at).is_none() == *root)
                .map(Read::Declaration),
            Member::Node { up, down } => {
                let at = above(*up, paths)?;
                let node = down.iter().fold(at, |at, step| paths.child(at, step));
                Some(Read::Node(node))
            }
        }
    }

    fn encode(&self, encoder: &mut Encoder) {
        match self {
            Member::Node { up, down } => {
                encoder
                    .tag("member.node")
                    .number(*up as u64)
                    .sequence(down.iter(), |encoder, step| step.encode(encoder));
            }
            Member::Declaration { up, root } => {
                encoder
                    .tag("member.declaration")
                    .number(*up as u64)
                    .tag(if *root { "root" } else { "below" });
            }
            Member::Input(key) => {
                encoder.tag("member.input");
                key.encode(encoder);
            }
        }
    }
}

/// What a record holds besides its members: the opener's own
/// declaration, the limit settings it was recorded under, the least and
/// greatest depth, from the opener's, of a node that depended, the
/// recipes of the nodes that depended which a kind produced, each once,
/// sorted, and the outside engines of the sections those nodes asked for
/// or passed, each once, sorted.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Frame {
    declaration: Hash128,
    depth: Option<u64>,
    children_per_node: Option<u64>,
    reach: Option<(i64, i64)>,
    recipes: Vec<Recipe>,
    engines: Vec<EngineUse>,
}

impl Frame {
    /// Whether an opener declared as `declaration`, `depth` steps below its
    /// root, under `limits`, in a core with `kinds` whose resources state
    /// `engines`, is in this frame: its declaration and the settings are
    /// the same, it is no root, no node that depended would be a root or
    /// deeper than the depth setting allows, the core registers each kind
    /// that produced one at the version recorded, and its resource of each
    /// engine's type states that engine.
    fn holds(
        &self,
        declaration: Hash128,
        limits: &Limits,
        depth: usize,
        kinds: &Kinds,
        engines: &Engines,
    ) -> bool {
        let depth = depth as i64;
        let within = |(least, most): (i64, i64)| {
            depth + least >= 1
                && self
                    .depth
                    .is_none_or(|limit| depth + most <= i64::try_from(limit).unwrap_or(i64::MAX))
        };
        declaration == self.declaration
            && limits.depth() == self.depth
            && limits.children_per_node() == self.children_per_node
            && depth >= 1
            && self.reach.is_none_or(within)
            && self.recipes.iter().all(|recipe| kinds.registers(*recipe))
            && self.engines.iter().all(|used| engines.states(used))
    }

    fn encode(&self, encoder: &mut Encoder) {
        let setting = |encoder: &mut Encoder, setting: Option<u64>| {
            match setting {
                Some(bound) => encoder.tag("some").number(bound),
                None => encoder.tag("none"),
            };
        };
        encoder.hash(self.declaration);
        setting(encoder, self.depth);
        setting(encoder, self.children_per_node);
        match self.reach {
            Some((least, most)) => encoder
                .tag("reach")
                .number(least as u64)
                .number(most as u64),
            None => encoder.tag("no_reach"),
        };
        encoder.sequence(self.recipes.iter(), |encoder, recipe| {
            encoder.hash(recipe.hash());
        });
        encoder.sequence(self.engines.iter(), |encoder, used| {
            used.engine.encode(encoder);
        });
    }
}

/// The record of what one run of a view-opener's trials rested on.
#[derive(Debug)]
pub(crate) struct RestedOn {
    frame: Frame,
    /// Each member with its content, in the order first read.
    members: Vec<(Member, Content)>,
    /// What the trials supposed: each ref with the first outcome supposed
    /// there.
    substitution: Substitution,
    hash: Hash128,
}

impl RestedOn {
    /// Whether the record can apply to an opener declared as
    /// `declaration`, `depth` steps below its root, under `limits`, in a
    /// core with `kinds` whose resources state `engines`.
    pub fn frames(
        &self,
        declaration: Hash128,
        limits: &Limits,
        depth: usize,
        kinds: &Kinds,
        engines: &Engines,
    ) -> bool {
        self.frame.holds(declaration, limits, depth, kinds, engines)
    }

    pub fn members(&self) -> &[(Member, Content)] {
        &self.members
    }

    /// What a check of the record supposes.
    pub fn substitution(&self) -> &Substitution {
        &self.substitution
    }

    /// The key of the result filed under the record, which is the last
    /// step after `at`.
    pub fn key_after(&self, at: Key) -> Key {
        at.after_rested_on(self.hash)
    }
}

/// What a reader in a view has read that no member holds yet, kept until
/// its answer tells whether it depended on the substitution.
#[derive(Default)]
struct Pending {
    reads: Vec<(u64, Read, Content)>,
    /// Whether it read through a declarer whose declaration no member can
    /// pin.
    unpinned: bool,
}

/// The record a running view-opener assembles, `N` naming a node of one
/// of its views.
pub(crate) struct Recording<N> {
    /// How many reads have been noted, which orders them.
    reads: u64,
    pending: BTreeMap<N, Pending>,
    /// Each member by its place, with the order it was first read in and
    /// its content.
    members: BTreeMap<Read, (u64, Content)>,
    /// What the views read outside them (`Outside`), by site, with the
    /// order first read in and the content; never forgotten, whatever
    /// becomes of the reader.
    outside: BTreeMap<Site, (u64, Content)>,
    supposed: Vec<(Ref, Outcome<Input>)>,
    /// The least and greatest depth of a node that depended.
    depths: Option<(usize, usize)>,
    /// The recipe of each node that depended that a kind produced.
    recipes: BTreeSet<Recipe>,
    /// The outside engine of each section a node that depended asked for
    /// or passed.
    engines: BTreeSet<EngineUse>,
    /// Nodes declared by a run not known to depend, whose declarations no
    /// member pins.
    declared_by_independent_runs: BTreeSet<N>,
    /// Whether what the trials rested on cannot be recorded, so the run
    /// is filed nowhere.
    unfileable: bool,
    /// Whether the trials took an answer not claimed deterministic, or
    /// one whose run asked for last time, which makes the opener's result
    /// not deterministic. It survives `refuse`, since a refused opener
    /// still answers, and enters no record.
    took_nondeterministic: bool,
}

impl<N> Default for Recording<N> {
    fn default() -> Self {
        Self {
            reads: 0,
            pending: BTreeMap::new(),
            members: BTreeMap::new(),
            outside: BTreeMap::new(),
            supposed: Vec::new(),
            depths: None,
            recipes: BTreeSet::new(),
            engines: BTreeSet::new(),
            declared_by_independent_runs: BTreeSet::new(),
            unfileable: false,
            took_nondeterministic: false,
        }
    }
}

impl<N: Ord + Copy> Recording<N> {
    /// Notes that `reader` read `read`, which did not depend on the
    /// substitution, as `content`.
    pub fn note(&mut self, reader: N, read: Read, content: Content) {
        let order = self.next();
        let pending = self.pending.entry(reader).or_default();
        pending.reads.push((order, read, content));
    }

    /// Notes that `reader` read through a declarer whose declaration no
    /// member can pin.
    pub fn note_unpinned(&mut self, reader: N) {
        self.pending.entry(reader).or_default().unpinned = true;
    }

    /// Notes that the opener itself read `read`, which did not depend on the
    /// substitution: through a view, or as the declaration of a declarer
    /// its own passed binding walked through. A member holds what its first
    /// read found, so `content` is worked out only where `read` is not a
    /// member yet.
    pub fn rested_on(&mut self, read: Read, content: impl FnOnce() -> Content) {
        let order = self.next();
        let outside = matches!(read, Read::Input(_));
        let (_, content) = *self
            .members
            .entry(read.clone())
            .or_insert_with(|| (order, content()));
        if outside {
            self.read_outside(order, read, || content);
        }
    }

    /// Notes that the opener read, in its own state, the declaration of
    /// `declarer`, which a passed binding of its own walked through: a
    /// member, as `rested_on` notes it, and read outside its views.
    pub fn rested_on_declaration(&mut self, declarer: PathId, content: impl FnOnce() -> Content) {
        let read = Read::Declaration(declarer);
        self.rested_on(read.clone(), content);
        let (order, content) = self.members[&read];
        self.read_outside(order, read, || content);
    }

    /// Notes that a reader under one of the views read the declaration, of
    /// `content`, of `declarer`, the opener or a node above it, which is
    /// as the opener's own state holds it.
    pub fn read_declaration_outside(&mut self, declarer: PathId, content: Content) {
        let order = self.next();
        self.read_outside(order, Read::Declaration(declarer), || content);
    }

    /// Notes that a node under one of the views took its answer, of
    /// `content`, from its path `node` in the opener's own state.
    pub fn took_from_own_state(&mut self, node: PathId, content: Content) {
        let order = self.next();
        self.read_outside(order, Read::Node(node), || content);
    }

    /// Notes that the views read `site`, outside them, as `content`; the
    /// first read of a site holds, so `content` is worked out only where
    /// `site` was not read yet.
    fn read_outside(
        &mut self,
        order: u64,
        site: impl Into<Site>,
        content: impl FnOnce() -> Content,
    ) {
        self.outside
            .entry(site.into())
            .or_insert_with(|| (order, content()));
    }

    /// Notes that `node` was declared by a run not known to depend.
    pub fn declared_by_independent_run(&mut self, node: N) {
        self.declared_by_independent_runs.insert(node);
    }

    /// Whether `node` was declared by a run not known to depend.
    pub fn is_declared_by_independent_run(&self, node: N) -> bool {
        self.declared_by_independent_runs.contains(&node)
    }

    /// Notes the answer of `node`, `depth` steps below its root, which the
    /// kind `recipe` names produced, if a kind did, its run asking for or
    /// its lookup passing sections on resources that state `engines`: each
    /// snapshot input it read is read outside the views; where it
    /// `depended`, what it read becomes members, `recipe` and `engines`
    /// are recorded, and it may not be a failure that is a fact about
    /// paths (`about_paths`), a limit or a cycle; otherwise what it read is
    /// forgotten.
    pub fn answered(
        &mut self,
        node: N,
        depended: bool,
        depth: usize,
        about_paths: bool,
        recipe: Option<Recipe>,
        engines: &[EngineUse],
    ) {
        let pending = self.pending.remove(&node).unwrap_or_default();
        for (order, read, content) in &pending.reads {
            if let Read::Input(_) = read {
                self.read_outside(*order, read.clone(), || *content);
            }
        }
        if !depended {
            return;
        }
        self.recipes.extend(recipe);
        for used in engines {
            self.ran_section(used.clone());
        }
        if about_paths || pending.unpinned || self.declared_by_independent_runs.contains(&node) {
            self.unfileable = true;
        }
        for (order, read, content) in pending.reads {
            self.members.entry(read).or_insert((order, content));
        }
        self.depths = Some(match self.depths {
            Some((least, most)) => (least.min(depth), most.max(depth)),
            None => (depth, depth),
        });
    }

    /// Notes the answer, of `content`, of `node`, at `path` above the
    /// opener, which did not depend on the substitution, and whose run
    /// declared the children of content `children`: it answers as at
    /// `path` in the opener's own state, which is read outside the views in
    /// place of what it read, with those children. A node above the opener
    /// answers so in every trial, and the first read of a site holds, so
    /// `children` is worked out only on the first.
    pub fn answered_as_in_own_state(
        &mut self,
        node: N,
        path: PathId,
        content: Content,
        children: impl FnOnce() -> Content,
    ) {
        self.pending.remove(&node);
        self.took_from_own_state(path, content);
        let order = self.next();
        self.read_outside(order, Site::Children(path), children);
    }

    /// Notes that `node`, `depth` steps below its root, was dropped before
    /// it answered (contract 10), a lookup or a run of the kind `recipe`
    /// names, if either was working it out, having asked for or passed
    /// sections on resources that state `engines` so far: where it had
    /// `depended`, what it read becomes members, `recipe` and `engines` are
    /// recorded, and the checks for a read no member can pin or a node
    /// declared by an independent run apply, as for an answer; otherwise
    /// what it read is forgotten.
    pub fn dropped(
        &mut self,
        node: N,
        depended: bool,
        depth: usize,
        recipe: Option<Recipe>,
        engines: &[EngineUse],
    ) {
        self.answered(node, depended, depth, false, recipe, engines);
    }

    /// Notes that a section, of a node that depended or of the opener
    /// itself after its first read through a view, ran on a resource that
    /// states `used`'s engine: the record applies only where the core's
    /// resource of that type states it too (proposed contract 6). The
    /// opener's own such section is past the key its record is filed at,
    /// so no lookup follows it, and the frame is the one place its engine
    /// enters.
    pub fn ran_section(&mut self, used: EngineUse) {
        self.engines.insert(used);
    }

    /// Notes that a view of the run supposes `substitution`.
    pub fn supposes(&mut self, substitution: &Substitution) {
        for (r, outcome) in substitution.items() {
            if !self.supposed.iter().any(|(held, _)| held == r) {
                self.supposed.push((r.clone(), outcome.clone()));
            }
        }
    }

    /// What the views read outside them, with each of `more`, which a
    /// lookup's check read outside its view; none where what they rested
    /// on cannot be recorded.
    pub fn outside_beside(
        mut self,
        more: impl IntoIterator<Item = (Read, Content)>,
    ) -> Option<Outside> {
        if self.unfileable {
            return None;
        }
        for (read, content) in more {
            let order = self.next();
            self.read_outside(order, read, || content);
        }
        Some(in_order(self.outside).collect())
    }

    /// Notes that what the trials rested on cannot be recorded.
    pub fn refuse(&mut self) {
        self.unfileable = true;
    }

    /// Notes that the trials took an answer not claimed deterministic, or
    /// one whose run asked for last time.
    pub fn took_nondeterministic(&mut self) {
        self.took_nondeterministic = true;
    }

    /// Whether the trials took an answer not claimed deterministic, or
    /// one whose run asked for last time, so that the opener's result is
    /// not deterministic (contract 5.6, as ruled, esc-10573-3), whatever
    /// its body claims.
    pub fn trials_took_nondeterministic(&self) -> bool {
        self.took_nondeterministic
    }

    /// The record of what the run of the opener at `opener`, declared as
    /// `declaration`, rested on under `limits` in a core with `kinds` whose
    /// resources state `engines`, with the members it names as the places
    /// they are at and what its views read outside them; none where it
    /// cannot be recorded, where a member is not under the opener's root,
    /// or where the core no longer frames it.
    pub fn finish(
        self,
        opener: PathId,
        declaration: Hash128,
        limits: &Limits,
        paths: &PathTable,
        kinds: &Kinds,
        engines: &Engines,
    ) -> Option<(RestedOn, Trials)> {
        if self.unfileable {
            return None;
        }
        let outside = in_order(self.outside).collect();
        let absolute: Vec<_> = in_order(self.members).collect();
        let members = absolute
            .iter()
            .map(|(read, content)| Some((named(read.clone(), opener, paths)?, *content)))
            .collect::<Option<Vec<_>>>()?;
        let from = paths.depth(opener) as i64;
        let frame = Frame {
            declaration,
            depth: limits.depth(),
            children_per_node: limits.children_per_node(),
            reach: self
                .depths
                .map(|(least, most)| (least as i64 - from, most as i64 - from)),
            recipes: self.recipes.into_iter().collect(),
            engines: self.engines.into_iter().collect(),
        };
        if !frame.holds(declaration, limits, paths.depth(opener), kinds, engines) {
            return None;
        }
        let substitution = Substitution::of(self.supposed);
        let hash = hash(&frame, &members, &substitution);
        let rested_on = RestedOn {
            frame,
            members,
            substitution,
            hash,
        };
        let trials = Trials {
            members: absolute.into_iter().map(|(read, _)| read).collect(),
            outside,
        };
        Some((rested_on, trials))
    }

    fn next(&mut self) -> u64 {
        self.reads += 1;
        self.reads
    }
}

/// Each place of `read` with its content, in the order first read.
fn in_order<P>(read: BTreeMap<P, (u64, Content)>) -> impl Iterator<Item = (P, Content)> {
    let mut ordered: Vec<_> = read.into_iter().collect();
    ordered.sort_by_key(|(_, (order, _))| *order);
    ordered
        .into_iter()
        .map(|(read, (_, content))| (read, content))
}

/// `read` named from the opener at `opener`; none for a node under
/// another root, or for the declaration of a node that is neither the
/// opener nor above it.
fn named(read: Read, opener: PathId, paths: &PathTable) -> Option<Member> {
    let node = match read {
        Read::Input(key) => return Some(Member::Input(key)),
        Read::Declaration(node) => {
            let up = paths.steps_up(opener, node)?;
            let root = paths.parent(node).is_none();
            return Some(Member::Declaration { up, root });
        }
        Read::Node(node) => node,
    };
    let (mut above, mut below) = (opener, node);
    let mut up = 0;
    let mut down = Vec::new();
    while paths.depth(below) > paths.depth(above) {
        let (parent, step) = paths.parent(below)?;
        down.push(step.clone());
        below = parent;
    }
    while paths.depth(above) > paths.depth(below) {
        above = paths.parent(above)?.0;
        up += 1;
    }
    while above != below {
        let ((upper, _), (parent, step)) = (paths.parent(above)?, paths.parent(below)?);
        down.push(step.clone());
        (above, below) = (upper, parent);
        up += 1;
    }
    down.reverse();
    Some(Member::Node { up, down })
}

fn hash(frame: &Frame, members: &[(Member, Content)], substitution: &Substitution) -> Hash128 {
    let mut encoder = Encoder::new("rested_on");
    frame.encode(&mut encoder);
    encoder.sequence(members.iter(), |encoder, (member, content)| {
        member.encode(encoder);
        encoder.hash(content.hash());
    });
    encoder.sequence(substitution.items(), |encoder, (r, supposed)| {
        r.encode(encoder);
        encoder.hash(Content::of_supposed(supposed).hash());
    });
    encoder.finish()
}

impl Fingerprinted for Read {
    fn describe(&self, canon: &mut Canon) -> Described {
        match self {
            Read::Node(path) => canon.tag("node").item(path),
            Read::Declaration(path) => canon.tag("declaration").item(path),
            Read::Input(key) => canon.tag("input").item(key),
        }
    }
}

impl Fingerprinted for Site {
    fn describe(&self, canon: &mut Canon) -> Described {
        match self {
            Site::Read(read) => canon.tag("read").item(read),
            Site::Children(path) => canon.tag("children").item(path),
        }
    }
}

/// A record, by its content.
impl Fingerprinted for RestedOn {
    fn describe(&self, canon: &mut Canon) -> Described {
        let RestedOn {
            frame: _,
            members: _,
            substitution: _,
            hash,
        } = self;
        canon.item(hash)
    }
}

/// What a view-opener's trials rested on, in the order the host is told it.
impl Fingerprinted for Trials {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Trials { members, outside } = self;
        canon.item(members)?;
        canon.item(outside)
    }
}

/// What a run's views rested on: nothing, for a run the fingerprint
/// describes; a run that opened a view is never described.
impl<N> Fingerprinted for Recording<N> {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Recording {
            reads,
            pending,
            members,
            outside,
            supposed,
            depths,
            recipes,
            engines,
            declared_by_independent_runs,
            unfileable,
            took_nondeterministic,
        } = self;
        let read = *reads > 0 || !pending.is_empty() || !members.is_empty();
        let viewed = !outside.is_empty() || !supposed.is_empty() || depths.is_some();
        let noted =
            !recipes.is_empty() || !engines.is_empty() || !declared_by_independent_runs.is_empty();
        canon.quiet(!(read || viewed || noted || *unfileable || *took_nondeterministic))
    }
}
