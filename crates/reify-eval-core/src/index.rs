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
use crate::declared_children::RunDeclarers;
use crate::dependence::Dependence;
use crate::entry::{Entry, Place, Reads, Supposed, back_reads, kept_path, linked_reads};
use crate::fingerprint::{Canon, Described, Fingerprinted, Serial};
use crate::input::{Input, InputKey};
use crate::kept_race::{self, Raced};
use crate::kept_set::{self, Difference, Kept, Remembered};
use crate::key::Key;
use crate::limits::Limits;
use crate::outcome::{Erased, Outcome};
use crate::path::Path;
use crate::path_table::{PathId, PathTable};
use crate::previous::{Given, Pointer};
use crate::read::Read as HostRead;
use crate::rested_on::{Read, Site};
use crate::snapshot::{Snapshot, SnapshotId};
use crate::step::Step;
use crate::trim::Keepers;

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

/// What a view's index holds beyond a snapshot's: the path of the node
/// whose run opened it, the state that run is in, and the outcome it
/// supposes at each path, with the level of the substitution that
/// supposes it.
struct Opened {
    opener: PathId,
    parent: StateId,
    supposed: BTreeMap<PathId, (Supposed, Dependence)>,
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

/// What a call into the indexes cost beyond its own work, which its
/// caller counts once: the other index entries it touched, and the
/// bookkeeping steps it took (`Counters::bookkeeping_steps`). Filing an
/// answer compares what it read with what the kept answer it replaced
/// read; keeping and letting go of kept entries adds and takes keepers,
/// makes and forgets reader links, and lets entries go.
#[derive(Debug, Clone, Copy, Default)]
#[must_use = "what a call into the indexes cost is counted by the caller"]
pub(crate) struct Cost {
    pub touched: u64,
    pub bookkeeping: u64,
}

impl Cost {
    /// Bookkeeping steps alone, touching no entry.
    fn steps(bookkeeping: u64) -> Self {
        Cost {
            touched: 0,
            bookkeeping,
        }
    }
}

impl std::ops::AddAssign for Cost {
    fn add_assign(&mut self, other: Cost) {
        self.touched += other.touched;
        self.bookkeeping += other.bookkeeping;
    }
}

/// `n`, a count of things the core holds, as a count of steps.
fn counted(n: usize) -> u64 {
    u64::try_from(n).expect("a count of steps fits u64")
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
    /// Those of them a remembered result's list gave its first request,
    /// shared with that result, until the walk takes them: before the ones
    /// `left_unconfirmed` notes, each a bookkeeping step as it is taken.
    left_remembered: Option<Arc<[PathId]>>,
    /// The result the race of a first request on a snapshot edited from
    /// this one gave, for a later such request with an equal demand, if
    /// any; none on a view and on a new snapshot's index when inherited.
    remembered: Option<Remembered>,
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

    /// Whether the entry at `path` is kept: a live demand on it, or a kept
    /// entry's read, keeps it.
    pub fn is_kept(&self, path: PathId) -> bool {
        self.kept.is_kept(path)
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
        self.kept.kept_readers(site)
    }

    /// The kept entries that back-read `site`, by path.
    pub fn back_readers(&self, site: &Site) -> impl Iterator<Item = PathId> + '_ {
        self.kept.back_readers(site)
    }

    /// The kept entries that back-read the node or the declaration of a
    /// path with no kept entry, as `Kept::orphans` finds them.
    pub fn orphans(&self) -> BTreeSet<PathId> {
        self.kept.orphans()
    }

    /// The kept entries a new snapshot does not inherit, by path.
    pub fn left_out(&self) -> Vec<PathId> {
        self.kept.left_out()
    }

    /// How its kept set and entries, just taken over from `source` for its
    /// first request's demand, differ from what `demand` keeps of the kept
    /// set of `source` (`kept_set::differences`, `kept_set::entries_beside`):
    /// none where the take-over was exact. It reads only views no counter
    /// counts, for a check made only with debug assertions on.
    pub fn taken_over_differences(
        &self,
        source: &Index,
        demand: &BTreeSet<PathId>,
        paths: &PathTable,
    ) -> Vec<Difference> {
        let remembered = self.left_remembered.iter().flat_map(|left| left.iter());
        let left: Vec<PathId> = remembered.chain(&self.left_unconfirmed).copied().collect();
        let inherited = source.kept.inherited();
        let mut found = kept_set::differences(inherited, demand, &self.kept, &left, paths);
        found.extend(kept_set::entries_beside(&self.entries, &self.kept));
        found
    }

    /// Where its kept set's roots are not the kept paths with a demand and
    /// no read keeper (`Kept::misplaced_roots`): none while they are exact.
    pub fn misplaced_roots(&self) -> Vec<(PathId, bool)> {
        self.kept.misplaced_roots()
    }

    /// The roots of the kept set it inherited that `demand` drops
    /// (`Inherited::dropped_by`): none where `demand` covers them.
    pub fn dropped_roots(&self, demand: &BTreeSet<PathId>) -> OrdSet<PathId> {
        self.kept.inherited().dropped_by(demand)
    }

    /// Takes the kept set it inherited over whole, for its first request's
    /// `demand`, which covers its roots: a bookkeeping step for each
    /// demand it adds (`Kept::with_demand`).
    fn keep_whole(&mut self, demand: &BTreeSet<PathId>) -> Cost {
        self.kept = Kept::with_demand(self.kept.inherited().clone(), demand);
        Cost::steps(counted(demand.len()))
    }

    /// Takes over what its first request's `demand`, which drops `dropped`
    /// of the roots of the kept set it inherited (`dropped_roots`, at least
    /// one), keeps of that set, as the race of `kept_race` works it
    /// out: its entries are the kept entries the winning loop left, and the
    /// entries that left while a kept entry back-reads them are noted for
    /// the walk. The index entries the race touched and the bookkeeping
    /// steps it took.
    fn take_by_race(
        &mut self,
        demand: &BTreeSet<PathId>,
        dropped: OrdSet<PathId>,
        paths: &PathTable,
    ) -> Raced {
        let raced = kept_race::race(self.kept.inherited(), demand, dropped, paths);
        self.entries = raced.kept.entries().clone();
        self.kept = raced.kept.clone();
        self.left_unconfirmed = raced.left.clone();
        raced
    }

    /// The result remembered on it for a first request with `demand` on a
    /// snapshot edited from its own, if one is and still holds for what
    /// it keeps (`Remembered::holds`).
    fn remembered_for(&self, demand: &BTreeSet<PathId>) -> Option<&Remembered> {
        let remembered = self.remembered.as_ref()?;
        let holds = remembered.demand() == demand && remembered.holds(self.kept.inherited());
        holds.then_some(remembered)
    }

    /// Takes over `taken`, a remembered result's kept set and list, for its
    /// first request: its entries are that set's kept entries.
    fn take_remembered(&mut self, (kept, left): (Kept, Arc<[PathId]>)) {
        self.entries = kept.entries().clone();
        self.kept = kept;
        self.left_remembered = Some(left);
    }

    /// Adds a live demand to `path`, keeping its entry, and what that read,
    /// if it was kept by none. Nothing is kept in a view. The demand added
    /// is a bookkeeping step, and so is what keeping its entry takes
    /// (`keep`, `add_read_keepers`).
    fn add_demand(&mut self, path: PathId, paths: &PathTable) -> u64 {
        if self.opened.is_some() {
            return 0;
        }
        if !self.kept.add_demand(path) {
            return 1;
        }
        let mut newly = Vec::new();
        let linked = self.keep(path, paths, &mut newly);
        1 + linked + self.add_read_keepers(newly, paths)
    }

    /// Adds a read keeper to each of `newly`, keeping the entry of each kept
    /// by none, and so on to what that read. Nothing is kept in a view.
    /// How many bookkeeping steps it took: each read keeper added, and
    /// each reader link made.
    fn add_read_keepers(&mut self, mut newly: Vec<PathId>, paths: &PathTable) -> u64 {
        if self.opened.is_some() {
            return 0;
        }
        let mut steps = 0;
        while let Some(path) = newly.pop() {
            steps += 1;
            if self.kept.add_read_keeper(path) {
                steps += self.keep(path, paths, &mut newly);
            }
        }
        steps
    }

    /// Takes a live demand from `path`, letting its entry go, with what only
    /// that kept, if it was its last keeper. What that cost: the inherited
    /// entries not yet confirmed that left the index so, and, as steps,
    /// the demand taken and what letting go took (`remove_read_keepers`).
    fn remove_demand(&mut self, path: PathId, paths: &PathTable) -> Cost {
        if self.opened.is_some() {
            return Cost::default();
        }
        if !self.kept.remove_demand(path) {
            return Cost::steps(1);
        }
        let (unkept, mut cost) = self.unkeep(path, paths);
        cost.bookkeeping += 1;
        cost += self.remove_read_keepers(unkept, paths);
        cost
    }

    /// Takes a read keeper from each of `released`, letting the entry of
    /// each go, with what only that kept, where it was its last keeper.
    /// What that cost: the inherited entries not yet confirmed that left
    /// the index so, and, as steps, each read keeper taken and what letting
    /// go took (`unkeep`).
    fn remove_read_keepers(&mut self, mut released: Vec<PathId>, paths: &PathTable) -> Cost {
        if self.opened.is_some() {
            return Cost::default();
        }
        let mut cost = Cost::default();
        while let Some(path) = released.pop() {
            cost.bookkeeping += 1;
            if !self.kept.remove_read_keeper(path) {
                continue;
            }
            let (unkept, unkeeping) = self.unkeep(path, paths);
            cost += unkeeping;
            released.extend(unkept);
        }
        cost
    }

    /// Lets the entry at `path` go from the kept entries, forgetting it as
    /// a reader. An inherited entry not yet confirmed leaves the index with
    /// it, since it was never given as an answer, and is noted for the walk
    /// if some kept entry back-reads it. Gives the paths its reads kept,
    /// each to lose a keeper, and what it cost: an entry that left the
    /// index is an index entry touched; each reader link forgotten is a
    /// bookkeeping step, and so is the kept entry let go where it stays in
    /// the index.
    fn unkeep(&mut self, path: PathId, paths: &PathTable) -> (Vec<PathId>, Cost) {
        let left = !self.is_settled(path) && self.entries.remove(&path).is_some();
        if left && self.kept.is_back_read(path) {
            self.left_unconfirmed.push(path);
        }
        let touched = u64::from(left);
        let Some((released, forgotten)) = self.kept.unkeep(path, paths) else {
            return (
                Vec::new(),
                Cost {
                    touched,
                    bookkeeping: 0,
                },
            );
        };
        let bookkeeping = forgotten + u64::from(!left);
        (
            released,
            Cost {
                touched,
                bookkeeping,
            },
        )
    }

    /// Removes the inherited entry at `path`, not yet confirmed and never
    /// to be: left out of what a new snapshot inherits, or passed over. The
    /// paths its reads kept lose a keeper each. What that cost: the
    /// inherited entries not yet confirmed that left the index, it and
    /// those only it kept, and the steps letting them go took.
    fn remove_unconfirmed(&mut self, path: PathId, paths: &PathTable) -> Cost {
        let (released, mut cost) = self.unkeep(path, paths);
        for released in released {
            cost += self.remove_read_keepers(vec![released], paths);
        }
        cost
    }

    /// Keeps the entry filed at `path`, if any, and links it as a reader of
    /// each place it read, listing in `newly` each path those reads keep.
    /// How many reader links it made, each a bookkeeping step.
    fn keep(&mut self, path: PathId, paths: &PathTable, newly: &mut Vec<PathId>) -> u64 {
        let Some(entry) = self.entries.get(&path).cloned() else {
            return 0;
        };
        self.kept.keep(path, entry, paths, newly)
    }

    /// The height of `entry`, the answer at `path`, and whether something
    /// above it may change it (`Entry::may_change_from_above`), both from
    /// the entries of this index at the places it read, back reads apart,
    /// inherited ones not yet confirmed included: one past the greatest
    /// height among them; and whether one of them carries the mark, or lies
    /// at or under a child that a run declared which is neither the run at
    /// `path` nor one that declared the way down to it.
    fn place_in_order(&self, path: PathId, entry: &Entry, paths: &PathTable) -> (u64, bool) {
        let read = linked_reads(path, entry, paths)
            .filter_map(|read| kept_path(&read))
            .filter_map(|read| self.entries.get(&read));
        read.fold((1, false), |(height, from_above), read| {
            (
                height.max(read.height + 1),
                from_above || read.may_change_beyond(&entry.run_declarers, path),
            )
        })
    }

    /// Raises each kept entry a new snapshot may inherit that read the node
    /// at `path`, or its declaration, and is not above it, to one above it,
    /// and sets the mark `Entry::may_change_from_above` on each that what it
    /// read there gives it to, and so on to what read those raised or
    /// marked, so that every such entry lies above what it read and carries
    /// each mark that comes to it from there. One a new snapshot does not
    /// inherit has no place in the order a confirmation takes entries in,
    /// and is passed by. Back reads are no links, so the readers it follows
    /// meet no ring: only a read back from a run's declared children could
    /// close one. What that cost: each entry it raised is an index entry
    /// touched, and each other reader it looked at is a bookkeeping step,
    /// one it only marked included.
    fn raise_readers(&mut self, path: PathId) -> Cost {
        let mut cost = Cost::default();
        let mut risen = vec![path];
        while let Some(at) = risen.pop() {
            let Some(read) = self.entries.get(&at).cloned() else {
                continue;
            };
            let readers: Vec<_> = self
                .kept_readers(&Site::Read(Read::Node(at)))
                .chain(self.kept_readers(&Site::Read(Read::Declaration(at))))
                .collect();
            for reader in readers {
                let placed = self.entries.get(&reader);
                let placed = placed.filter(|entry| entry.is_inheritable());
                let rises = placed.is_some_and(|entry| entry.height <= read.height);
                let marked = placed.is_some_and(|entry| {
                    !entry.may_change_from_above
                        && read.may_change_beyond(&entry.run_declarers, reader)
                });
                match rises {
                    true => cost.touched += 1,
                    false => cost.bookkeeping += 1,
                }
                if rises || marked {
                    self.amend(reader, |entry| {
                        entry.height = entry.height.max(read.height + 1);
                        entry.may_change_from_above |= marked;
                    });
                    risen.push(reader);
                }
            }
        }
        cost
    }

    /// Files `entry` at `path` in place of what was filed there, in the
    /// kept entries too if the path is kept. The kept entry it replaced,
    /// if any.
    fn put(&mut self, path: PathId, entry: Entry) -> Option<Entry> {
        let replaced = self.kept.put(path, &entry);
        self.entries.insert(path, entry);
        replaced
    }

    /// Changes the entry filed at `path` by `change`, the kept one alike.
    fn amend(&mut self, path: PathId, change: impl Fn(&mut Entry)) {
        if let Some(entry) = self.entries.get_mut(&path) {
            change(entry);
        }
        self.kept.amend(path, change);
    }

    /// Files `entry` at `path`, in place of what was filed there, if
    /// anything, at its place in the order a confirmation takes entries in
    /// (`place_in_order`); it counts as answered from then on. A path that
    /// is kept keeps the new entry, and what it reads is compared with what
    /// the kept one read, place by place (`Compared`): each place it reads
    /// more often than the kept one did is kept first, and only then is each
    /// place it reads less often let go, so that what both read stays kept
    /// throughout and nothing is done there. Each kept entry that read it is
    /// raised above it and marked where it has to be, as `raise_readers`
    /// says. What filing it cost: the other entries it touched, those raised
    /// and the inherited entries not yet confirmed that only what the kept
    /// one read kept, which leave; and as bookkeeping steps, each read of
    /// the kept entry and of the new one compared, each reader
    /// `raise_readers` looked at and did not raise, each reader link made or
    /// forgotten, and what adding and taking read keepers took
    /// (`add_read_keepers`, `remove_read_keepers`).
    fn file(&mut self, path: PathId, mut entry: Entry, paths: &PathTable) -> Cost {
        if let Some(settled) = &mut self.settled {
            settled.insert(path);
        }
        (entry.height, entry.may_change_from_above) = self.place_in_order(path, &entry, paths);
        let kept = self.kept.is_kept(path);
        let new_reads: Vec<_> = linked_reads(path, &entry, paths).collect();
        let new_back_reads: Vec<_> = back_reads(path, &entry, paths).collect();
        let inheritable = entry.is_inheritable();
        let old = self.put(path, entry);
        if self.opened.is_some() {
            return Cost::default();
        }
        let mut cost = self.raise_readers(path);
        if !kept {
            return cost;
        }
        self.kept.refiled(path, inheritable);
        let (old_reads, old_back_reads): (Vec<_>, Vec<_>) = match &old {
            Some(old) => (
                linked_reads(path, old, paths).collect(),
                back_reads(path, old, paths).collect(),
            ),
            None => (Vec::new(), Vec::new()),
        };
        if old.is_some() {
            cost.bookkeeping += [&old_reads, &old_back_reads, &new_reads, &new_back_reads]
                .iter()
                .map(|reads| counted(reads.len()))
                .sum::<u64>();
        }
        let linked = Compared::of(&old_reads, &new_reads);
        let back = Compared::of(&old_back_reads, &new_back_reads);
        for read in back.gained(&new_back_reads) {
            self.kept.add_back_reader(read.clone(), path);
            cost.bookkeeping += 1;
        }
        for read in linked.gained(&new_reads) {
            self.kept.add_reader(read.clone(), path);
            cost.bookkeeping += 1;
            if let Some(kept) = kept_path(read) {
                cost.bookkeeping += self.add_read_keepers(vec![kept], paths);
            }
        }
        for read in back.lost(&old_back_reads) {
            if back.gone(read) {
                self.kept.forget_back_reader(read, path);
                cost.bookkeeping += 1;
            }
        }
        for read in linked.lost(&old_reads) {
            if linked.gone(read) {
                self.kept.forget_reader(read, path);
                cost.bookkeeping += 1;
            }
            if let Some(kept) = kept_path(read) {
                cost += self.remove_read_keepers(vec![kept], paths);
            }
        }
        cost
    }
}

/// How many times the kept answer that filing replaces, and the answer
/// filed in its place, read each place, of one class of their reads
/// (linked or back reads): a read keeper, a reader or a back reader
/// changes only where the two differ. A read keeper is one read, so a
/// place read twice holds two; a reader is linked once however often.
struct Compared<'a>(BTreeMap<&'a Site, [usize; 2]>);

impl<'a> Compared<'a> {
    fn of(old: &'a [Site], new: &'a [Site]) -> Self {
        let mut counts: BTreeMap<&Site, [usize; 2]> = BTreeMap::new();
        for read in old {
            counts.entry(read).or_default()[0] += 1;
        }
        for read in new {
            counts.entry(read).or_default()[1] += 1;
        }
        Compared(counts)
    }

    /// The reads of `new`, the new answer's, in order, beyond as many at
    /// each place as the kept answer read there.
    fn gained<'b>(&'b self, new: &'b [Site]) -> impl Iterator<Item = &'b Site> + 'b {
        self.beyond(new, 0)
    }

    /// The reads of `old`, the kept answer's, in order, beyond as many at
    /// each place as the new answer reads there.
    fn lost<'b>(&'b self, old: &'b [Site]) -> impl Iterator<Item = &'b Site> + 'b {
        self.beyond(old, 1)
    }

    /// The reads of `reads`, in order, beyond as many at each place as the
    /// answer counted at `other` read there.
    fn beyond<'b>(
        &'b self,
        reads: &'b [Site],
        other: usize,
    ) -> impl Iterator<Item = &'b Site> + 'b {
        let mut seen: BTreeMap<&Site, usize> = BTreeMap::new();
        reads.iter().filter(move |read| {
            let seen = seen.entry(read).or_default();
            *seen += 1;
            self.0.get(read).is_none_or(|counts| *seen > counts[other])
        })
    }

    /// Whether the new answer reads `read` nowhere.
    fn gone(&self, read: &Site) -> bool {
        self.0.get(read).is_none_or(|counts| counts[1] == 0)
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
                left_remembered: None,
                remembered: None,
            });
    }

    /// Opens the index of `snapshot`, edited from the snapshot `from`, with
    /// what is kept in the index of `from` (contract 4.4): its kept entries,
    /// shared in structure, each to count as answered only once it is
    /// confirmed, and the reads among them that keep them, but none of the
    /// demands on `from`: the new snapshot's first request takes the set
    /// over for its own demand (`kept::take_over`) before anything reads it.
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
            entries: source.kept.entries().clone(),
            declarers: OrdMap::new(),
            declared_by_run: OrdMap::new(),
            opened: None,
            kept: source.kept.inheriting(),
            settled: Some(BTreeSet::new()),
            left_unconfirmed: Vec::new(),
            left_remembered: None,
            remembered: None,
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
            left_remembered: None,
            remembered: None,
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
    /// the order answers are filed, one above what it read. What filing it
    /// cost (`Index::file`): the other entries it touched, kept entries
    /// that read it, raised above it, and inherited entries not yet
    /// confirmed that leave the index with what the answer it replaced
    /// read; and the bookkeeping steps it took.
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
    ) -> Cost {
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

    /// Adds a live demand to the path at `key`, a node a live request on
    /// its snapshot demands (contract 4.4). How many bookkeeping steps that
    /// took (`Index::add_demand`).
    ///
    /// # Panics
    ///
    /// If the index of `key`'s state was never opened or has been dropped.
    #[must_use = "the bookkeeping steps are counted by the caller"]
    pub fn keep_demand(&mut self, key: NodeKey, paths: &PathTable) -> u64 {
        self.of_mut(key.state).add_demand(key.path, paths)
    }

    /// Takes a live demand from the path at `key`, the demand of a request
    /// that has ended or no longer demands it. With what only it kept, an
    /// inherited entry not yet confirmed leaves the index. What that cost
    /// (`Index::remove_demand`): those that left, and the bookkeeping steps.
    ///
    /// # Panics
    ///
    /// If the index of `key`'s state was never opened or has been dropped.
    pub fn release_keeper(&mut self, key: NodeKey, paths: &PathTable) -> Cost {
        self.of_mut(key.state).remove_demand(key.path, paths)
    }

    /// Makes the inherited entry at `key`, whose reads were all found as
    /// they were, count as answered: `entry`, as it was inherited. One that
    /// left the index meanwhile is filed again. What that cost, as filing
    /// says.
    ///
    /// # Panics
    ///
    /// If the index of `key`'s state was never opened or has been dropped.
    pub fn confirm(&mut self, key: NodeKey, entry: Entry, paths: &PathTable) -> Cost {
        let index = self.of_mut(key.state);
        match &mut index.settled {
            Some(settled) if index.entries.contains_key(&key.path) => {
                settled.insert(key.path);
                if outside_views(key.state) {
                    self.last.insert(key.path, Last::of(&entry));
                }
                Cost::default()
            }
            _ => self.file(key.state, key.path, entry, paths),
        }
    }

    /// Removes the inherited entry at `key`, never confirmed: one left out
    /// of what a new snapshot inherits, or passed over. What that cost
    /// (`Index::remove_unconfirmed`): the inherited entries not yet
    /// confirmed that left the index, it and those only it kept, and the
    /// bookkeeping steps.
    ///
    /// # Panics
    ///
    /// If the index of `key`'s state was never opened or has been dropped.
    pub fn remove_unconfirmed(&mut self, key: NodeKey, paths: &PathTable) -> Cost {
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
        index.left_remembered = None;
    }

    /// Whether the index of `state` keeps only what `demanded` demands:
    /// one demand at each of its paths and none elsewhere, and no entry
    /// unsettled. It reads only views no counter counts, for a check made
    /// only with debug assertions on.
    ///
    /// # Panics
    ///
    /// If the index of `state` was never opened or has been dropped.
    pub fn kept_only_by(&self, state: StateId, demanded: &BTreeSet<PathId>) -> bool {
        let index = self.of(state);
        !index.is_confirming() && index.kept.is_demanded_once_at_each(demanded)
    }

    /// Empties the kept set of the index of `state`, with its remembered
    /// result, in one step: what letting go each demand of its snapshot's
    /// last request leaves where every entry is settled.
    ///
    /// # Panics
    ///
    /// If the index of `state` was never opened or has been dropped.
    pub fn let_go_kept(&mut self, state: StateId) {
        let index = self.of_mut(state);
        index.kept = Kept::default();
        index.remembered = None;
    }

    /// The roots of the kept set the index of `state` inherited that
    /// `demand` drops (`Index::dropped_roots`): none where `demand` covers
    /// them.
    ///
    /// # Panics
    ///
    /// If the index of `state` was never opened or has been dropped.
    pub fn dropped_roots(&self, state: StateId, demand: &BTreeSet<PathId>) -> OrdSet<PathId> {
        self.of(state).dropped_roots(demand)
    }

    /// The index of `state` takes the kept set it inherited over whole for
    /// its first request's `demand` (`Index::keep_whole`). What that cost:
    /// a bookkeeping step for each demand added.
    ///
    /// # Panics
    ///
    /// If the index of `state` was never opened or has been dropped.
    pub fn keep_whole(&mut self, state: StateId, demand: &BTreeSet<PathId>) -> Cost {
        self.of_mut(state).keep_whole(demand)
    }

    /// The index of `state` takes over what its first request's `demand`,
    /// which drops `dropped` of its roots (`dropped_roots`, at least one),
    /// keeps of the kept set it inherited from the index of the snapshot
    /// `from`, by the race (`Index::take_by_race`); the race's result is
    /// remembered on the index of `from` in place of what was (and so
    /// frees that), keyed by clones of the maps it was raced over. What
    /// that cost: the index entries the race touched and the steps it took
    /// (`kept_race::Raced`), and, outside the race's steps, a bookkeeping
    /// step for each demand its removing loop's copy of the inherited set
    /// is given before it starts (`Kept::with_demand`).
    ///
    /// # Panics
    ///
    /// If either index was never opened or has been dropped.
    pub fn take_by_race(
        &mut self,
        state: StateId,
        from: SnapshotId,
        demand: BTreeSet<PathId>,
        dropped: OrdSet<PathId>,
        paths: &PathTable,
    ) -> Cost {
        let raced_over = self.of(StateId::of(from)).kept.inherited().clone();
        let raced = self.of_mut(state).take_by_race(&demand, dropped, paths);
        let cost = Cost {
            touched: raced.touched,
            bookkeeping: raced.bookkeeping + counted(demand.len()),
        };
        let left = Arc::from(raced.left);
        let remembered = Remembered::new(raced_over, demand, raced.kept, left);
        self.of_mut(StateId::of(from)).remembered = Some(remembered);
        cost
    }

    /// Whether the index of the snapshot `from` holds a remembered result
    /// for `demand` that still holds (`Index::remembered_for`).
    ///
    /// # Panics
    ///
    /// If the index of `from` was never opened or has been dropped.
    pub fn has_remembered(&self, from: SnapshotId, demand: &BTreeSet<PathId>) -> bool {
        self.of(StateId::of(from)).remembered_for(demand).is_some()
    }

    /// The index of `state` takes over, for its first request's `demand`,
    /// the result remembered on the index of the snapshot `from`, which
    /// still holds for it (`has_remembered`): it touches no index entry,
    /// and each demand of `demand` it so takes is a bookkeeping step.
    ///
    /// # Panics
    ///
    /// If either index was never opened or has been dropped, or if no
    /// such result holds.
    pub fn take_remembered(
        &mut self,
        state: StateId,
        from: SnapshotId,
        demand: &BTreeSet<PathId>,
    ) -> Cost {
        let source = self.of(StateId::of(from));
        let taken = source
            .remembered_for(demand)
            .expect("a remembered result taken still holds")
            .taken();
        self.of_mut(state).take_remembered(taken);
        Cost::steps(counted(demand.len()))
    }

    /// Takes the inherited entries of the index of `state` some kept entry
    /// back-reads that have left it not yet confirmed since they were last
    /// taken: those a remembered result's list gave it, shared, if any,
    /// and those noted since.
    ///
    /// # Panics
    ///
    /// If the index of `state` was never opened or has been dropped.
    pub fn take_left_unconfirmed(
        &mut self,
        state: StateId,
    ) -> (Option<Arc<[PathId]>>, Vec<PathId>) {
        let index = self.of_mut(state);
        let remembered = index.left_remembered.take();
        (remembered, mem::take(&mut index.left_unconfirmed))
    }

    /// How the index of `state`, just taken over from the index of the
    /// snapshot `from` for its first request's demand, differs from what
    /// `demand` keeps of `from`'s kept set (`Index::taken_over_differences`).
    ///
    /// # Panics
    ///
    /// If either index was never opened or has been dropped.
    pub fn taken_over_differences(
        &self,
        state: StateId,
        from: SnapshotId,
        demand: &BTreeSet<PathId>,
        paths: &PathTable,
    ) -> Vec<Difference> {
        let source = self.of(StateId::of(from));
        self.of(state).taken_over_differences(source, demand, paths)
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

    /// How many entries the open indexes hold, confirmed or not: the
    /// entries `failure_and_absent_keys` looks at.
    pub fn entries_held(&self) -> u64 {
        let held = self.by_state.values().map(|index| index.entries.len());
        counted(held.sum())
    }

    /// What a trim or a store budget's check keeps (contract 5.5), worked
    /// out once every remembered result that no longer holds for its index
    /// is let go: so that no such result, which can never be taken, is the
    /// last holder of a value either sees. One that still holds holds
    /// nothing its index does not, its entries being among the index's
    /// kept entries. A remembered result is freed here, by a racing first
    /// request that replaces it, by the one-step end of its index's
    /// snapshot's last request, or with its index; no counter counts the
    /// freeing.
    pub fn trim_keepers(&mut self) -> Keepers {
        for index in self.by_state.values_mut() {
            let stale = (index.remembered.as_ref())
                .is_some_and(|remembered| !remembered.holds(index.kept.inherited()));
            if stale {
                index.remembered = None;
            }
        }
        Keepers::of(self.failure_and_absent_keys())
    }

    /// The key of each stored failure and absent outcome an entry of an
    /// open index, confirmed or not, was answered from (`Entry::stored_at`):
    /// what keeps such a result in the store (contract 5.5). An entry that
    /// answers with an equal failure, or absent, from elsewhere, or that
    /// no body produced, keeps nothing.
    fn failure_and_absent_keys(&self) -> impl Iterator<Item = Key> + '_ {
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

/// A snapshot's index; a view's is open only while the run that opened it
/// runs, which the fingerprint does not describe. The inputs and limit
/// settings are its snapshot's, which its state names. The entries left
/// not yet confirmed are two lists, described apart: those a remembered
/// result's list gave a first request, and those noted since or by its own
/// race; each entry of the first is a bookkeeping step as the walk takes
/// it up (`Counters::bookkeeping_steps`), and one of the second is not, so
/// two indexes holding one entry in either list have unlike futures. No
/// shared list is described as an empty one, which the walk takes alike. A
/// remembered result is described by its demand where it still holds, and
/// as nothing where it does not, since then it can never be taken; the
/// result is what its race gives, which the index and that demand decide.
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
            left_remembered,
            remembered,
        } = self;
        canon.quiet(opened.is_none())?;
        canon.item(level)?;
        canon.item(entries)?;
        canon.item(declarers)?;
        canon.item(declared_by_run)?;
        canon.item(kept)?;
        canon.item(settled)?;
        let remembered_left: &[PathId] = left_remembered.as_deref().unwrap_or_default();
        canon.item(remembered_left)?;
        canon.item(left_unconfirmed)?;
        let holding = remembered
            .as_ref()
            .filter(|held| held.holds(kept.inherited()));
        canon.item(&holding.map(|held| held.demand().clone()))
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
