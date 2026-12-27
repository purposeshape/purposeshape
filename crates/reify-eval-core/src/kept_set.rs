//! What a snapshot's live requests keep (contract 4.4), kept count by
//! count: the entries they demand and everything those entries read, back
//! reads apart, with who reads what among them. Its index files and lets
//! go the entries; this set only counts keepers and links readers, and
//! says what a path let go kept. At a new snapshot's first request, what
//! it inherited is taken over for its demand: whole where the demand
//! covers its roots, otherwise by the race of `kept_race`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Debug};
use std::sync::Arc;

use imbl::{OrdMap, OrdSet};

use crate::entry::{Entry, Order, back_reads, kept_path, linked_reads};
use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::path_table::{PathId, PathTable};
use crate::rested_on::{Read, Site};

/// What a snapshot's live requests keep (contract 4.4): the entries they
/// demand and everything those entries read, back reads apart. It is kept
/// count by count, as answers are filed and demands come and go, and is
/// worked out from a demand only at a new snapshot's first request, where
/// it is taken over from what that snapshot inherited (`kept_race`). Its
/// keepers are kept apart: the live demands on its own snapshot, and the
/// kept entries that read a path, which are part of what a new snapshot
/// inherits (`Inherited`). A path is kept while either count is above
/// zero.
#[derive(Default, Clone)]
pub(crate) struct Kept {
    /// How many live requests on the index's own snapshot demand each path.
    demands: OrdMap<PathId, usize>,
    inherited: Inherited,
}

/// What of a kept set a new snapshot inherits, shared in structure: all
/// of it but the demands on the snapshot it was edited from.
///
/// `unkept_targets` admits only the targets of a back read of a node or of
/// a declaration, which is how `Kept::is_back_read` and `Kept::orphans`
/// read it. A back read of the children an ancestor's run declared needs
/// no unkept target: a view records a read of those children only beside
/// a read of the ancestor itself (`RestedOn::answered_as_in_own_state`),
/// which is a back read of its node wherever the children read is one.
#[derive(Default, Clone)]
pub(crate) struct Inherited {
    /// How many reads of kept entries, back reads apart, name each path
    /// or its declaration: one keeper for each such read.
    read_keepers: OrdMap<PathId, usize>,
    /// The kept paths with a demand on them and no read keeper: where the
    /// demands of the snapshot that holds them start what is kept.
    roots: OrdSet<PathId>,
    /// The kept entries: the index's own entries at the kept paths, each
    /// exactly as the index holds it. Every write to the index's entries
    /// or to its kept set leaves the two so; `entries_beside` checks that
    /// they agree once a take-over is done, with debug assertions on.
    entries: OrdMap<PathId, Entry>,
    /// Which kept entries read each site, back reads apart.
    readers: OrdMap<Site, OrdSet<PathId>>,
    /// Which kept entries back-read each site: they keep nothing, and are
    /// made dirty through it, never decided on through it.
    back_readers: OrdMap<Site, OrdSet<PathId>>,
    /// The paths some kept entry back-reads, as a node or a declaration,
    /// that have no kept entry: whose back readers a new snapshot cannot
    /// confirm through them.
    unkept_targets: OrdSet<PathId>,
    /// The kept entries a new snapshot does not inherit.
    left_out: OrdSet<PathId>,
}

impl Kept {
    /// What a new snapshot's index holds from its source's kept set until
    /// its first request takes it over: the part a new snapshot inherits,
    /// shared in structure, with no demand.
    pub fn inheriting(&self) -> Kept {
        Kept {
            demands: OrdMap::new(),
            inherited: self.inherited.clone(),
        }
    }

    /// `inherited`, with a demand on each path of `demand`: the kept set a
    /// first request whose demand covers the roots of `inherited` takes
    /// over whole. A path demanded that `inherited` does not keep is a
    /// root with no entry. It adds one demand for each path of `demand`,
    /// each a bookkeeping step its caller counts.
    pub fn with_demand(inherited: Inherited, demand: &BTreeSet<PathId>) -> Kept {
        let mut kept = Kept {
            demands: OrdMap::new(),
            inherited,
        };
        for path in demand {
            kept.add_demand(*path);
        }
        kept
    }

    /// Whether it holds one demand at each of `paths` and none elsewhere.
    pub fn is_demanded_once_at_each(&self, paths: &BTreeSet<PathId>) -> bool {
        let once = |path: &PathId| self.demands.get(path) == Some(&1);
        self.demands.len() == paths.len() && paths.iter().all(once)
    }

    /// What of it a new snapshot inherits.
    pub fn inherited(&self) -> &Inherited {
        &self.inherited
    }

    /// The kept entries, by path.
    pub fn entries(&self) -> &OrdMap<PathId, Entry> {
        &self.inherited.entries
    }

    /// Whether some keeper keeps `path`: a demand, or a read keeper.
    pub fn is_kept(&self, path: PathId) -> bool {
        self.demands.contains_key(&path) || self.inherited.read_keepers.contains_key(&path)
    }

    /// The kept entries that read `site`, back reads apart, by path.
    pub fn kept_readers(&self, site: &Site) -> impl Iterator<Item = PathId> + '_ {
        let readers = self.inherited.readers.get(site);
        readers.into_iter().flatten().copied()
    }

    /// The kept entries that back-read `site`, by path.
    pub fn back_readers(&self, site: &Site) -> impl Iterator<Item = PathId> + '_ {
        let readers = self.inherited.back_readers.get(site);
        readers.into_iter().flatten().copied()
    }

    /// The kept entries that back-read the node or the declaration of a
    /// path with no kept entry: found from those paths, which are kept as
    /// entries come and go, not by walking the kept entries.
    pub fn orphans(&self) -> BTreeSet<PathId> {
        let targets = self.inherited.unkept_targets.iter();
        let reads = targets.flat_map(|path| [Read::Node(*path), Read::Declaration(*path)]);
        let reads = reads.map(Site::Read);
        reads
            .flat_map(|read| self.back_readers(&read).collect::<Vec<_>>())
            .collect()
    }

    /// The kept entries a new snapshot does not inherit, by path.
    pub fn left_out(&self) -> Vec<PathId> {
        self.inherited.left_out.iter().copied().collect()
    }

    /// Adds a live demand to `path`: whether it was kept by none, so that
    /// its entry, and what that read, are to be kept. A path demanded and
    /// read by no kept entry becomes a root.
    pub fn add_demand(&mut self, path: PathId) -> bool {
        let demands = self.demands.entry(path).or_default();
        *demands += 1;
        if *demands > 1 || self.inherited.read_keepers.contains_key(&path) {
            return false;
        }
        self.inherited.roots.insert(path);
        true
    }

    /// Takes a live demand from `path`: whether it was its last keeper, so
    /// that its entry is to be let go, with what only that kept. A root
    /// that loses its last demand is no root.
    ///
    /// # Panics
    ///
    /// If no demand was added to `path`.
    pub fn remove_demand(&mut self, path: PathId) -> bool {
        let demands = self
            .demands
            .get_mut(&path)
            .expect("a demand taken from a path was added to it");
        *demands -= 1;
        if *demands > 0 {
            return false;
        }
        self.demands.remove(&path);
        if self.inherited.read_keepers.contains_key(&path) {
            return false;
        }
        self.inherited.roots.remove(&path);
        true
    }

    /// Adds a read keeper to `path`, one kept entry's read of it or of its
    /// declaration: whether it was kept by none, so that its entry, and what
    /// that read, are to be kept. A root that gains its first read keeper
    /// is no root.
    pub fn add_read_keeper(&mut self, path: PathId) -> bool {
        let keepers = self.inherited.read_keepers.entry(path).or_default();
        *keepers += 1;
        if *keepers > 1 {
            return false;
        }
        let was_root = self.inherited.roots.remove(&path).is_some();
        !was_root && !self.demands.contains_key(&path)
    }

    /// Takes a read keeper from `path`: whether it was its last keeper, so
    /// that its entry is to be let go, with what only that kept. A demanded
    /// path that loses its last read keeper becomes a root.
    ///
    /// # Panics
    ///
    /// If no read keeper was added to `path`.
    pub fn remove_read_keeper(&mut self, path: PathId) -> bool {
        let keepers = self
            .inherited
            .read_keepers
            .get_mut(&path)
            .expect("a read keeper taken from a path was added to it");
        *keepers -= 1;
        if *keepers > 0 {
            return false;
        }
        self.inherited.read_keepers.remove(&path);
        if self.demands.contains_key(&path) {
            self.inherited.roots.insert(path);
            return false;
        }
        true
    }

    /// Takes in a copy of `entry` as the kept entry at `path`, which is
    /// then no unkept target, and is left out of what a new snapshot
    /// inherits if `entry` is not inheritable.
    pub fn take_in(&mut self, path: PathId, entry: &Entry) {
        self.inherited.entries.insert(path, entry.clone());
        self.inherited.unkept_targets.remove(&path);
        if !entry.is_inheritable() {
            self.inherited.left_out.insert(path);
        }
    }

    /// Lets the kept entry at `path`, if any, go, giving it: a path whose
    /// entry left while a kept entry back-reads it becomes an unkept
    /// target.
    pub fn let_go(&mut self, path: PathId) -> Option<Entry> {
        let entry = self.inherited.entries.remove(&path)?;
        self.inherited.left_out.remove(&path);
        if self.is_back_read(path) {
            self.inherited.unkept_targets.insert(path);
        }
        Some(entry)
    }

    /// Takes `path` out of the roots: a root of the inherited set that the
    /// new demand drops, kept by no demand and no read keeper, and so about
    /// to be let go.
    pub fn drop_root(&mut self, path: PathId) {
        debug_assert!(
            !self.is_kept(path),
            "the dropped root {path:?} is still kept: demands {:?}, read keepers {:?}",
            self.demands.get(&path),
            self.inherited.read_keepers.get(&path),
        );
        self.inherited.roots.remove(&path);
    }

    /// Whether `path` is an unkept target: some kept entry back-reads its
    /// node or its declaration, and it has no kept entry.
    pub fn is_unkept_target(&self, path: PathId) -> bool {
        self.inherited.unkept_targets.contains(&path)
    }

    /// Keeps `entry`, the entry filed at `path`, and links it as a reader
    /// of each place it read, listing in `newly` each path those reads
    /// keep. How many reader links it made, back reads included.
    pub fn keep(
        &mut self,
        path: PathId,
        entry: Entry,
        paths: &PathTable,
        newly: &mut Vec<PathId>,
    ) -> u64 {
        self.take_in(path, &entry);
        let mut linked = 0;
        for read in linked_reads(path, &entry, paths) {
            newly.extend(kept_path(&read));
            self.inherited.readers.entry(read).or_default().insert(path);
            linked += 1;
        }
        for read in back_reads(path, &entry, paths) {
            self.add_back_reader(read, path);
            linked += 1;
        }
        linked
    }

    /// Lets the kept entry at `path`, if any, go, forgetting it as a
    /// reader. Where there was one, gives the paths its reads kept, each
    /// to lose a keeper, and how many reader links it forgot, back reads
    /// included.
    pub fn unkeep(&mut self, path: PathId, paths: &PathTable) -> Option<(Vec<PathId>, u64)> {
        let entry = self.let_go(path)?;
        let mut released = Vec::new();
        let mut forgotten = 0;
        for read in linked_reads(path, &entry, paths) {
            self.forget_reader(&read, path);
            released.extend(kept_path(&read));
            forgotten += 1;
        }
        for read in back_reads(path, &entry, paths) {
            self.forget_back_reader(&read, path);
            forgotten += 1;
        }
        Some((released, forgotten))
    }

    /// Notes the kept entry at `reader` as a reader of `read`, back reads
    /// apart.
    pub fn add_reader(&mut self, read: Site, reader: PathId) {
        self.inherited
            .readers
            .entry(read)
            .or_default()
            .insert(reader);
    }

    pub fn forget_reader(&mut self, read: &Site, reader: PathId) {
        if let Some(readers) = self.inherited.readers.get_mut(read) {
            readers.remove(&reader);
            if readers.is_empty() {
                self.inherited.readers.remove(read);
            }
        }
    }

    /// Notes the kept entry at `reader` as a back reader of `read`. The
    /// path of a read of a node or a declaration is an unkept target while
    /// it has no kept entry; a read of a run's children makes none
    /// (`Inherited`).
    pub fn add_back_reader(&mut self, read: Site, reader: PathId) {
        let target = kept_path(&read).expect("a back read is of a node or a declaration");
        let of_node = matches!(read, Site::Read(_));
        self.inherited
            .back_readers
            .entry(read)
            .or_default()
            .insert(reader);
        if of_node && !self.inherited.entries.contains_key(&target) {
            self.inherited.unkept_targets.insert(target);
        }
    }

    /// Forgets `reader` as a back reader of `read`; a path no kept entry
    /// back-reads any more is no unkept target.
    pub fn forget_back_reader(&mut self, read: &Site, reader: PathId) {
        if let Some(readers) = self.inherited.back_readers.get_mut(read) {
            readers.remove(&reader);
            if readers.is_empty() {
                self.inherited.back_readers.remove(read);
            }
        }
        let target = kept_path(read).expect("a back read is of a node or a declaration");
        if !self.is_back_read(target) {
            self.inherited.unkept_targets.remove(&target);
        }
    }

    /// Whether some kept entry back-reads the node at `path` or its
    /// declaration.
    pub fn is_back_read(&self, path: PathId) -> bool {
        let back_read = |read: Read| self.inherited.back_readers.contains_key(&Site::Read(read));
        back_read(Read::Node(path)) || back_read(Read::Declaration(path))
    }

    /// Keeps `entry`, filed at `path` in place of what was filed there, if
    /// the path is kept. The kept entry it replaced, if any.
    pub fn put(&mut self, path: PathId, entry: &Entry) -> Option<Entry> {
        if self.is_kept(path) {
            self.inherited.entries.insert(path, entry.clone())
        } else {
            None
        }
    }

    /// Changes the kept entry at `path`, if any, by `change`.
    pub fn amend(&mut self, path: PathId, change: impl Fn(&mut Entry)) {
        if let Some(entry) = self.inherited.entries.get_mut(&path) {
            change(entry);
        }
    }

    /// The kept path `path` was filed anew: it has a kept entry, so it is
    /// no unkept target, and it is left out of what a new snapshot
    /// inherits as its new entry is, `inheritable` or not.
    pub fn refiled(&mut self, path: PathId, inheritable: bool) {
        self.inherited.unkept_targets.remove(&path);
        if inheritable {
            self.inherited.left_out.remove(&path);
        } else {
            self.inherited.left_out.insert(path);
        }
    }

    /// The paths where `roots` and the kept paths with a demand and no
    /// read keeper differ, each with whether it is a root: none while
    /// every keeper operation keeps the roots exact. It reads every
    /// demand and every root, for a check made only with debug assertions
    /// on.
    pub fn misplaced_roots(&self) -> Vec<(PathId, bool)> {
        let unread = |path: &&PathId| !self.inherited.read_keepers.contains_key(*path);
        let roots: BTreeSet<PathId> = self.demands.keys().filter(unread).copied().collect();
        let held: BTreeSet<PathId> = self.inherited.roots.iter().copied().collect();
        let extra = held.difference(&roots).map(|path| (*path, true));
        let missing = roots.difference(&held).map(|path| (*path, false));
        extra.chain(missing).collect()
    }
}

impl Inherited {
    /// Whether each of its maps is `other`'s, by pointer: two inherited
    /// sets alike at every map. One that kept a clone of the other's maps
    /// tells whether the other has changed since, since a changed map
    /// leaves the shared one and takes another pointer.
    pub fn same_maps(&self, other: &Inherited) -> bool {
        self.read_keepers.ptr_eq(&other.read_keepers)
            && self.roots.ptr_eq(&other.roots)
            && self.entries.ptr_eq(&other.entries)
            && self.readers.ptr_eq(&other.readers)
            && self.back_readers.ptr_eq(&other.back_readers)
            && self.unkept_targets.ptr_eq(&other.unkept_targets)
            && self.left_out.ptr_eq(&other.left_out)
    }

    /// The kept entry at `path`, if any.
    pub fn entry(&self, path: PathId) -> Option<&Entry> {
        self.entries.get(&path)
    }

    /// The roots `demand` drops: each of its roots that `demand` does not
    /// name. None where `demand` covers its roots; then nothing it keeps is
    /// let go, and a first request with that demand takes it whole. It
    /// crosses each path of `demand` off a shared copy of its roots, one
    /// look at each path of `demand`.
    pub fn dropped_by(&self, demand: &BTreeSet<PathId>) -> OrdSet<PathId> {
        let mut dropped = self.roots.clone();
        for path in demand {
            dropped.remove(path);
        }
        dropped
    }
}

/// The result a race gave the first request on a snapshot edited from the
/// snapshot whose index holds it, kept for a later first request with an
/// equal demand on another edit of that snapshot (contract 4.4): it holds
/// while that index's inherited part is still, map by map and by pointer,
/// the one it was raced over. Its kept set is the race's, before anything
/// left out or whose limit check may come out otherwise was removed, and
/// its list the entries that left while a kept entry back-reads them.
#[derive(Clone)]
pub(crate) struct Remembered {
    /// Clones of the maps of the inherited part it was raced over.
    raced_over: Inherited,
    demand: BTreeSet<PathId>,
    kept: Kept,
    left: Arc<[PathId]>,
}

impl Remembered {
    pub fn new(
        raced_over: Inherited,
        demand: BTreeSet<PathId>,
        kept: Kept,
        left: Arc<[PathId]>,
    ) -> Self {
        Remembered {
            raced_over,
            demand,
            kept,
            left,
        }
    }

    /// Whether it still holds for `inherited`, the inherited part of the
    /// index that holds it: whether that is the one it was raced over.
    pub fn holds(&self, inherited: &Inherited) -> bool {
        self.raced_over.same_maps(inherited)
    }

    /// The demand it was raced for.
    pub fn demand(&self) -> &BTreeSet<PathId> {
        &self.demand
    }

    /// What a first request with its demand takes: its kept set, and its
    /// list, shared.
    pub fn taken(&self) -> (Kept, Arc<[PathId]>) {
        (self.kept.clone(), Arc::clone(&self.left))
    }
}

impl Fingerprinted for Kept {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Kept { demands, inherited } = self;
        canon.item(demands)?;
        canon.item(inherited)
    }
}

impl Fingerprinted for Inherited {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Inherited {
            read_keepers,
            roots,
            entries,
            readers,
            back_readers,
            unkept_targets,
            left_out,
        } = self;
        canon.item(read_keepers)?;
        canon.item(roots)?;
        canon.item(entries)?;
        canon.item(readers)?;
        canon.item(back_readers)?;
        canon.item(unkept_targets)?;
        canon.item(left_out)
    }
}
/// A way the kept set a take-over left differs from what the new demand
/// keeps of the source's: the map or set it is in, the path or site at
/// which it differs, and what the take-over left and what the rebuild
/// holds there, as debug text, `-` for nothing.
#[derive(Debug)]
pub(crate) struct Difference {
    pub map: &'static str,
    pub at: String,
    pub taken: String,
    pub rebuilt: String,
}

/// How the kept set `taken`, which a take-over left in a new snapshot's
/// index once it had let go what the source's demand kept and before it
/// removed anything left out or whose limit check may come out otherwise,
/// differs from what `demand`, the new snapshot's, keeps of `source`, the
/// inherited part of the snapshot it was edited from; `left` being the
/// entries the take-over noted as left unconfirmed. The rebuild does not
/// use the keeper operations: it takes the closure of `demand` over the
/// linked reads of `source`'s kept entries, and works every map out from
/// it. It also compares what the walk makes dirty from what left: the
/// orphans together with each kept back reader, at any site of a node, of
/// each source entry that did not stay, against the orphans together with
/// the back readers of `left`. Nothing where the two agree. It reads only
/// views no counter counts, for a check made only with debug assertions
/// on.
pub(crate) fn differences(
    source: &Inherited,
    demand: &BTreeSet<PathId>,
    taken: &Kept,
    left: &[PathId],
    paths: &PathTable,
) -> Vec<Difference> {
    let rebuilt = Rebuilt::of(source, demand, paths);
    let held = &taken.inherited;
    let mut found = Vec::new();
    let demands = taken.demands.iter().map(|(path, n)| (*path, *n)).collect();
    let rebuilt_demands = demand.iter().map(|path| (*path, 1)).collect();
    compare("demands", demands, rebuilt_demands, &mut found);
    let keepers = held.read_keepers.iter().map(|(path, n)| (*path, *n));
    compare(
        "read keepers",
        keepers.collect(),
        rebuilt.read_keepers,
        &mut found,
    );
    let roots = held.roots.iter().map(|path| (*path, ())).collect();
    compare("roots", roots, set(&rebuilt.roots), &mut found);
    let entries = held
        .entries
        .iter()
        .map(|(path, entry)| (*path, entry.order()));
    compare("entries", entries.collect(), rebuilt.entries, &mut found);
    compare("readers", sets(&held.readers), rebuilt.readers, &mut found);
    compare(
        "back readers",
        sets(&held.back_readers),
        rebuilt.back_readers,
        &mut found,
    );
    let unkept = held.unkept_targets.iter().map(|path| (*path, ())).collect();
    compare(
        "unkept targets",
        unkept,
        set(&rebuilt.unkept_targets),
        &mut found,
    );
    let left_out = held.left_out.iter().map(|path| (*path, ())).collect();
    compare("left out", left_out, set(&rebuilt.left_out), &mut found);
    let mut dirty = taken.orphans();
    let sites = left.iter().flat_map(|path| Site::of_node(*path));
    dirty.extend(sites.flat_map(|site| taken.back_readers(&site).collect::<Vec<_>>()));
    let dirty = dirty.into_iter().map(|path| (path, ())).collect();
    compare("dirty at start", dirty, set(&rebuilt.dirty), &mut found);
    found
}

/// How the entries of an index differ from its kept entries, by path and
/// place in the order: none where they agree, as they do once a take-over
/// has let go what the new demand does not keep.
pub(crate) fn entries_beside(entries: &OrdMap<PathId, Entry>, taken: &Kept) -> Vec<Difference> {
    let orders = |entries: &OrdMap<PathId, Entry>| {
        let orders = entries.iter().map(|(path, entry)| (*path, entry.order()));
        orders.collect::<BTreeMap<_, _>>()
    };
    let mut found = Vec::new();
    let kept = orders(&taken.inherited.entries);
    compare("index entries", orders(entries), kept, &mut found);
    found
}

impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Difference {
            map,
            at,
            taken,
            rebuilt,
        } = self;
        write!(
            f,
            "{map} at {at}: the take-over left {taken}, the rebuild holds {rebuilt}"
        )
    }
}

/// What a demand keeps of an inherited part, worked out afresh.
struct Rebuilt {
    read_keepers: BTreeMap<PathId, usize>,
    roots: BTreeSet<PathId>,
    entries: BTreeMap<PathId, Order>,
    readers: BTreeMap<Site, BTreeSet<PathId>>,
    back_readers: BTreeMap<Site, BTreeSet<PathId>>,
    unkept_targets: BTreeSet<PathId>,
    left_out: BTreeSet<PathId>,
    dirty: BTreeSet<PathId>,
}

impl Rebuilt {
    fn of(source: &Inherited, demand: &BTreeSet<PathId>, paths: &PathTable) -> Self {
        let mut kept = BTreeSet::new();
        let mut reached: Vec<PathId> = demand.iter().copied().collect();
        while let Some(path) = reached.pop() {
            if !kept.insert(path) {
                continue;
            }
            if let Some(entry) = source.entries.get(&path) {
                let reads = linked_reads(path, entry, paths);
                reached.extend(reads.filter_map(|read| kept_path(&read)));
            }
        }
        let entries: BTreeMap<PathId, &Entry> = kept
            .iter()
            .filter_map(|path| Some((*path, source.entries.get(path)?)))
            .collect();
        let mut read_keepers = BTreeMap::new();
        let mut readers: BTreeMap<Site, BTreeSet<PathId>> = BTreeMap::new();
        let mut back_readers: BTreeMap<Site, BTreeSet<PathId>> = BTreeMap::new();
        for (path, entry) in &entries {
            for read in linked_reads(*path, entry, paths) {
                if let Some(target) = kept_path(&read) {
                    *read_keepers.entry(target).or_default() += 1;
                }
                readers.entry(read).or_default().insert(*path);
            }
            for read in back_reads(*path, entry, paths) {
                back_readers.entry(read).or_default().insert(*path);
            }
        }
        let roots = demand
            .iter()
            .filter(|path| !read_keepers.contains_key(*path))
            .copied()
            .collect();
        let unkept_targets: BTreeSet<PathId> = back_readers
            .keys()
            .filter_map(|site| match site {
                Site::Read(Read::Node(path) | Read::Declaration(path)) => Some(*path),
                Site::Read(Read::Input(_)) | Site::Children(_) => None,
            })
            .filter(|path| !entries.contains_key(path))
            .collect();
        let left_out = entries
            .iter()
            .filter(|(_, entry)| !entry.is_inheritable())
            .map(|(path, _)| *path)
            .collect();
        let back_read_at = |site: &Site| back_readers.get(site).into_iter().flatten().copied();
        let targets = unkept_targets.iter();
        let orphan_sites = targets.flat_map(|path| [Read::Node(*path), Read::Declaration(*path)]);
        let mut dirty: BTreeSet<PathId> = orphan_sites
            .map(Site::Read)
            .flat_map(|site| back_read_at(&site).collect::<Vec<_>>())
            .collect();
        let departed = source
            .entries
            .keys()
            .filter(|path| !entries.contains_key(*path));
        let sites = departed.flat_map(|path| Site::of_node(*path));
        dirty.extend(sites.flat_map(|site| back_read_at(&site).collect::<Vec<_>>()));
        Rebuilt {
            read_keepers,
            roots,
            entries: entries
                .iter()
                .map(|(path, entry)| (*path, entry.order()))
                .collect(),
            readers,
            back_readers,
            unkept_targets,
            left_out,
            dirty,
        }
    }
}

/// `paths` as a map to nothing, for `compare`.
fn set(paths: &BTreeSet<PathId>) -> BTreeMap<PathId, ()> {
    paths.iter().map(|path| (*path, ())).collect()
}

/// A map of sets of paths as plain sets, for `compare`.
fn sets(map: &OrdMap<Site, OrdSet<PathId>>) -> BTreeMap<Site, BTreeSet<PathId>> {
    let plain = |readers: &OrdSet<PathId>| readers.iter().copied().collect();
    map.iter()
        .map(|(site, readers)| (site.clone(), plain(readers)))
        .collect()
}

/// Notes in `found` each key at which `taken` and `rebuilt` differ.
fn compare<K: Ord + Debug, V: PartialEq + Debug>(
    map: &'static str,
    taken: BTreeMap<K, V>,
    rebuilt: BTreeMap<K, V>,
    found: &mut Vec<Difference>,
) {
    let shown =
        |value: Option<&V>| value.map_or_else(|| "-".to_owned(), |value| format!("{value:?}"));
    let keys: BTreeSet<&K> = taken.keys().chain(rebuilt.keys()).collect();
    for key in keys {
        let (left, right) = (taken.get(key), rebuilt.get(key));
        if left != right {
            found.push(Difference {
                map,
                at: format!("{key:?}"),
                taken: shown(left),
                rebuilt: shown(right),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use imbl::OrdMap;

    use super::{Difference, Kept, differences};
    use crate::content::Content;
    use crate::declared_children::RunDeclarers;
    use crate::dependence::Dependence;
    use crate::entry::{Entry, Place, Views, own_declaration};
    use crate::failure::Failure;
    use crate::outcome::Outcome;
    use crate::path::{Path, Root};
    use crate::path_table::{PathId, PathTable};
    use crate::rested_on::{Read, Site, Trials};

    /// The paths of a design, each a root: `p`, and its readers `w0` and
    /// `w1`; `c`, and `d`, whose run declared the way down to `c`.
    struct Design {
        paths: PathTable,
        p: PathId,
        w0: PathId,
        w1: PathId,
        c: PathId,
        d: PathId,
    }

    fn design() -> Design {
        let mut paths = PathTable::default();
        let mut root = |name: &str| paths.intern(&Path::root(Root::named(name)));
        let (p, w0, w1, c, d) = (root("p"), root("w0"), root("w1"), root("c"), root("d"));
        Design {
            paths,
            p,
            w0,
            w1,
            c,
            d,
        }
    }

    fn content() -> Content {
        Content::of_failure(&Failure::Cycle)
    }

    /// An answer that read its own declaration and then each of `nodes`.
    fn reading(nodes: &[PathId]) -> Entry {
        let own = own_declaration(content());
        let reads = own.iter().cloned();
        let nodes = nodes
            .iter()
            .map(|node| (Place::Read(Read::Node(*node)), content()));
        Entry {
            reads: reads.chain(nodes).collect(),
            ..Entry::settled(
                Outcome::Failure(Failure::Cycle),
                content(),
                Dependence::NONE,
            )
        }
    }

    /// The entries of the chain: `p` read by `w0` and by `w1`.
    fn chain(design: &Design) -> OrdMap<PathId, Entry> {
        let mut entries = OrdMap::new();
        entries.insert(design.p, reading(&[]));
        entries.insert(design.w0, reading(&[design.p]));
        entries.insert(design.w1, reading(&[design.p]));
        entries
    }

    /// The kept set of an index holding `entries` whose live requests
    /// demand `demand`: each demanded path gains a demand, and each entry
    /// kept keeps what it reads, as `Index` drives the keeper operations.
    fn kept(entries: &OrdMap<PathId, Entry>, demand: &[PathId], paths: &PathTable) -> Kept {
        let mut kept = Kept::default();
        for path in demand {
            if !kept.add_demand(*path) {
                continue;
            }
            let mut newly = Vec::new();
            if let Some(entry) = entries.get(path) {
                kept.keep(*path, entry.clone(), paths, &mut newly);
            }
            while let Some(path) = newly.pop() {
                if !kept.add_read_keeper(path) {
                    continue;
                }
                if let Some(entry) = entries.get(&path) {
                    kept.keep(path, entry.clone(), paths, &mut newly);
                }
            }
        }
        kept
    }

    fn demand(paths: &[PathId]) -> BTreeSet<PathId> {
        paths.iter().copied().collect()
    }

    /// Whether `found` names `map` at a place whose text holds `at`.
    fn names(found: &[Difference], map: &str, at: &str) -> bool {
        found
            .iter()
            .any(|difference| difference.map == map && difference.at.contains(at))
    }

    #[test]
    fn the_exact_result_of_keeping_one_reader_differs_in_nothing() {
        let design = design();
        let entries = chain(&design);
        let source = kept(&entries, &[design.w0, design.w1], &design.paths);
        let taken = kept(&entries, &[design.w1], &design.paths);
        let found = differences(
            source.inherited(),
            &demand(&[design.w1]),
            &taken,
            &[],
            &design.paths,
        );
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn a_result_that_still_holds_the_reader_let_go_names_its_entry() {
        let design = design();
        let entries = chain(&design);
        let source = kept(&entries, &[design.w0, design.w1], &design.paths);
        let taken = source.clone();
        let found = differences(
            source.inherited(),
            &demand(&[design.w1]),
            &taken,
            &[],
            &design.paths,
        );
        let w0 = format!("{:?}", design.w0);
        assert!(names(&found, "entries", &w0), "{found:?}");
    }

    #[test]
    fn a_read_keeper_count_off_by_one_names_the_path_and_both_counts() {
        let design = design();
        let entries = chain(&design);
        let source = kept(&entries, &[design.w0, design.w1], &design.paths);
        let mut taken = kept(&entries, &[design.w1], &design.paths);
        taken.add_read_keeper(design.p);
        let found = differences(
            source.inherited(),
            &demand(&[design.w1]),
            &taken,
            &[],
            &design.paths,
        );
        let p = format!("{:?}", design.p);
        let counted = found
            .iter()
            .find(|difference| difference.map == "read keepers" && difference.at.contains(&p));
        let counted =
            counted.unwrap_or_else(|| panic!("no read-keeper difference at p: {found:?}"));
        assert_eq!(
            (counted.taken.as_str(), counted.rebuilt.as_str()),
            ("2", "1"),
            "{counted:?}"
        );
    }

    #[test]
    fn a_result_missing_a_reader_link_names_the_readers() {
        let design = design();
        let entries = chain(&design);
        let source = kept(&entries, &[design.w0, design.w1], &design.paths);
        let mut taken = kept(&entries, &[design.w1], &design.paths);
        taken.forget_reader(&Site::Read(Read::Node(design.p)), design.w1);
        let found = differences(
            source.inherited(),
            &demand(&[design.w1]),
            &taken,
            &[],
            &design.paths,
        );
        let site = format!("{:?}", Site::Read(Read::Node(design.p)));
        assert!(names(&found, "readers", &site), "{found:?}");
    }

    /// `c` reads `p`, and its views read the children `d`'s run declared,
    /// `d` having declared the way down to it: a back read of a children
    /// site alone, with no read of `d` itself beside it.
    #[test]
    fn a_children_back_reader_of_a_departed_entry_the_walk_would_miss_names_the_dirty_set() {
        let design = design();
        let mut entries = chain(&design);
        let outside: Arc<[(Site, Content)]> = Arc::new([(Site::Children(design.d), content())]);
        let c = Entry {
            views: Views::Opened(Some(Trials {
                members: Arc::new([]),
                outside,
            })),
            run_declarers: RunDeclarers::default().with_declarer(design.d),
            ..reading(&[design.p])
        };
        entries.insert(design.c, c);
        entries.insert(design.d, reading(&[]));
        let source = kept(&entries, &[design.c, design.d], &design.paths);
        let taken = kept(&entries, &[design.c], &design.paths);
        let found = differences(
            source.inherited(),
            &demand(&[design.c]),
            &taken,
            &[],
            &design.paths,
        );
        let c = format!("{:?}", design.c);
        assert!(names(&found, "dirty at start", &c), "{found:?}");
    }
}
