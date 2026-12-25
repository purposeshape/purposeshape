//! The race of a new snapshot's first request whose demand does not cover
//! the roots of what it inherited (contract 4.4): two loops work out the
//! same kept set, each on a copy of its own, and are stepped in turn, one
//! path, one entry or one read a step. One removes what the dropped roots
//! alone kept; the other collects what the new demand keeps. The first to
//! finish gives the new kept set, and the other is dropped, so a first
//! request costs in proportion to the smaller of what leaves and what
//! stays, each entry with its reads.

use std::collections::BTreeSet;

use imbl::OrdSet;

use crate::entry::{Entry, classified_count, classified_read, kept_path};
use crate::kept_set::{Inherited, Kept};
use crate::path_table::{PathId, PathTable};
use crate::rested_on::Site;

/// What a race gave: the kept set of the new snapshot's index, with its
/// demand; the inherited entries that left it while a kept entry
/// back-reads them, as a node or a declaration, in order of path, for the
/// walk to make their back readers dirty; and what the race cost. Each
/// entry of the inherited set the winning loop removed or took in is an
/// index entry touched; every other step of either loop, the loser's
/// included, is a bookkeeping step.
pub(crate) struct Raced {
    pub kept: Kept,
    pub left: Vec<PathId>,
    pub touched: u64,
    pub bookkeeping: u64,
}

/// Races the two loops over `inherited`, what a new snapshot inherited,
/// for its first request's `demand`, which drops `dropped` of the roots
/// of `inherited` (`Inherited::dropped_by`, at least one). The removing
/// loop starts from those roots alone, takes its turn first, and wins a
/// tie.
pub(crate) fn race(
    inherited: &Inherited,
    demand: &BTreeSet<PathId>,
    dropped: OrdSet<PathId>,
    paths: &PathTable,
) -> Raced {
    let mut removing = Removing::new(inherited, demand, dropped);
    let mut collecting = Collecting::new(inherited, demand);
    let mut removing_turn = true;
    loop {
        if removing.finished() {
            return removing.won(collecting.steps);
        }
        if collecting.finished() {
            return collecting.won(removing.steps);
        }
        match removing_turn {
            true => removing.step(paths),
            false => collecting.step(paths),
        }
        removing_turn = !removing_turn;
    }
}

/// An entry whose reads a loop is taking one at a time: the path it is
/// filed at, the entry, and the place among its reads
/// (`entry::classified_read`) of the next.
struct Reading {
    path: PathId,
    entry: Entry,
    next: usize,
}

impl Reading {
    /// The reads of `entry`, filed at `path`, from the first; none if it
    /// read nothing.
    fn of(path: PathId, entry: Entry) -> Option<Self> {
        (classified_count(&entry) > 0).then_some(Reading {
            path,
            entry,
            next: 0,
        })
    }
}

/// Takes the next read from the top of `readings`, popping an entry once
/// its last read is taken: the reader, the site and whether it is a back
/// read.
fn next_read(readings: &mut Vec<Reading>, paths: &PathTable) -> Option<(PathId, Site, bool)> {
    let reading = readings.last_mut()?;
    let (site, back) = classified_read(reading.path, &reading.entry, paths, reading.next)
        .expect("an entry being read has a read at its next place");
    reading.next += 1;
    let reader = reading.path;
    if reading.next == classified_count(&reading.entry) {
        readings.pop();
    }
    Some((reader, site, back))
}

/// The loop that removes, from a copy of the inherited set given the new
/// demand, what each root of it the new demand drops alone kept. A step
/// takes one dropped root, lets one path go with its entry, or forgets
/// one read of an entry let go.
struct Removing {
    kept: Kept,
    /// The roots the new demand drops that it has still to take.
    dropped: OrdSet<PathId>,
    to_let_go: Vec<PathId>,
    readings: Vec<Reading>,
    /// The entries let go that some kept entry still back-reads.
    left: BTreeSet<PathId>,
    steps: u64,
    removed: u64,
}

impl Removing {
    fn new(inherited: &Inherited, demand: &BTreeSet<PathId>, dropped: OrdSet<PathId>) -> Self {
        Removing {
            kept: Kept::with_demand(inherited.clone(), demand),
            dropped,
            to_let_go: Vec::new(),
            readings: Vec::new(),
            left: BTreeSet::new(),
            steps: 0,
            removed: 0,
        }
    }

    fn finished(&self) -> bool {
        self.to_let_go.is_empty() && self.readings.is_empty() && self.dropped.is_empty()
    }

    fn step(&mut self, paths: &PathTable) {
        self.steps += 1;
        if let Some(path) = self.to_let_go.pop() {
            return self.let_go(path);
        }
        if let Some((reader, site, back)) = next_read(&mut self.readings, paths) {
            return self.forget(reader, site, back);
        }
        let root = self
            .dropped
            .remove_min()
            .expect("a loop steps only while it has work");
        self.kept.drop_root(root);
        self.to_let_go.push(root);
    }

    /// Lets the path go, with its kept entry, if any: an entry a kept
    /// entry back-reads is an unkept target, and has left.
    fn let_go(&mut self, path: PathId) {
        let Some(entry) = self.kept.let_go(path) else {
            return;
        };
        self.removed += 1;
        if self.kept.is_back_read(path) {
            self.left.insert(path);
        }
        self.readings.extend(Reading::of(path, entry));
    }

    /// Forgets `reader`'s read of `site`: a linked read releases the
    /// read keeper it was, and a path whose last keeper that was is let go.
    fn forget(&mut self, reader: PathId, site: Site, back: bool) {
        let target = kept_path(&site);
        if back {
            self.kept.forget_back_reader(&site, reader);
            let target = target.expect("a back read is of a node or a declaration");
            if !self.kept.is_unkept_target(target) {
                self.left.remove(&target);
            }
            return;
        }
        self.kept.forget_reader(&site, reader);
        if let Some(target) = target
            && self.kept.remove_read_keeper(target)
        {
            self.to_let_go.push(target);
        }
    }

    fn won(self, other: u64) -> Raced {
        Raced {
            kept: self.kept,
            left: self.left.into_iter().collect(),
            touched: self.removed,
            bookkeeping: self.steps - self.removed + other,
        }
    }
}

/// The loop that collects, into a kept set of its own, what the new
/// demand keeps of the inherited set, taking each entry from it. A step
/// adds the demand on one path, takes one path in with its entry, or
/// links one read of an entry taken in.
struct Collecting<'a> {
    inherited: &'a Inherited,
    kept: Kept,
    demand: std::collections::btree_set::Iter<'a, PathId>,
    to_take: Vec<PathId>,
    readings: Vec<Reading>,
    /// The inherited entries not taken in that some entry taken in
    /// back-reads.
    left: BTreeSet<PathId>,
    steps: u64,
    taken: u64,
}

impl<'a> Collecting<'a> {
    fn new(inherited: &'a Inherited, demand: &'a BTreeSet<PathId>) -> Self {
        Collecting {
            inherited,
            kept: Kept::default(),
            demand: demand.iter(),
            to_take: Vec::new(),
            readings: Vec::new(),
            left: BTreeSet::new(),
            steps: 0,
            taken: 0,
        }
    }

    fn finished(&self) -> bool {
        self.to_take.is_empty() && self.readings.is_empty() && self.demand.len() == 0
    }

    fn step(&mut self, paths: &PathTable) {
        self.steps += 1;
        if let Some(path) = self.to_take.pop() {
            return self.take(path);
        }
        if let Some((reader, site, back)) = next_read(&mut self.readings, paths) {
            return self.link(reader, site, back);
        }
        let path = *self
            .demand
            .next()
            .expect("a loop steps only while it has work");
        if self.kept.add_demand(path) {
            self.to_take.push(path);
        }
    }

    /// Takes the path in, with its inherited entry, if any.
    fn take(&mut self, path: PathId) {
        let Some(entry) = self.inherited.entry(path) else {
            return;
        };
        self.taken += 1;
        self.kept.take_in(path, entry);
        self.left.remove(&path);
        self.readings.extend(Reading::of(path, entry.clone()));
    }

    /// Links `reader` as a reader of `site`: a linked read is a read
    /// keeper, and a path kept by none before it is taken in.
    fn link(&mut self, reader: PathId, site: Site, back: bool) {
        let target = kept_path(&site);
        if back {
            self.kept.add_back_reader(site, reader);
            let target = target.expect("a back read is of a node or a declaration");
            let unkept = self.kept.is_unkept_target(target);
            if unkept && self.inherited.entry(target).is_some() {
                self.left.insert(target);
            }
            return;
        }
        self.kept.add_reader(site, reader);
        if let Some(target) = target
            && self.kept.add_read_keeper(target)
        {
            self.to_take.push(target);
        }
    }

    fn won(self, other: u64) -> Raced {
        Raced {
            kept: self.kept,
            left: self.left.into_iter().collect(),
            touched: self.taken,
            bookkeeping: self.steps - self.taken + other,
        }
    }
}
