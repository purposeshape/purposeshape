//! Confirming what a new snapshot inherited (contract 4.4), outward from
//! the places that changed. The kept readers of a changed place are dirty.
//! Dirty entries are taken one at a time, in the order of their keys
//! (`entry::Order`), in which every entry lies after what it read, and the
//! entry whose turn it is is re-checked, whether or not a demanded path
//! waits on it, so that work follows the change (contract 4.4). What it may
//! do there is its cheap part: a costly step for it waits for a demanded
//! path, and where it needs one it is deferred, which is how a node waits.
//! A deferred entry's readers become dirty, each to re-check it on its own
//! behalf if it still reads it, and are then deferred in turn where no
//! demanded path waits on them. One case keeps the walk's older test
//! (decision D4 of docs/prds/evaluation-core-one-cheap-look.md): a child
//! that its parent's run declared is re-checked if a live request demands
//! it, or if its declarer read nothing before it that is not as it was;
//! otherwise it is deferred to its declarer. For that test an inherited
//! entry not reached yet counts as it was only below the frontier, the
//! least key of the entry decided on and of those being worked on, since
//! one above it may yet change; and, while another entry is still to be
//! settled, only where nothing above it may change it. A run that declared
//! it or the way down to it may, and so may one that declared, directly or
//! through others, something it read: what a node at or under a child a run
//! declared reads of its declaration links nothing (contract 4.4, 7.1), so
//! it can lie below that run's node (`Entry::may_change_from_above`).
//! A re-check reads the entry's recorded reads again, in order: all as they
//! were confirms it, and the first that differs answers it again. A child's
//! read of its own declaration also differs where it is now declared
//! otherwise, by its declarer's run or by its value, since its run
//! declarers decide which of its reads are back reads. An entry whose
//! content or declaration came out otherwise makes the readers of that
//! dirty. Once no dirty entry is left, the deferred entries no reader
//! re-checked are passed over, and every inherited entry never made dirty
//! is confirmed with no work: nothing it read changed.
//!
//! A snapshot edited from one whose walk had not ended starts from what
//! that walk still had to check as well as from its own edit (contract
//! 4.4, third bullet): the entries it had dirty, deferred or being worked
//! on are dirty again, and the inputs it was walking from and the nodes it
//! found altered count as changed. That is the second bullet's rule per
//! entry, "every input that has changed since the entry was last
//! confirmed": an entry the source had not confirmed is reached from what
//! the source's walk still had to check, not only from inputs, since the
//! source may already have answered again, with a new content, a node it
//! reads, whose re-check in the new snapshot then finds nothing changed.
//!
//! A back read (`index`), a child's own declaration taken from its
//! declarer's record or a declaration read from an ancestor whose run
//! declared the way down, links nothing, so the walk covers it: an answer
//! whose record of declared children differs at a step makes the entry at
//! that step dirty, whatever became of its content; a changed declaration,
//! an entry deferred, and an entry that left the index not yet confirmed
//! make their back readers dirty; and an entry whose back-read node was not
//! inherited with it starts dirty (`kept`). A child is re-checked only through its
//! declarer: a reader deferred is no reason to re-check what it read.
//! Where the walk re-checks a child on its declarer's behalf, or the
//! declarer's re-check reaches its read of the child, the declarer read
//! nothing before the child that is not as it was, so the child is
//! declared again as recorded, as the run would declare it (O2).

use std::collections::BTreeSet;
use std::mem;
use std::sync::Arc;

use crate::content::Content;
use crate::declared_children::RunDeclarers;
use crate::entry::{Entry, Order, Place, read_keys};
use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::index::Index;
use crate::input::InputKey;
use crate::kinds::Kinds;
use crate::path_table::{PathId, PathTable};
use crate::resolve::{DeclaredBelow, declared_below, declared_content, root_declaration};
use crate::rested_on::{Read, Site};
use crate::step::Step;

/// The confirmation of one new snapshot's inherited entries.
pub(crate) struct Walk {
    /// The inputs the edit changed, and those a source walk taken over was
    /// still walking from.
    changed: Arc<BTreeSet<InputKey>>,
    /// The dirty inherited entries.
    dirty: BTreeSet<PathId>,
    /// The dirty entries by their keys when they became dirty; a key
    /// only rises, so one taken that has risen since is put back.
    queue: BTreeSet<(Order, PathId)>,
    /// The inherited entries deferred, which only a reader's re-check
    /// confirms or answers again.
    deferred: BTreeSet<PathId>,
    /// The nodes whose answer is not as it was inherited: answered with
    /// another content or declaration, or left out; and those a source walk
    /// taken over found so, which can only make the walk defer an entry it
    /// would otherwise re-check for a reader.
    altered: BTreeSet<PathId>,
    /// The dirty entry being re-checked or answered again; the next is
    /// taken only once it counts as answered.
    current: Option<PathId>,
    /// The inherited entries being re-checked or answered again, for the
    /// walk or for a reader.
    working: BTreeSet<PathId>,
}

/// What becomes of a dirty entry.
pub(crate) enum Decision {
    Recheck,
    /// Re-check it as the child the declarer at this path records: that
    /// declarer, a reader of it, read nothing before it that is not as it
    /// was, so its run would declare it again so (O2).
    RecheckDeclaredBy(PathId),
    Defer,
}

/// What deciding on a dirty entry looked at (`Walk::decide`).
pub(crate) struct Looked {
    /// The kept readers looked at, each an index entry touched.
    pub readers: u64,
    /// The entries being worked on folded into the frontier, and the
    /// recorded reads examined, each a bookkeeping step.
    pub examined: u64,
}

/// How an entry answered in a new snapshot differs from the one inherited
/// at its path: in its content, which its node's readers read; in its
/// declaration, which the readers below it that were passed its bindings
/// read (PRD 13.2 point 30); or in the children its run declared, at each
/// step where the two records differ (contract 7.1).
#[derive(Clone)]
pub(crate) struct Change {
    content: bool,
    declaration: bool,
    children: Vec<Step>,
}

impl Change {
    /// No change: an inherited entry confirmed, or an answer at a path
    /// nothing was inherited at.
    pub const NONE: Change = Change {
        content: false,
        declaration: false,
        children: Vec::new(),
    };

    /// How `answered` differs from `inherited`, if anything was inherited.
    pub fn between(inherited: Option<&Entry>, answered: &Entry) -> Change {
        let Some(inherited) = inherited else {
            return Change::NONE;
        };
        let declaration = |entry: &Entry| entry.declaration.as_deref().map(Content::of_declaration);
        let children = &inherited.children_declared;
        Change {
            content: inherited.content != answered.content,
            declaration: declaration(inherited) != declaration(answered),
            children: children.differing_steps(&answered.children_declared),
        }
    }

    /// The steps at which the children the two answers' runs declared
    /// differ.
    pub fn children(&self) -> &[Step] {
        &self.children
    }
}

impl Walk {
    /// The walk over the index `index`, just inherited, from the sites
    /// `changed_sites`: the inputs in `changed_inputs`, which the edit
    /// changed, and the nodes, declarations and declared children of the
    /// entries left out and of those whose limit check may come out
    /// otherwise under the new snapshot's settings; each of `orphans`
    /// starts dirty. Where the snapshot
    /// it was inherited from was still being confirmed, `outstanding` is
    /// that walk, and the new one takes over what it still had to check:
    /// its changed inputs and altered nodes, and, dirty again, each entry
    /// it had dirty, deferred or being worked on that `index` inherited.
    /// With the walk, the bookkeeping steps of taking that walk over: each
    /// altered node and each changed input it copied, and each entry the
    /// walk had dirty, deferred or being worked on, which it looks at
    /// whether or not `index` inherited it.
    pub fn start(
        changed_inputs: Arc<BTreeSet<InputKey>>,
        changed_sites: &[Site],
        orphans: &BTreeSet<PathId>,
        outstanding: Option<&Walk>,
        index: &Index,
    ) -> (Self, u64) {
        let taken_over = outstanding.map_or(0, |source| {
            let behind = source.dirty.len() + source.deferred.len() + source.working.len();
            (source.altered.len() + source.changed.len() + behind) as u64
        });
        let (changed, altered) = match outstanding {
            Some(source) => {
                let inputs = source.changed.union(&changed_inputs).cloned();
                (Arc::new(inputs.collect()), source.altered.clone())
            }
            None => (changed_inputs, BTreeSet::new()),
        };
        let mut walk = Walk {
            changed,
            dirty: BTreeSet::new(),
            queue: BTreeSet::new(),
            deferred: BTreeSet::new(),
            altered,
            current: None,
            working: BTreeSet::new(),
        };
        for path in outstanding.into_iter().flat_map(Walk::behind) {
            walk.dirty(path, index);
        }
        for site in changed_sites {
            if let Site::Read(Read::Node(path)) = site {
                walk.altered.insert(*path);
            }
            walk.dirty_readers(site, index);
        }
        for orphan in orphans {
            walk.dirty(*orphan, index);
        }
        (walk, taken_over)
    }

    /// The entries it has still to bring up to date: those dirty, deferred
    /// or being worked on.
    fn behind(&self) -> impl Iterator<Item = PathId> + '_ {
        let dirty = self.dirty.iter().chain(&self.deferred);
        dirty.chain(&self.working).copied()
    }

    /// Makes the inherited entry at `path` dirty, if it is not confirmed
    /// yet.
    fn dirty(&mut self, path: PathId, index: &Index) {
        if let Some(entry) = index.unconfirmed(path)
            && self.dirty.insert(path)
        {
            self.queue.insert((entry.order(), path));
        }
    }

    fn dirty_readers(&mut self, site: &Site, index: &Index) {
        for reader in index.kept_readers(site) {
            self.dirty(reader, index);
        }
    }

    /// Makes dirty each kept entry that back-reads `site`.
    fn dirty_back_readers(&mut self, site: &Site, index: &Index) {
        for reader in index.back_readers(site) {
            self.dirty(reader, index);
        }
    }

    /// Makes dirty each kept entry that back-reads the node at `path`, its
    /// declaration or the children its run declared.
    fn dirty_back_readers_of(&mut self, path: PathId, index: &Index) {
        for site in Site::of_node(path) {
            self.dirty_back_readers(&site, index);
        }
    }

    /// The dirty entry being re-checked or answered again, if any.
    pub fn current(&self) -> Option<PathId> {
        self.current
    }

    /// Whether some inherited entry is being re-checked or answered again.
    pub fn is_working(&self) -> bool {
        !self.working.is_empty()
    }

    pub fn is_working_on(&self, path: PathId) -> bool {
        self.working.contains(&path)
    }

    /// The inherited entries being re-checked or answered again.
    pub fn working(&self) -> impl Iterator<Item = PathId> + '_ {
        self.working.iter().copied()
    }

    /// Makes dirty the back readers of each of `left`, inherited entries
    /// that left the index not yet confirmed: what they back-read is gone,
    /// or is answered afresh.
    pub fn left_index(&mut self, left: &[PathId], index: &Index) {
        for path in left {
            self.dirty_back_readers_of(*path, index);
        }
    }

    /// The next dirty entry to decide on, the one of least key of those
    /// still inherited and not yet confirmed, not deferred and not being
    /// worked on; none when no dirty entry is left.
    pub fn next(&mut self, index: &Index) -> Option<PathId> {
        while let Some((order, path)) = self.queue.pop_first() {
            let Some(entry) = index.unconfirmed(path) else {
                self.dirty.remove(&path);
                continue;
            };
            if entry.order() != order {
                self.queue.insert((entry.order(), path));
                continue;
            }
            self.dirty.remove(&path);
            if !self.working.contains(&path) && !self.deferred.contains(&path) {
                return Some(path);
            }
        }
        None
    }

    /// Starts re-checking, or answering again, the inherited entry at
    /// `path`: as the walk's current entry, or for a reader.
    pub fn begin(&mut self, path: PathId, current: bool) {
        self.working.insert(path);
        if current {
            self.current = Some(path);
        }
    }

    /// Decides on the dirty entry at `path`, the walk's turn: it is
    /// re-checked (contract 4.4), unless it is a child its parent's run
    /// declared (decision D4). Such a child is re-checked if a live request
    /// on the snapshot demands it (`demanded`), or if some kept reader of
    /// it read nothing before it that is not as it was below the frontier;
    /// otherwise it is deferred. A reader deferred needs nothing, and is
    /// passed by. The frontier is the least key of the entry at `path` and
    /// of those being worked on. With the decision, what it looked at:
    /// nothing, for an entry that is not such a child.
    pub fn decide(
        &self,
        path: PathId,
        demanded: bool,
        index: &Index,
        paths: &PathTable,
    ) -> (Decision, Looked) {
        let mut looked = Looked {
            readers: 0,
            examined: 0,
        };
        if demanded {
            return (Decision::Recheck, looked);
        }
        let decided = index
            .unconfirmed(path)
            .expect("an entry decided on is inherited and not yet confirmed");
        if !declared_by_its_parent(path, index, paths) {
            return (Decision::Recheck, looked);
        }
        looked.examined += self.working.len() as u64;
        let frontier = self
            .working
            .iter()
            .filter_map(|working| index.unconfirmed(*working))
            .fold(decided.order(), |least, entry| least.min(entry.order()));
        let sites = Site::of_node(path);
        let readers = sites.iter().flat_map(|site| index.kept_readers(site));
        for reader in readers {
            looked.readers += 1;
            if self.deferred.contains(&reader) {
                continue;
            }
            let Some(entry) = index.unconfirmed(reader) else {
                continue;
            };
            let (as_it_was, examined) =
                self.as_it_was_before(reader, entry, path, frontier, index, paths);
            looked.examined += examined;
            if as_it_was {
                let declared_by = entry.declared_child(reader, path, paths).is_some();
                let decision = match declared_by {
                    true => Decision::RecheckDeclaredBy(reader),
                    false => Decision::Recheck,
                };
                return (decision, looked);
            }
        }
        (Decision::Defer, looked)
    }

    /// Whether everything `entry`, inherited at `reader`, read before it
    /// first read the node at `path`, its declaration or the children its
    /// run declared is, as far as the walk knows, as it was, an entry not
    /// reached yet only below `frontier`. With the answer, how many
    /// recorded reads it examined.
    fn as_it_was_before(
        &self,
        reader: PathId,
        entry: &Entry,
        path: PathId,
        frontier: Order,
        index: &Index,
        paths: &PathTable,
    ) -> (bool, u64) {
        let mut examined = 0;
        for site in read_keys(reader, entry, paths) {
            examined += 1;
            let node = match site {
                Site::Read(Read::Input(key)) if self.changed.contains(&key) => {
                    return (false, examined);
                }
                Site::Read(Read::Input(_)) => continue,
                Site::Read(Read::Node(node) | Read::Declaration(node)) | Site::Children(node) => {
                    node
                }
            };
            if node == path {
                return (true, examined);
            }
            if !self.as_it_was(node, reader, frontier, index) {
                return (false, examined);
            }
        }
        (false, examined)
    }

    /// Whether the node at `path`, which the entry inherited at `reader`
    /// read, is, as far as the walk knows, as it was inherited: answered
    /// alike, or inherited and never to change. An inherited entry will not
    /// where it is neither dirty, deferred nor being worked on, its key is
    /// below `frontier`, and nothing above it may change it while another
    /// entry is unsettled. Links go down in the order, so an edit is yet to
    /// reach such an entry only from a node above it whose run declared the
    /// way down to it, or to what it read (contract 4.4, 7.1). `reader` is
    /// no such node: what decided what it declared stands before this read
    /// among its own, and was examined already. A run that declared the way
    /// down to `reader` is: the reads of `reader` cover none of what
    /// decided that.
    fn as_it_was(&self, path: PathId, reader: PathId, frontier: Order, index: &Index) -> bool {
        let unsettled = self.altered.contains(&path)
            || self.deferred.contains(&path)
            || self.working.contains(&path);
        if unsettled {
            return false;
        }
        match index.unconfirmed(path) {
            Some(entry) => {
                let from_above = entry.may_change_beyond(&RunDeclarers::default(), reader);
                !self.dirty.contains(&path)
                    && entry.order() < frontier
                    && (!from_above || self.nothing_else_unsettled())
            }
            None => index.entry(path).is_some(),
        }
    }

    /// Whether no entry is still to be settled but the one decided on,
    /// which `next` took from the dirty ones. A deferred entry counts for
    /// nothing here: `defer` made its readers and back readers dirty, so no
    /// entry left clean rests on it.
    fn nothing_else_unsettled(&self) -> bool {
        self.dirty.is_empty() && self.working.is_empty()
    }

    /// Whether the entry at `path` is deferred: it waits for a reader to
    /// re-check it, or to be passed over at the walk's end.
    pub fn is_deferred(&self, path: PathId) -> bool {
        self.deferred.contains(&path)
    }

    /// Defers the entry at `path`: no reader is known to need it as it is,
    /// so each kept reader becomes dirty and re-checks it, if it still
    /// reads it, on its own behalf, and each back reader becomes dirty,
    /// since the record it reads may yet change. Also what becomes of an
    /// entry whose re-check or new answer was dropped.
    pub fn defer(&mut self, path: PathId, index: &Index) {
        self.deferred.insert(path);
        self.working.remove(&path);
        if self.current == Some(path) {
            self.current = None;
        }
        for site in Site::of_node(path) {
            self.dirty_readers(&site, index);
        }
        self.dirty_back_readers_of(path, index);
    }

    /// Notes that the entry at `path` counts as answered, as `change` says
    /// it differs from the one inherited there: the kept readers of what
    /// changed become dirty, the back readers of a changed declaration or
    /// record of declared children too, and the inherited entry at each of
    /// `children`, the paths at the steps where the two records of
    /// declared children differ.
    pub fn settled(&mut self, path: PathId, change: &Change, children: &[PathId], index: &Index) {
        self.working.remove(&path);
        self.deferred.remove(&path);
        if self.current == Some(path) {
            self.current = None;
        }
        if change.content {
            self.altered.insert(path);
            self.dirty_readers(&Site::Read(Read::Node(path)), index);
        }
        if change.declaration {
            let declaration = Site::Read(Read::Declaration(path));
            self.altered.insert(path);
            self.dirty_readers(&declaration, index);
            self.dirty_back_readers(&declaration, index);
        }
        if !change.children.is_empty() {
            self.dirty_readers(&Site::Children(path), index);
            self.dirty_back_readers(&Site::Children(path), index);
        }
        for child in children {
            self.dirty(*child, index);
        }
    }

    /// The deferred entries no reader re-checked, to be passed over at the
    /// walk's end and removed.
    pub fn passed_over(&self, index: &Index) -> Vec<PathId> {
        let unconfirmed = |path: &&PathId| index.unconfirmed(**path).is_some();
        self.deferred.iter().filter(unconfirmed).copied().collect()
    }
}

/// Whether the entry at `path` is a child its parent's run declared: its
/// parent's entry, inherited or answered in `index`, records it among the
/// children its run declared. The one case in which the walk does not
/// re-check its turn outright (decision D4).
fn declared_by_its_parent(path: PathId, index: &Index, paths: &PathTable) -> bool {
    paths.parent(path).is_some_and(|(parent, _)| {
        let entry = index.unconfirmed(parent).or_else(|| index.entry(parent));
        entry.is_some_and(|entry| entry.declared_child(parent, path, paths).is_some())
    })
}

/// A re-check of an inherited entry: its recorded reads read again, in
/// order, in the new snapshot's index, then what its views read outside
/// them, if it opened any. A node it reads that does not count as answered
/// there is awaited, so it is in the wait relation as a lookup is, a node
/// in progress that is not a body. It never opens a view: where something
/// its views read outside them differs, the node is answered again, and
/// the lookup that answers it checks what its trials rested on.
pub(crate) struct Confirmer {
    entry: Entry,
    /// How many of its reads were found as they were.
    next: usize,
    /// Whether it is queued to be stepped; as a lookup's.
    queued: bool,
}

/// A read a re-check reads again, as the entry records it: its own
/// declaration, a place it or its views read, or the children a node's run
/// declared, which only its views read.
enum Reread<'a> {
    OwnDeclaration,
    Read(&'a Read),
    Children(PathId),
}

/// What a re-check found.
pub(crate) enum Check {
    /// Every read is as it was: the entry is confirmed.
    Same,
    /// A read differs: the node is answered again.
    Differs,
    /// The read it is at awaits the answer at this path.
    Awaits(PathId),
    /// The read it is at is of the child at this path, which the entry
    /// records its run declaring and this state has not declared yet: the
    /// reads before it are as they were, so it is declared again as
    /// recorded (O2), and the re-check stepped again.
    Declares(PathId),
}

impl Confirmer {
    pub fn new(entry: Entry) -> Self {
        Self {
            entry,
            next: 0,
            queued: false,
        }
    }

    /// The inherited entry it reads again.
    pub fn entry(&self) -> &Entry {
        &self.entry
    }

    /// The inherited entry, confirmed.
    pub fn into_entry(self) -> Entry {
        self.entry
    }

    /// Marks it queued: `false` if it already was.
    pub fn queue(&mut self) -> bool {
        !mem::replace(&mut self.queued, true)
    }

    /// Whether it was queued, which from then on it is not.
    pub fn take_queued(&mut self) -> bool {
        mem::take(&mut self.queued)
    }

    /// Reads again, from where it stands, what the entry inherited at
    /// `path` read, in `index`: its own declaration, with the run declarers
    /// it comes with, as `declared_below` gives it, or from its snapshot
    /// input; each node; each declarer's declaration; each input; then each
    /// site its views read outside them alike, the children a node's run
    /// declared as its answer in `index` holds them. It stops at the first
    /// read that differs, or that awaits a node not answered in `index`.
    pub fn check(
        &mut self,
        path: PathId,
        index: &Index,
        paths: &PathTable,
        kinds: &Kinds,
    ) -> Check {
        while let Some((place, recorded)) = self.recorded(self.next) {
            let content = match place {
                Reread::OwnDeclaration => match paths.parent(path) {
                    Some((parent, step)) => {
                        match self.reread_own_declaration(path, parent, step, index, kinds) {
                            Ok(read) => read,
                            Err(check) => return check,
                        }
                    }
                    None => {
                        let root = paths
                            .as_root(path)
                            .expect("a path with no parent is a root");
                        declared_content(&root_declaration(root, index))
                    }
                },
                Reread::Read(Read::Node(node))
                    if self.declares_again(path, *node, index, paths) =>
                {
                    return Check::Declares(*node);
                }
                Reread::Read(Read::Node(node)) => match index.entry(*node) {
                    Some(entry) => entry.content,
                    None => return Check::Awaits(*node),
                },
                Reread::Read(Read::Declaration(declarer)) => match index.declaration(*declarer) {
                    Some(declaration) => Content::of_declaration(declaration),
                    None => return Check::Awaits(*declarer),
                },
                Reread::Read(Read::Input(key)) => index
                    .input(key)
                    .map_or_else(Content::absent, Content::of_input),
                Reread::Children(node) => match index.entry(node) {
                    Some(entry) => Content::of_children(&entry.children_declared),
                    None => return Check::Awaits(node),
                },
            };
            if content != recorded {
                return Check::Differs;
            }
            self.next += 1;
        }
        Check::Same
    }

    /// The entry's read at `at`, counting on from its own reads through
    /// what its views read outside them, with the content recorded there.
    fn recorded(&self, at: usize) -> Option<(Reread<'_>, Content)> {
        let own = &self.entry.reads;
        match at.checked_sub(own.len()) {
            None => own.get(at).map(|(place, content)| {
                let reread = match place {
                    Place::OwnDeclaration => Reread::OwnDeclaration,
                    Place::Read(read) => Reread::Read(read),
                };
                (reread, *content)
            }),
            Some(outside) => self.entry.outside().get(outside).map(|(site, content)| {
                let reread = match site {
                    Site::Read(read) => Reread::Read(read),
                    Site::Children(node) => Reread::Children(*node),
                };
                (reread, *content)
            }),
        }
    }

    /// Reads again what the entry inherited at `path`, at `step` below
    /// `parent`, reads as its own declaration in `index`, as
    /// `declared_below` gives it, or ends the re-check: it differs where it
    /// comes with run declarers other than the entry's own, which decide
    /// which of its reads are back reads; it awaits the parent where no run
    /// declared it and the parent is unanswered.
    fn reread_own_declaration(
        &self,
        path: PathId,
        parent: PathId,
        step: &Step,
        index: &Index,
        kinds: &Kinds,
    ) -> Result<Content, Check> {
        let (read, run_declarers) = match declared_below(path, parent, step, index, kinds) {
            Some(DeclaredBelow::ByRun(declared)) => (declared.read, declared.run_declarers),
            Some(DeclaredBelow::ByParent(declared)) => (declared.read, declared.run_declarers),
            None => return Err(Check::Awaits(parent)),
        };
        if run_declarers != self.entry.run_declarers {
            return Err(Check::Differs);
        }
        Ok(read)
    }

    /// Whether `node` is a child the entry inherited at `path` records its
    /// run declaring, and that no run or lookup has declared in `index`.
    fn declares_again(&self, path: PathId, node: PathId, index: &Index, paths: &PathTable) -> bool {
        let recorded = self.entry.declared_child(path, node, paths).is_some();
        recorded && index.declared_by_run(node).is_none()
    }
}

impl Fingerprinted for Walk {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Walk {
            changed,
            dirty,
            queue,
            deferred,
            altered,
            current,
            working,
        } = self;
        canon.item(changed)?;
        canon.item(dirty)?;
        canon.item(queue)?;
        canon.item(deferred)?;
        canon.item(altered)?;
        canon.item(current)?;
        canon.item(working)
    }
}

impl Fingerprinted for Confirmer {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Confirmer {
            entry,
            next,
            queued,
        } = self;
        canon.item(entry)?;
        canon.count(*next).flag(*queued);
        Ok(())
    }
}
