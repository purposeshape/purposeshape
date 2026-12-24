//! The index of each live state (contract 4.4, 5.5, 6): the final answer at
//! every path answered in it, with the inputs it was made of. A state is a
//! snapshot, or a view a body of a state opened, which has its snapshot's
//! inputs and its own answers, and supposes what the state it was opened
//! in supposes as well as its own substitution. Within a state a path is
//! answered once; a snapshot's index is kept while the host holds its
//! snapshot or a live request is on it, and a view's while the run that
//! opened it runs and holds the view's handle.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;
use std::sync::Arc;

use imbl::{OrdMap, OrdSet};

use crate::content::Content;
use crate::declaration::Declaration;
use crate::declared_children::{ChildDeclarations, RunDeclarers};
use crate::dependence::Dependence;
use crate::engine::EngineUse;
use crate::fingerprint::{Canon, Described, Fingerprinted, Serial};
use crate::input::{Input, InputKey};
use crate::key::Key;
use crate::limits::Limits;
use crate::outcome::{Erased, Outcome};
use crate::path::Path;
use crate::path_table::{PathId, PathTable};
use crate::previous::{Given, KeptState, Pointer};
use crate::produced::Claim;
use crate::read::Read as HostRead;
use crate::rested_on::{Read, Site, Trials};
use crate::snapshot::{Snapshot, SnapshotId};
use crate::step::Step;

/// A view, numbered in the order the core opened it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ViewId(u64);

/// Which state a node is of: a snapshot, or a view opened in one of its
/// states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct StateId {
    pub snapshot: SnapshotId,
    pub view: Option<ViewId>,
}

impl StateId {
    pub fn of(snapshot: SnapshotId) -> Self {
        Self {
            snapshot,
            view: None,
        }
    }
}

/// A node of one state, where its final answer is filed: within a state a
/// path is answered once, by at most one body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct NodeKey {
    pub state: StateId,
    pub path: PathId,
}

/// A place an answer read (contract 4.4), as its index entry records it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Place {
    /// Its own declaration: read from its parent's answer at its step, or,
    /// for a root, from its snapshot input.
    OwnDeclaration,
    /// A node, the declaration of a declarer a passed binding was read
    /// through (PRD 13.2 point 30), or a snapshot input.
    Read(Read),
}

/// What an answer read, in the order it read it, each place with the
/// content it read there.
pub(crate) type Reads = Arc<[(Place, Content)]>;

/// What an answer that read only its own declaration read: that
/// declaration, of `content`.
pub(crate) fn own_declaration(content: Content) -> Reads {
    Arc::new([(Place::OwnDeclaration, content)])
}

/// Where an entry stands in the order a confirmation takes inherited
/// entries in (contract 4.4): every entry lies after each entry it read, by
/// its height, and the order it was filed in breaks ties.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Order {
    pub height: u64,
    pub seq: u64,
}

/// Whether the run that produced an answer opened a view, or the lookup
/// that found it checked what a view-opener's trials rested on; and, where
/// it did, what they rested on and what its views read outside them, none
/// where its trials could not be recorded.
#[derive(Clone)]
pub(crate) enum Views {
    NoneOpened,
    Opened(Option<Trials>),
}

/// A path's final answer: its outcome, its content and, when a body
/// produced it, the declaration of the node that body ran for and each
/// child that run declared, with its declaration (contract 7.1); the level
/// of the deepest substitution it depended on, which is never above its
/// state's own; what it read, and what any views it opened read outside
/// them; where it stands in its index; what keeps a new snapshot from
/// inheriting it; which of its ancestors' runs declared the way down
/// to it, which says which of its reads are back reads; and the outside
/// engines of the sections its run asked for or its lookup passed.
#[derive(Clone)]
pub(crate) struct Entry {
    pub outcome: Outcome<Erased>,
    pub declaration: Option<Arc<Declaration>>,
    pub content: Content,
    pub children_declared: ChildDeclarations,
    pub dependence: Dependence,
    pub reads: Reads,
    /// Its place in the order answers are filed in the core's indexes,
    /// given when it is filed.
    pub seq: u64,
    /// One past the greatest height among the entries of its index at the
    /// places it read, an input or a place with no entry counting none;
    /// given when it is filed, and raised as what it read comes to lie
    /// higher.
    pub height: u64,
    pub views: Views,
    pub run_declarers: RunDeclarers,
    /// The claim of the result it answers with (contract 5.6), as its run
    /// made it, or as the store holds it where a lookup found it: what the
    /// opener of a view it is under takes in from it. None for an answer
    /// no body produced, which the core works out from what was read (a
    /// supposed value, a cycle, a declaration's failure or absence), and
    /// for one taken from the state its view was opened in, which the
    /// views read outside them.
    pub claim: Option<Claim>,
    /// The state kept beside the result it answers with (contract 5.7):
    /// what its run kept, or what the store holds beside the result. None
    /// for an answer no body produced.
    pub kept: Option<KeptState>,
    /// Whether the run that produced the result it answers with asked for
    /// last time, given something or not (contract 5.6, as ruled,
    /// esc-10573-3): as that run noted it, or as the store holds it where
    /// a lookup found it, and no for an answer no body produced or one
    /// taken from the state its view was opened in, as with `claim`.
    pub asked_last_time: bool,
    /// The key of the stored result it answers with: where the store
    /// keeps its run's result, as the store reports it, or where a lookup
    /// found the result. None for an answer no body produced, for a run
    /// filed nowhere (contract 6), for one whose result the store returned
    /// unfiled, and for one the children setting turned into a failure.
    /// While an entry of an open index has it, the failure or absent
    /// outcome stored there is kept from a trim (contract 5.5).
    pub stored_at: Option<Key>,
    /// The outside engine of each section the run that produced it asked
    /// for, or each section step the lookup that found it passed, in
    /// order, as its core's resources state them: what the record of a
    /// view-opener's trials takes in from it where it depended (proposed
    /// contract 6). None for an answer no body produced.
    pub engines: Arc<[EngineUse]>,
}

impl Entry {
    /// An answer no body produced: it has no declaration, declared no
    /// children and read nothing. Every other answer is built from it, so
    /// that its place in its index, which only filing gives, is never set
    /// by whoever makes the answer.
    pub fn settled(outcome: Outcome<Erased>, content: Content, dependence: Dependence) -> Self {
        Self {
            outcome,
            declaration: None,
            content,
            children_declared: ChildDeclarations::none(),
            dependence,
            reads: Arc::new([]),
            seq: 0,
            height: 0,
            views: Views::NoneOpened,
            run_declarers: RunDeclarers::default(),
            claim: None,
            kept: None,
            asked_last_time: false,
            stored_at: None,
            engines: Arc::new([]),
        }
    }

    pub fn order(&self) -> Order {
        Order {
            height: self.height,
            seq: self.seq,
        }
    }

    /// Whether a new snapshot may inherit it (contract 4.4, 7.1, PRD
    /// 12.2): not if it read nothing, being a fact about paths found on the
    /// waits, a ring's "cycle", which nothing confirms; nor if it opened a
    /// view without a record of what its views read outside them, which a
    /// confirmation reads after its own reads. A node whose run declared
    /// children is inherited, and so is what lies at and under those
    /// children.
    pub fn is_inheritable(&self) -> bool {
        let recorded = match &self.views {
            Views::NoneOpened => true,
            Views::Opened(trials) => trials.is_some(),
        };
        !self.reads.is_empty() && recorded
    }

    /// The step at which `node` lies one step below `at`, where the run or
    /// lookup that produced this entry, the answer at `at`, declared a
    /// child; none otherwise. A read of `node` by this entry is a read of
    /// that child.
    pub fn declared_child<'a>(
        &self,
        at: PathId,
        node: PathId,
        paths: &'a PathTable,
    ) -> Option<&'a Step> {
        let (parent, step) = paths.parent(node)?;
        (parent == at && self.children_declared.contains(step)).then_some(step)
    }

    /// Whether the run that produced it opened a view, or the lookup that
    /// found it checked what a view-opener's trials rested on.
    pub fn opened_view(&self) -> bool {
        matches!(self.views, Views::Opened(_))
    }

    /// What its views read outside them, if it opened any and that was
    /// recorded; nothing otherwise.
    pub fn outside(&self) -> &[(Site, Content)] {
        match &self.views {
            Views::Opened(Some(trials)) => &trials.outside,
            Views::NoneOpened | Views::Opened(None) => &[],
        }
    }

    /// The members of the record of what its trials rested on, each as the
    /// place it names from this answer's path, in the order first read, if
    /// it opened a view and that was recorded; nothing otherwise.
    pub fn rested_on(&self) -> &[Read] {
        match &self.views {
            Views::Opened(Some(trials)) => &trials.members,
            Views::NoneOpened | Views::Opened(None) => &[],
        }
    }

    /// The answer of the node declared `declaration` at a path its view
    /// supposes: the supposed outcome, which depended on the substitution
    /// that supposes it, at that substitution's level.
    pub fn supposed(supposed: &Supposed, level: Dependence, declaration: Arc<Declaration>) -> Self {
        Self {
            declaration: Some(declaration),
            ..Self::settled(supposed.outcome.clone(), supposed.content, level)
        }
    }
}

/// What a node was declared as in its state, `D` being an outcome that may
/// be no declaration or a node's own declaration; the level of the
/// deepest substitution that depended on: that of the parent's answer it
/// was read from, or of what the run that declared it had read, in a
/// snapshot none; the content of that declaration as its own read; and
/// which of its ancestors' runs declared the way down to it.
#[derive(Clone)]
pub(crate) struct Declared<D = Arc<Declaration>> {
    pub declaration: D,
    pub dependence: Dependence,
    pub read: Content,
    pub run_declarers: RunDeclarers,
}

impl<D> Declared<D> {
    /// The same, with its declaration `f` of this one's.
    pub fn map_declaration<E>(self, f: impl FnOnce(D) -> E) -> Declared<E> {
        let Declared {
            declaration,
            dependence,
            read,
            run_declarers,
        } = self;
        Declared {
            declaration: f(declaration),
            dependence,
            read,
            run_declarers,
        }
    }
}

/// An outcome a view supposes at a path, with its content.
#[derive(Clone)]
pub(crate) struct Supposed {
    pub outcome: Outcome<Erased>,
    pub content: Content,
}

/// What a view's index holds beyond a snapshot's: the path of the node
/// whose run opened it, the state that run is in, and the outcome it
/// supposes at each path, with the level of the substitution that
/// supposes it.
struct Opened {
    opener: PathId,
    parent: StateId,
    supposed: BTreeMap<PathId, (Supposed, Dependence)>,
}

/// What a snapshot's live requests keep (contract 4.4): the entries they
/// demand and everything those entries read, back reads apart. It is kept
/// count by count, as answers are filed and demands come and go, and never
/// worked out by walking from the demand. A new snapshot shares all of it
/// in structure.
#[derive(Default, Clone)]
struct Kept {
    /// How many keep each path: the live demands on it, and the kept
    /// entries whose reads, back reads apart, name it, or its declaration.
    keepers: OrdMap<PathId, usize>,
    /// The kept entries: each kept path's entry exactly as the index's
    /// own entries hold it. Only `Index::put`, `amend`, `keep` and
    /// `unkeep` write either copy, and each writes both alike.
    entries: OrdMap<PathId, Entry>,
    /// Which kept entries read each site, back reads apart.
    readers: OrdMap<Site, OrdSet<PathId>>,
    /// Which kept entries back-read each site: they keep nothing, and are
    /// made dirty through it, never decided on through it.
    back_readers: OrdMap<Site, OrdSet<PathId>>,
    /// The paths some kept entry back-reads that have no kept entry: whose
    /// back readers a new snapshot cannot confirm through them.
    unkept_targets: OrdSet<PathId>,
    /// The kept entries a new snapshot does not inherit.
    left_out: OrdSet<PathId>,
}

/// The site each read of `entry`, the answer at `path`, names, then each
/// site its views read outside them: its own declaration is a read of its
/// parent's answer, or of a root's snapshot input.
pub(crate) fn read_keys<'a>(
    path: PathId,
    entry: &'a Entry,
    paths: &'a PathTable,
) -> impl Iterator<Item = Site> + 'a {
    let own = own_read_keys(path, entry, paths).map(Site::Read);
    own.chain(outside_read_keys(entry))
}

/// Each site `entry`'s views read outside them.
fn outside_read_keys(entry: &Entry) -> impl Iterator<Item = Site> + '_ {
    entry.outside().iter().map(|(site, _)| site.clone())
}

/// The place each read of `entry`, the answer at `path`, names, as
/// `read_keys` gives it, but for what its views read outside them.
fn own_read_keys<'a>(
    path: PathId,
    entry: &'a Entry,
    paths: &'a PathTable,
) -> impl Iterator<Item = Read> + 'a {
    entry.reads.iter().map(move |(place, _)| match place {
        Place::OwnDeclaration => match paths.parent(path) {
            Some((parent, _)) => Read::Node(parent),
            None => {
                let root = paths
                    .as_root(path)
                    .expect("a path with no parent is a root");
                Read::Input(InputKey::Root(root.clone()))
            }
        },
        Place::Read(read) => read.clone(),
    })
}

/// Each read of `entry`, the answer at `path`, as `read_keys` names it,
/// with whether it is a back read: its own declaration where its parent's
/// run declared its step, or the declaration of an ancestor whose run
/// declared the next step down toward it. A run reads the child it
/// declares, so a back read is the one way a read can lead back to a
/// reader of the entry; it keeps nothing and links the entry as no reader.
/// What its views read outside them is a back read where it is such an
/// ancestor or its declaration.
fn classified_reads<'a>(
    path: PathId,
    entry: &'a Entry,
    paths: &'a PathTable,
) -> impl Iterator<Item = (Site, bool)> + 'a {
    let parent = paths.parent(path).map(|(parent, _)| parent);
    let declarers = &entry.run_declarers;
    let places = entry.reads.iter().map(|(place, _)| place);
    let own = places
        .zip(own_read_keys(path, entry, paths))
        .map(move |(place, read)| {
            let back = match (place, &read) {
                (Place::OwnDeclaration, _) => {
                    parent.is_some_and(|parent| declarers.contains(parent))
                }
                (Place::Read(_), Read::Declaration(declarer)) => declarers.contains(*declarer),
                (Place::Read(_), Read::Node(_) | Read::Input(_)) => false,
            };
            (Site::Read(read), back)
        });
    let outside = outside_read_keys(entry).map(move |site| {
        let back = kept_path(&site).is_some_and(|node| declarers.contains(node));
        (site, back)
    });
    own.chain(outside)
}

/// The reads of `entry`, the answer at `path`, that link it: every one but
/// its back reads.
fn linked_reads<'a>(
    path: PathId,
    entry: &'a Entry,
    paths: &'a PathTable,
) -> impl Iterator<Item = Site> + 'a {
    classified_reads(path, entry, paths).filter_map(|(read, back)| (!back).then_some(read))
}

/// The back reads of `entry`, the answer at `path`.
fn back_reads<'a>(
    path: PathId,
    entry: &'a Entry,
    paths: &'a PathTable,
) -> impl Iterator<Item = Site> + 'a {
    classified_reads(path, entry, paths).filter_map(|(read, back)| back.then_some(read))
}

/// The path a read of `site` keeps: the node read, the declarer whose
/// declaration was read, or the node whose run's children were read; a
/// snapshot input is no path.
fn kept_path(site: &Site) -> Option<PathId> {
    match site {
        Site::Read(Read::Node(path) | Read::Declaration(path)) | Site::Children(path) => {
            Some(*path)
        }
        Site::Read(Read::Input(_)) => None,
    }
}

/// A read of an answer as a host is told it, its paths not yet named:
/// the read as made, or the child at a step the answer's run or lookup
/// declared, with the node at that step.
enum Told<'a> {
    Made(&'a Read),
    Child(PathId, &'a Step),
}

impl Told<'_> {
    /// The path it is at; none for an input.
    fn at(&self) -> Option<PathId> {
        match self {
            Told::Made(Read::Node(node) | Read::Declaration(node)) | Told::Child(node, _) => {
                Some(*node)
            }
            Told::Made(Read::Input(_)) => None,
        }
    }

    fn named(&self, paths: &PathTable) -> HostRead {
        match self {
            Told::Made(Read::Node(node)) => HostRead::Answer(paths.path(*node)),
            Told::Made(Read::Declaration(declarer)) => HostRead::Declaration(paths.path(*declarer)),
            Told::Made(Read::Input(key)) => HostRead::Input((*key).clone()),
            Told::Child(_, step) => HostRead::Child((*step).clone()),
        }
    }
}

/// Each read of `entry`, the answer at `path`, as a host is told it, in
/// the order made: every read but its own declaration, which works its
/// path out and which its body never asks for, a node being a child where
/// `entry`'s run or lookup declared it (`Entry::declared_child`); then, for
/// a view-opener, each member of what its trials rested on.
fn told_reads<'a>(
    path: PathId,
    entry: &'a Entry,
    paths: &'a PathTable,
) -> impl Iterator<Item = Told<'a>> + 'a {
    let places = entry.reads.iter().map(|(place, _)| place);
    let own = places.filter_map(move |place| match place {
        Place::OwnDeclaration => None,
        Place::Read(read) => Some(own_told_read(path, entry, read, paths)),
    });
    own.chain(entry.rested_on().iter().map(Told::Made))
}

fn own_told_read<'a>(
    path: PathId,
    entry: &Entry,
    read: &'a Read,
    paths: &'a PathTable,
) -> Told<'a> {
    let child = match read {
        Read::Node(node) => entry
            .declared_child(path, *node, paths)
            .map(|step| Told::Child(*node, step)),
        Read::Declaration(_) | Read::Input(_) => None,
    };
    child.unwrap_or(Told::Made(read))
}

pub(crate) struct Index {
    inputs: OrdMap<InputKey, Input>,
    limits: Limits,
    /// The state's own level: none for a snapshot, one past the level of
    /// the state a view was opened in.
    level: Dependence,
    entries: OrdMap<PathId, Entry>,
    /// The declaration of each node whose run has declared a child, filed
    /// when it first declares one: a child's passed binding is read
    /// through it while its declarer may still be running.
    declarers: OrdMap<PathId, Arc<Declaration>>,
    /// What each child a running body or lookup declared was declared as,
    /// filed when it is first declared: it is worked out so however its
    /// declarer's run ends (contract 7.1). A new snapshot does not inherit
    /// it.
    declared_by_run: OrdMap<PathId, Declared>,
    /// A view's opener and substitution; none for a snapshot.
    opened: Option<Opened>,
    /// What a snapshot's live requests keep; nothing in a view's.
    kept: Kept,
    /// While a new snapshot's inherited entries are being confirmed
    /// (contract 4.4), its walk going on or paused: the paths whose entries
    /// count as answered, each confirmed, answered again or answered
    /// afresh. Until then a read of an inherited entry waits. None once
    /// every entry counts.
    settled: Option<BTreeSet<PathId>>,
    /// The inherited entries some kept entry back-reads that have left
    /// the index not yet confirmed, since the walk confirming it last took
    /// them: their back readers can no longer be confirmed through them.
    left_unconfirmed: Vec<PathId>,
}

impl Index {
    pub fn input(&self, key: &InputKey) -> Option<&Input> {
        self.inputs.get(key)
    }

    /// The snapshot's limit settings.
    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    /// The answer filed at `path`, unless it is an inherited entry not yet
    /// confirmed.
    pub fn entry(&self, path: PathId) -> Option<&Entry> {
        self.entries.get(&path).filter(|_| self.is_settled(path))
    }

    /// What the answer at `path` read, as a host is told it (`told_reads`);
    /// nothing where it has no answer, an inherited entry not yet
    /// confirmed being none.
    pub fn reads(&self, path: PathId, paths: &PathTable) -> Vec<HostRead> {
        let Some(entry) = self.entry(path) else {
            return Vec::new();
        };
        told_reads(path, entry, paths)
            .map(|told| told.named(paths))
            .collect()
    }

    /// The paths of the answers of this index whose reads, as a host is
    /// told them (`told_reads`), have a read at `path`, each once, sorted;
    /// an inherited entry not yet confirmed is no answer. It scans every
    /// answer: the slow, plainly correct form (PRD 12.1 rule 1), not a
    /// relation kept as answers are filed.
    pub fn readers(&self, path: PathId, paths: &PathTable) -> Vec<Path> {
        let answered = self.entries.iter().filter(|(at, _)| self.is_settled(**at));
        let reads_it = |(at, entry): &(&PathId, &Entry)| {
            told_reads(**at, entry, paths).any(|told| told.at() == Some(path))
        };
        let mut readers: Vec<_> = answered
            .filter(reads_it)
            .map(|(at, _)| paths.path(*at))
            .collect();
        readers.sort();
        readers
    }

    /// The entry inherited at `path` that is not confirmed yet, if any.
    pub fn unconfirmed(&self, path: PathId) -> Option<&Entry> {
        self.entries.get(&path).filter(|_| !self.is_settled(path))
    }

    /// Each entry inherited and not confirmed yet, with its path.
    pub fn unconfirmed_entries(&self) -> impl Iterator<Item = (PathId, &Entry)> {
        let entries = self.entries.iter();
        let unconfirmed = entries.filter(|(path, _)| !self.is_settled(**path));
        unconfirmed.map(|(path, entry)| (*path, entry))
    }

    fn is_settled(&self, path: PathId) -> bool {
        self.settled
            .as_ref()
            .is_none_or(|settled| settled.contains(&path))
    }

    /// Whether some of its entries are inherited and not yet confirmed: its
    /// snapshot's walk goes on or is paused.
    pub fn is_confirming(&self) -> bool {
        self.settled.is_some()
    }

    /// The state's own level.
    pub fn level(&self) -> Dependence {
        self.level
    }

    /// The outcome the index's view supposes at `path`, if any, with the
    /// level of the substitution that supposes it.
    pub fn supposed(&self, path: PathId) -> Option<(&Supposed, Dependence)> {
        let (supposed, level) = self.opened.as_ref()?.supposed.get(&path)?;
        Some((supposed, *level))
    }

    /// The path of the node whose run opened the index's view; none for a
    /// snapshot.
    pub fn opener(&self) -> Option<PathId> {
        self.opened.as_ref().map(|opened| opened.opener)
    }

    /// The state the index's view was opened in, where its opener runs;
    /// none for a snapshot.
    pub fn parent(&self) -> Option<StateId> {
        self.opened.as_ref().map(|opened| opened.parent)
    }

    /// The declaration of the node at `path`, known where its run declared
    /// a child or its answer is filed with one.
    pub fn declaration(&self, path: PathId) -> Option<&Declaration> {
        let filed = || self.entry(path)?.declaration.as_ref();
        self.declarers
            .get(&path)
            .or_else(filed)
            .map(|declaration| &**declaration)
    }

    /// What the child at `path` was declared as by the running body or
    /// lookup that first declared it; none where no run declared it.
    pub fn declared_by_run(&self, path: PathId) -> Option<&Declared> {
        self.declared_by_run.get(&path)
    }

    /// The kept entries that read `site`, back reads apart, by path.
    pub fn kept_readers(&self, site: &Site) -> impl Iterator<Item = PathId> + '_ {
        self.kept.readers.get(site).into_iter().flatten().copied()
    }

    /// The kept entries that back-read `site`, by path.
    pub fn back_readers(&self, site: &Site) -> impl Iterator<Item = PathId> + '_ {
        self.kept
            .back_readers
            .get(site)
            .into_iter()
            .flatten()
            .copied()
    }

    /// The kept entries that back-read the node or the declaration of a
    /// path with no kept entry: found from those paths, which are kept as
    /// entries come and go, not by walking the kept entries.
    pub fn orphans(&self) -> BTreeSet<PathId> {
        let targets = self.kept.unkept_targets.iter();
        let reads = targets.flat_map(|path| [Read::Node(*path), Read::Declaration(*path)]);
        let reads = reads.map(Site::Read);
        reads
            .flat_map(|read| self.back_readers(&read).collect::<Vec<_>>())
            .collect()
    }

    /// The kept entries a new snapshot does not inherit, by path.
    pub fn left_out(&self) -> Vec<PathId> {
        self.kept.left_out.iter().copied().collect()
    }

    /// Adds a keeper to `path`, keeping its entry, and what that read, if it
    /// was kept by none. Nothing is kept in a view.
    fn add_keeper(&mut self, path: PathId, paths: &PathTable) {
        if self.opened.is_some() {
            return;
        }
        let mut newly = vec![path];
        while let Some(path) = newly.pop() {
            let keepers = self.kept.keepers.entry(path).or_default();
            *keepers += 1;
            if *keepers == 1 {
                self.keep(path, paths, &mut newly);
            }
        }
    }

    /// Takes a keeper from `path`, letting its entry go, with what only that
    /// kept, if it was its last. How many inherited entries not yet
    /// confirmed left the index so.
    fn remove_keeper(&mut self, path: PathId, paths: &PathTable) -> u64 {
        if self.opened.is_some() {
            return 0;
        }
        let mut removed = 0;
        let mut released = vec![path];
        while let Some(path) = released.pop() {
            let keepers = self
                .kept
                .keepers
                .get_mut(&path)
                .expect("a keeper taken from a path was added to it");
            *keepers -= 1;
            if *keepers > 0 {
                continue;
            }
            self.kept.keepers.remove(&path);
            let (unkept, left) = self.unkeep(path, paths);
            removed += u64::from(left);
            released.extend(unkept);
        }
        removed
    }

    /// Lets the entry at `path` go from the kept entries, forgetting it as
    /// a reader. An inherited entry not yet confirmed leaves the index with
    /// it, since it was never given as an answer, and is noted for the walk
    /// if some kept entry back-reads it. Gives the paths its reads kept,
    /// each to lose a keeper, and whether it left the index.
    fn unkeep(&mut self, path: PathId, paths: &PathTable) -> (Vec<PathId>, bool) {
        let left = !self.is_settled(path) && self.entries.remove(&path).is_some();
        if left && self.is_back_read(path) {
            self.left_unconfirmed.push(path);
        }
        let Some(entry) = self.kept.entries.remove(&path) else {
            return (Vec::new(), left);
        };
        self.kept.left_out.remove(&path);
        if self.is_back_read(path) {
            self.kept.unkept_targets.insert(path);
        }
        let mut released = Vec::new();
        for read in linked_reads(path, &entry, paths) {
            self.forget_reader(&read, path);
            released.extend(kept_path(&read));
        }
        for read in back_reads(path, &entry, paths) {
            self.forget_back_reader(&read, path);
        }
        (released, left)
    }

    /// Removes the inherited entry at `path`, not yet confirmed and never
    /// to be: left out of what a new snapshot inherits, or passed over. The
    /// paths its reads kept lose a keeper each. How many inherited entries
    /// not yet confirmed left the index: it, and those only it kept.
    fn remove_unconfirmed(&mut self, path: PathId, paths: &PathTable) -> u64 {
        let (released, left) = self.unkeep(path, paths);
        let mut removed = u64::from(left);
        for released in released {
            removed += self.remove_keeper(released, paths);
        }
        removed
    }

    /// Keeps the entry filed at `path`, if any, and links it as a reader of
    /// each place it read, listing in `newly` each path those reads keep.
    fn keep(&mut self, path: PathId, paths: &PathTable, newly: &mut Vec<PathId>) {
        let Some(entry) = self.entries.get(&path).cloned() else {
            return;
        };
        self.kept.entries.insert(path, entry.clone());
        self.kept.unkept_targets.remove(&path);
        if !entry.is_inheritable() {
            self.kept.left_out.insert(path);
        }
        for read in linked_reads(path, &entry, paths) {
            newly.extend(kept_path(&read));
            self.kept.readers.entry(read).or_default().insert(path);
        }
        for read in back_reads(path, &entry, paths) {
            self.add_back_reader(read, path);
        }
    }

    fn forget_reader(&mut self, read: &Site, reader: PathId) {
        if let Some(readers) = self.kept.readers.get_mut(read) {
            readers.remove(&reader);
            if readers.is_empty() {
                self.kept.readers.remove(read);
            }
        }
    }

    /// Notes the kept entry at `reader` as a back reader of `read`, whose
    /// path is an unkept target while it has no kept entry.
    fn add_back_reader(&mut self, read: Site, reader: PathId) {
        let target = kept_path(&read).expect("a back read is of a node or a declaration");
        self.kept
            .back_readers
            .entry(read)
            .or_default()
            .insert(reader);
        if !self.kept.entries.contains_key(&target) {
            self.kept.unkept_targets.insert(target);
        }
    }

    /// Forgets `reader` as a back reader of `read`; a path no kept entry
    /// back-reads any more is no unkept target.
    fn forget_back_reader(&mut self, read: &Site, reader: PathId) {
        if let Some(readers) = self.kept.back_readers.get_mut(read) {
            readers.remove(&reader);
            if readers.is_empty() {
                self.kept.back_readers.remove(read);
            }
        }
        let target = kept_path(read).expect("a back read is of a node or a declaration");
        if !self.is_back_read(target) {
            self.kept.unkept_targets.remove(&target);
        }
    }

    /// Whether some kept entry back-reads the node at `path` or its
    /// declaration.
    fn is_back_read(&self, path: PathId) -> bool {
        let back_read = |read: Read| self.kept.back_readers.contains_key(&Site::Read(read));
        back_read(Read::Node(path)) || back_read(Read::Declaration(path))
    }

    /// The height of `entry`, the answer at `path`: one past the greatest
    /// among the entries of this index at the places it read, back reads
    /// apart, inherited ones not yet confirmed included.
    fn height_of(&self, path: PathId, entry: &Entry, paths: &PathTable) -> u64 {
        let read = linked_reads(path, entry, paths)
            .filter_map(|read| kept_path(&read))
            .filter_map(|read| self.entries.get(&read))
            .map(|read| read.height);
        read.max().unwrap_or(0) + 1
    }

    /// Raises each kept entry a new snapshot may inherit that read the node
    /// at `path`, or its declaration, and is not above it, to one above it,
    /// and so on to what read those, so that every such entry lies above
    /// what it read. One a new snapshot does not inherit has no place in
    /// the order a confirmation takes entries in, and is passed by. Back
    /// reads are no links, so the readers it follows meet no ring: only a
    /// read back from a run's declared children could close one. How many
    /// entries it raised.
    fn raise_readers(&mut self, path: PathId) -> u64 {
        let mut raised = 0;
        let mut risen = vec![path];
        while let Some(read) = risen.pop() {
            let height = self.entries.get(&read).map_or(0, |entry| entry.height);
            let readers: Vec<_> = self
                .kept_readers(&Site::Read(Read::Node(read)))
                .chain(self.kept_readers(&Site::Read(Read::Declaration(read))))
                .collect();
            for reader in readers {
                let rises = self
                    .entries
                    .get(&reader)
                    .is_some_and(|entry| entry.height <= height && entry.is_inheritable());
                if !rises {
                    continue;
                }
                self.amend(reader, |entry| entry.height = height + 1);
                raised += 1;
                risen.push(reader);
            }
        }
        raised
    }

    /// Files `entry` at `path` in place of what was filed there, in the
    /// kept entries too if the path is kept. The kept entry it replaced,
    /// if any.
    fn put(&mut self, path: PathId, entry: Entry) -> Option<Entry> {
        let replaced = if self.kept.keepers.contains_key(&path) {
            self.kept.entries.insert(path, entry.clone())
        } else {
            None
        };
        self.entries.insert(path, entry);
        replaced
    }

    /// Changes the entry filed at `path` by `change`, the kept one alike.
    fn amend(&mut self, path: PathId, change: impl Fn(&mut Entry)) {
        for entries in [&mut self.entries, &mut self.kept.entries] {
            if let Some(entry) = entries.get_mut(&path) {
                change(entry);
            }
        }
    }

    /// Files `entry` at `path`, in place of what was filed there, if
    /// anything, one above what it read; it counts as answered from then
    /// on. A path that is kept keeps the new entry: what it reads is kept
    /// before what the kept one read is let go, so that what both read
    /// stays kept throughout. Each kept entry that read it and is not
    /// above it is raised, as `raise_readers` says. How many other entries
    /// filing it touched: those raised, and the inherited entries not yet
    /// confirmed that only what the kept one read kept, which leave.
    fn file(&mut self, path: PathId, mut entry: Entry, paths: &PathTable) -> u64 {
        if let Some(settled) = &mut self.settled {
            settled.insert(path);
        }
        entry.height = self.height_of(path, &entry, paths);
        let kept = self.kept.keepers.contains_key(&path);
        let new_reads: Vec<_> = linked_reads(path, &entry, paths).collect();
        let new_back_reads: Vec<_> = back_reads(path, &entry, paths).collect();
        let inheritable = entry.is_inheritable();
        let old = self.put(path, entry);
        if self.opened.is_some() {
            return 0;
        }
        let mut touched = self.raise_readers(path);
        if !kept {
            return touched;
        }
        self.kept.unkept_targets.remove(&path);
        for read in &new_back_reads {
            self.add_back_reader(read.clone(), path);
        }
        if inheritable {
            self.kept.left_out.remove(&path);
        } else {
            self.kept.left_out.insert(path);
        }
        for read in &new_reads {
            self.kept
                .readers
                .entry(read.clone())
                .or_default()
                .insert(path);
            if let Some(kept) = kept_path(read) {
                self.add_keeper(kept, paths);
            }
        }
        let Some(old) = old else {
            return touched;
        };
        for read in back_reads(path, &old, paths) {
            if !new_back_reads.contains(&read) {
                self.forget_back_reader(&read, path);
            }
        }
        for read in linked_reads(path, &old, paths).collect::<Vec<_>>() {
            if !new_reads.contains(&read) {
                self.forget_reader(&read, path);
            }
            if let Some(kept) = kept_path(&read) {
                touched += self.remove_keeper(kept, paths);
            }
        }
        touched
    }
}

#[derive(Default)]
pub(crate) struct Indexes {
    by_state: BTreeMap<StateId, Index>,
    /// How many views have been opened.
    views: u64,
    /// How many answers have been filed.
    filed: u64,
    /// The last final answer at each path (contract 5.7): the most recent
    /// the core gave there in any snapshot of the session, outside any
    /// view, handed only to a run outside any view; a run under a view is
    /// handed nothing and runs cold. It keeps no result alive.
    last: BTreeMap<PathId, Last>,
}

/// Whether `state` is outside any view: only there does a final answer
/// become last at its path, and only a run there is handed it (contract
/// 5.7, as ruled).
fn outside_views(state: StateId) -> bool {
    state.view.is_none()
}

/// The pointer to the last final answer at a path, and that answer's
/// content and what it read, which own no result.
struct Last {
    pointer: Pointer,
    content: Content,
    reads: Reads,
}

impl Last {
    fn of(entry: &Entry) -> Self {
        Last {
            pointer: Pointer::to(&entry.outcome, entry.kept.as_ref()),
            content: entry.content,
            reads: Arc::clone(&entry.reads),
        }
    }
}

/// What a run is handed from the last final answer at its path (contract
/// 5.6, 5.7, as ruled, esc-10572-4): its outcome and the state kept beside
/// it, which its body is given and which stays beside a result returning
/// it again where the run kept none; and that answer's content, which such
/// a result keeps.
pub(crate) struct LastResult {
    pub given: Given,
    pub content: Content,
}

/// The last final answer at a run's path (contract 5.7): what the run is
/// handed, and what that answer read in its own state.
pub(crate) struct LastAnswer {
    pub result: LastResult,
    pub reads: Reads,
}

impl Indexes {
    /// The index of `snapshot`, made empty if it has none.
    ///
    /// # Panics
    ///
    /// If a limit setting of `snapshot` is not a u64.
    pub fn open(&mut self, snapshot: &Snapshot) {
        self.by_state
            .entry(StateId::of(snapshot.id()))
            .or_insert_with(|| Index {
                inputs: snapshot.inputs().clone(),
                limits: Limits::of(snapshot.inputs()),
                level: Dependence::NONE,
                entries: OrdMap::new(),
                declarers: OrdMap::new(),
                declared_by_run: OrdMap::new(),
                opened: None,
                kept: Kept::default(),
                settled: None,
                left_unconfirmed: Vec::new(),
            });
    }

    /// Opens the index of `snapshot`, edited from the snapshot `from`, with
    /// what is kept in the index of `from` (contract 4.4): its kept entries,
    /// shared in structure, each to count as answered only once it is
    /// confirmed, and what keeps them.
    ///
    /// # Panics
    ///
    /// If the index of `from` was never opened or has been dropped, or if a
    /// limit setting of `snapshot` is not a u64.
    pub fn inherit(&mut self, snapshot: &Snapshot, from: SnapshotId) {
        let source = self.of(StateId::of(from));
        let index = Index {
            inputs: snapshot.inputs().clone(),
            limits: Limits::of(snapshot.inputs()),
            level: Dependence::NONE,
            entries: source.kept.entries.clone(),
            declarers: OrdMap::new(),
            declared_by_run: OrdMap::new(),
            opened: None,
            kept: source.kept.clone(),
            settled: Some(BTreeSet::new()),
            left_unconfirmed: Vec::new(),
        };
        self.by_state.insert(StateId::of(snapshot.id()), index);
    }

    /// Opens an empty index for a new view in `parent`, which the run of
    /// the node at `opener` in that state opened, supposing `own`: it has
    /// the parent's inputs and limit settings, its level is one past the
    /// parent's, and it supposes what the parent supposes, each place at
    /// the level it was supposed at, and `own` at its own level, which
    /// wins at a place both name.
    ///
    /// # Panics
    ///
    /// If the index of `parent` was never opened or has been dropped.
    pub fn open_view(
        &mut self,
        parent: StateId,
        opener: PathId,
        own: BTreeMap<PathId, Supposed>,
    ) -> StateId {
        let enclosing = self.of(parent);
        let (inputs, level) = (enclosing.inputs.clone(), enclosing.level.inside());
        let mut supposed = enclosing
            .opened
            .as_ref()
            .map(|opened| opened.supposed.clone())
            .unwrap_or_default();
        supposed.extend(own.into_iter().map(|(path, own)| (path, (own, level))));
        let index = Index {
            limits: Limits::of(&inputs),
            inputs,
            level,
            entries: OrdMap::new(),
            declarers: OrdMap::new(),
            declared_by_run: OrdMap::new(),
            opened: Some(Opened {
                opener,
                parent,
                supposed,
            }),
            kept: Kept::default(),
            settled: None,
            left_unconfirmed: Vec::new(),
        };
        self.views += 1;
        let state = StateId {
            snapshot: parent.snapshot,
            view: Some(ViewId(self.views)),
        };
        self.by_state.insert(state, index);
        state
    }

    /// The state the run of the node at `path` is in, where `path` is the
    /// opener of `state`'s view or of a view `state`'s view was opened
    /// inside (contract 7.7); none where it is the opener of none.
    ///
    /// # Panics
    ///
    /// If the index of `state`, or of a state it was opened inside, was
    /// never opened or has been dropped.
    pub fn opener_runs_in(&self, state: StateId, path: PathId) -> Option<StateId> {
        let mut at = self.of(state);
        while let Some(opened) = &at.opened {
            if opened.opener == path {
                return Some(opened.parent);
            }
            at = self.of(opened.parent);
        }
        None
    }

    /// Drops the index of `state`, a view whose opener's run has ended.
    pub fn close(&mut self, state: StateId) {
        self.by_state.remove(&state);
    }

    /// Whether the index of `state` is kept.
    pub fn is_open(&self, state: StateId) -> bool {
        self.by_state.contains_key(&state)
    }

    /// The answers in `state` that read the place at `path`, as
    /// `Index::readers` gives them; none where `state` has no index.
    pub fn readers(&self, state: StateId, path: PathId, paths: &PathTable) -> Vec<Path> {
        match self.by_state.get(&state) {
            Some(index) => index.readers(path, paths),
            None => Vec::new(),
        }
    }

    /// What the answer at `path` in `state` read, as `Index::reads` gives
    /// it; nothing where `state` has no index.
    pub fn reads(&self, state: StateId, path: PathId, paths: &PathTable) -> Vec<HostRead> {
        match self.by_state.get(&state) {
            Some(index) => index.reads(path, paths),
            None => Vec::new(),
        }
    }

    /// # Panics
    ///
    /// If the index of `state` was never opened or has been dropped.
    pub fn of(&self, state: StateId) -> &Index {
        self.by_state.get(&state).unwrap_or_else(|| lost(state))
    }

    /// Files the final answer at `path` in the index of `state`, next in
    /// the order answers are filed, one above what it read. How many other
    /// entries filing it touched: kept entries that read it, raised above
    /// it, and inherited entries not yet confirmed that leave the index
    /// with what the answer it replaced read.
    ///
    /// # Panics
    ///
    /// If the index of `state` was never opened or has been dropped, or if
    /// `entry` depended on a substitution deeper than `state`'s own: a state
    /// sees no substitution of a view opened inside it.
    pub fn file(
        &mut self,
        state: StateId,
        path: PathId,
        mut entry: Entry,
        paths: &PathTable,
    ) -> u64 {
        let Some(index) = self.by_state.get_mut(&state) else {
            lost(state)
        };
        assert!(
            entry.dependence <= index.level,
            "an answer in {state:?} depends on no substitution deeper than its own level {:?}, \
             but the one at {path:?} depended at {:?}",
            index.level,
            entry.dependence,
        );
        self.filed += 1;
        entry.seq = self.filed;
        if outside_views(state) {
            self.last.insert(path, Last::of(&entry));
        }
        index.file(path, entry, paths)
    }

    /// What the run at `key` is handed from last time (contract 5.7, as
    /// ruled): the last final answer at its path, outside any view, with
    /// the state kept beside it, its content and what it read; none where
    /// there is none or its result is gone, and none for a run under a
    /// view, which runs cold.
    pub fn previous(&self, key: NodeKey) -> Option<LastAnswer> {
        if !outside_views(key.state) {
            return None;
        }
        let last = self.last.get(&key.path)?;
        Some(LastAnswer {
            result: LastResult {
                given: last.pointer.given()?,
                content: last.content,
            },
            reads: Arc::clone(&last.reads),
        })
    }

    /// The outcome of the last final answer at `path` (contract 9: a
    /// pending answer's "last result this path had"): the most recent the
    /// core gave there in any snapshot of the session, outside any view;
    /// none where there is none or its result is gone.
    pub fn last_final(&self, path: PathId) -> Option<Outcome<Erased>> {
        let last = self.last.get(&path)?;
        Some(last.pointer.given()?.outcome)
    }

    /// Adds a keeper to the path at `key`, a node a live request on its
    /// snapshot demands (contract 4.4).
    ///
    /// # Panics
    ///
    /// If the index of `key`'s state was never opened or has been dropped.
    pub fn keep_demand(&mut self, key: NodeKey, paths: &PathTable) {
        self.of_mut(key.state).add_keeper(key.path, paths);
    }

    /// Takes a keeper from the path at `key`: the demand of a request that
    /// has ended, or of a live request on the snapshot a new one was
    /// edited from, which the new one took over (`kept::take_over`). With
    /// what only it kept, an inherited entry not yet confirmed leaves the
    /// index. How many left.
    ///
    /// # Panics
    ///
    /// If the index of `key`'s state was never opened or has been dropped.
    pub fn release_keeper(&mut self, key: NodeKey, paths: &PathTable) -> u64 {
        self.of_mut(key.state).remove_keeper(key.path, paths)
    }

    /// Makes the inherited entry at `key`, whose reads were all found as
    /// they were, count as answered: `entry`, as it was inherited. One that
    /// left the index meanwhile is filed again. How many other entries that
    /// touched, as filing says.
    ///
    /// # Panics
    ///
    /// If the index of `key`'s state was never opened or has been dropped.
    pub fn confirm(&mut self, key: NodeKey, entry: Entry, paths: &PathTable) -> u64 {
        let index = self.of_mut(key.state);
        match &mut index.settled {
            Some(settled) if index.entries.contains_key(&key.path) => {
                settled.insert(key.path);
                if outside_views(key.state) {
                    self.last.insert(key.path, Last::of(&entry));
                }
                0
            }
            _ => self.file(key.state, key.path, entry, paths),
        }
    }

    /// Removes the inherited entry at `key`, never confirmed: one left out
    /// of what a new snapshot inherits, or passed over. How many inherited
    /// entries not yet confirmed left the index: it, and those only it
    /// kept.
    ///
    /// # Panics
    ///
    /// If the index of `key`'s state was never opened or has been dropped.
    pub fn remove_unconfirmed(&mut self, key: NodeKey, paths: &PathTable) -> u64 {
        self.of_mut(key.state).remove_unconfirmed(key.path, paths)
    }

    /// Makes every entry of the index of `state` count as answered: each
    /// inherited entry not removed is confirmed, its reads being as they
    /// were.
    ///
    /// # Panics
    ///
    /// If the index of `state` was never opened or has been dropped.
    pub fn end_confirming(&mut self, state: StateId) {
        let index = self.of_mut(state);
        index.settled = None;
        index.left_unconfirmed.clear();
    }

    /// Takes the inherited entries of the index of `state` some kept entry
    /// back-reads that have left it not yet confirmed since they were last
    /// taken.
    ///
    /// # Panics
    ///
    /// If the index of `state` was never opened or has been dropped.
    pub fn take_left_unconfirmed(&mut self, state: StateId) -> Vec<PathId> {
        mem::take(&mut self.of_mut(state).left_unconfirmed)
    }

    fn of_mut(&mut self, state: StateId) -> &mut Index {
        self.by_state.get_mut(&state).unwrap_or_else(|| lost(state))
    }

    /// Files `declaration` as that of the node at `path` in the index of
    /// `state`, which declares a child: within a state a node has one
    /// declaration.
    ///
    /// # Panics
    ///
    /// If the index of `state` was never opened or has been dropped.
    pub fn file_declarer(&mut self, state: StateId, path: PathId, declaration: &Arc<Declaration>) {
        let Some(index) = self.by_state.get_mut(&state) else {
            lost(state)
        };
        index
            .declarers
            .entry(path)
            .or_insert_with(|| Arc::clone(declaration));
    }

    /// Files `declared` as what the child at `path` in the index of `state`
    /// was declared as by the running body or lookup that declares it:
    /// within a state a child keeps the first declaration filed.
    ///
    /// # Panics
    ///
    /// If the index of `state` was never opened or has been dropped.
    pub fn file_declared_by_run(&mut self, state: StateId, path: PathId, declared: &Declared) {
        self.of_mut(state)
            .declared_by_run
            .entry(path)
            .or_insert_with(|| declared.clone());
    }

    /// The snapshots with an index that `live` says are not live: those
    /// whose indexes `prune` with `live` would drop.
    pub fn not_live(&self, live: impl Fn(SnapshotId) -> bool) -> BTreeSet<SnapshotId> {
        self.by_state
            .keys()
            .map(|state| state.snapshot)
            .filter(|snapshot| !live(*snapshot))
            .collect()
    }

    /// Drops the index of each state on a snapshot `live` says is not live,
    /// returning those snapshots.
    pub fn prune(&mut self, live: impl Fn(SnapshotId) -> bool) -> BTreeSet<SnapshotId> {
        let mut dropped = BTreeSet::new();
        self.by_state.retain(|state, _| {
            let kept = live(state.snapshot);
            if !kept {
                dropped.insert(state.snapshot);
            }
            kept
        });
        dropped
    }

    pub fn clear(&mut self) {
        self.by_state.clear();
        self.last.clear();
    }

    /// The key of each stored failure and absent outcome an entry of an
    /// open index, confirmed or not, was answered from (`Entry::stored_at`):
    /// what keeps such a result in the store (contract 5.5). An entry that
    /// answers with an equal failure, or absent, from elsewhere, or that
    /// no body produced, keeps nothing.
    pub fn failure_and_absent_keys(&self) -> impl Iterator<Item = Key> + '_ {
        let entries = self
            .by_state
            .values()
            .flat_map(|index| index.entries.values());
        entries
            .filter(|entry| !matches!(entry.outcome, Outcome::Value(_)))
            .filter_map(|entry| entry.stored_at)
    }
}

/// Refuses work on a state whose index is gone: work on a state keeps its
/// index.
pub(crate) fn lost(state: StateId) -> ! {
    panic!("work on a state keeps its index, and {state:?} has none")
}

impl Fingerprinted for ViewId {
    fn describe(&self, canon: &mut Canon) -> Described {
        canon.serial(Serial::View(self.0));
        Ok(())
    }
}

impl Fingerprinted for StateId {
    fn describe(&self, canon: &mut Canon) -> Described {
        let StateId { snapshot, view } = self;
        canon.item(snapshot)?;
        canon.item(view)
    }
}

impl Fingerprinted for NodeKey {
    fn describe(&self, canon: &mut Canon) -> Described {
        let NodeKey { state, path } = self;
        canon.item(state)?;
        canon.item(path)
    }
}

impl Fingerprinted for Place {
    fn describe(&self, canon: &mut Canon) -> Described {
        match self {
            Place::OwnDeclaration => {
                canon.tag("own declaration");
                Ok(())
            }
            Place::Read(read) => canon.tag("read").item(read),
        }
    }
}

impl Fingerprinted for Views {
    fn describe(&self, canon: &mut Canon) -> Described {
        match self {
            Views::NoneOpened => {
                canon.tag("no view");
                Ok(())
            }
            Views::Opened(trials) => canon.tag("views").item(trials),
        }
    }
}

/// An entry, its outcome named by its content; an entry with state kept
/// beside it is never described.
impl Fingerprinted for Entry {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Entry {
            outcome: _,
            declaration,
            content,
            children_declared,
            dependence,
            reads,
            seq,
            height,
            views,
            run_declarers,
            claim,
            kept,
            asked_last_time,
            stored_at,
            engines,
        } = self;
        canon.quiet(kept.is_none())?;
        canon.item(declaration)?;
        canon.item(content)?;
        canon.item(children_declared)?;
        canon.item(dependence)?;
        canon.item(reads)?;
        canon.serial(Serial::Filed(*seq)).number(*height);
        canon.item(views)?;
        canon.item(run_declarers)?;
        canon.item(claim)?;
        canon.flag(*asked_last_time);
        canon.item(stored_at)?;
        canon.item(engines)
    }
}

impl Fingerprinted for Declared {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Declared {
            declaration,
            dependence,
            read,
            run_declarers,
        } = self;
        canon.item(declaration)?;
        canon.item(dependence)?;
        canon.item(read)?;
        canon.item(run_declarers)
    }
}

impl Fingerprinted for Kept {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Kept {
            keepers,
            entries,
            readers,
            back_readers,
            unkept_targets,
            left_out,
        } = self;
        canon.item(keepers)?;
        canon.item(entries)?;
        canon.item(readers)?;
        canon.item(back_readers)?;
        canon.item(unkept_targets)?;
        canon.item(left_out)
    }
}

/// A snapshot's index; a view's is open only while the run that opened it
/// runs, which the fingerprint does not describe. The inputs and limit
/// settings are its snapshot's, which its state names.
impl Fingerprinted for Index {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Index {
            inputs: _,
            limits: _,
            level,
            entries,
            declarers,
            declared_by_run,
            opened,
            kept,
            settled,
            left_unconfirmed,
        } = self;
        canon.quiet(opened.is_none())?;
        canon.item(level)?;
        canon.item(entries)?;
        canon.item(declarers)?;
        canon.item(declared_by_run)?;
        canon.item(kept)?;
        canon.item(settled)?;
        canon.item(left_unconfirmed)
    }
}

/// Every live state's index, and the last final answer at each path whose
/// answer can still be given (`Pointer::resolves`); one that cannot gives
/// nothing, as no answer there does. The counts of views opened and answers
/// filed only number what comes next.
impl Fingerprinted for Indexes {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Indexes {
            by_state,
            views: _,
            filed: _,
            last,
        } = self;
        canon.item(by_state)?;
        let resolving: Vec<_> = last
            .iter()
            .filter(|(_, last)| last.pointer.resolves())
            .collect();
        canon.sequence(resolving.into_iter(), |canon, (path, last)| {
            canon.item(path)?;
            canon.item(last)
        })
    }
}

impl Fingerprinted for Last {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Last {
            pointer,
            content,
            reads,
        } = self;
        canon.item(content)?;
        canon.item(reads)?;
        canon.item(pointer)
    }
}

impl Fingerprinted for LastResult {
    fn describe(&self, canon: &mut Canon) -> Described {
        let LastResult { given, content } = self;
        canon.item(content)?;
        canon.item(given)
    }
}

impl Fingerprinted for Order {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Order { height, seq } = self;
        canon.number(*height).serial(Serial::Filed(*seq));
        Ok(())
    }
}
