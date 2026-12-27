//! What a confirmation keeps of the bodies it started for a node no
//! demanded path waited on (contract 4.4), for the two counters of
//! contract 2.4 that say what became of each: `cheap_parts_run_twice` and
//! `cheap_parts_nobody_came_for` (`Counters`).
//!
//! Only the entry a walk works on can have its own body started while no
//! demanded path waits on it (every other such start waits), so a record
//! is made only there. A record is dropped at a costly step (the body was
//! set aside), or ran to its end. Each record is settled once:
//! - a later start of a body dropped so, in the same snapshot's
//!   confirmation, the host having taken no demand away, is a cheap part
//!   run twice;
//! - a body that a demanded path came for before it ended counts for
//!   nobody;
//! - whatever is still recorded when the walk ends is a cheap part that
//!   nobody came for, but a body that ran to its end whose filed answer
//!   the snapshot's kept entries still keep, which something a demand
//!   keeps rests on;
//! - and so is whatever is still recorded when the snapshot's index is
//!   let go before its walk ended.
//!
//! A new snapshot's first request makes no record and settles none, in
//! whichever way it works out what stays (#12070): no walk is on the new
//! snapshot before it.

use std::collections::BTreeMap;

use crate::counters::Counters;
use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::path_table::PathId;

/// The bodies one walk started for its entry while no demanded path
/// waited on it, by path, and whether the host has taken a demand away
/// from the walk's snapshot since.
#[derive(Default)]
pub(crate) struct CheapParts {
    bodies: BTreeMap<PathId, Cheap>,
    demand_taken: bool,
}

/// What became of a body a walk started for its entry while no demanded
/// path waited on it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Cheap {
    /// It runs, its matter not settled; a demanded path came for it, by a
    /// path below it resolved for one, where `came_for`.
    Running { came_for: bool },
    /// It was set aside at a costly step.
    Dropped,
    /// It ran to its end with no demanded path waiting on it.
    RanToEnd,
}

impl CheapParts {
    /// Notes a body of the node at `path` started, where `cheap`, for the
    /// walk's entry while no demanded path waits on it. A body dropped
    /// earlier at a costly step and started again, the host having taken
    /// no demand away, is a cheap part run twice; one started again after
    /// the host took a demand away is settled uncounted.
    pub fn started(&mut self, path: PathId, cheap: bool, counters: &mut Counters) {
        if self.bodies.get(&path) == Some(&Cheap::Dropped) {
            self.bodies.remove(&path);
            if !self.demand_taken {
                counters.count_cheap_part_run_twice();
            }
        }
        if cheap {
            self.bodies.insert(path, Cheap::Running { came_for: false });
        }
    }

    /// Notes that the body at `path`, if one is recorded running, was set
    /// aside at a costly step.
    pub fn dropped(&mut self, path: PathId) {
        if let Some(cheap) = self.bodies.get_mut(&path)
            && matches!(cheap, Cheap::Running { .. })
        {
            *cheap = Cheap::Dropped;
        }
    }

    /// Notes that the body at `path`, if one is recorded running, ran to
    /// its end: one that a demanded path waits on as it ends (`demanded`)
    /// or came for while it ran is settled uncounted.
    pub fn ran_to_end(&mut self, path: PathId, demanded: bool) {
        let Some(Cheap::Running { came_for }) = self.bodies.get(&path).copied() else {
            return;
        };
        match demanded || came_for {
            true => self.bodies.remove(&path),
            false => self.bodies.insert(path, Cheap::RanToEnd),
        };
    }

    /// Notes that a demanded path came for the node at `path`, a path
    /// below it being resolved for one. A body that ran to its end is
    /// settled uncounted, and one still running is so settled if it runs to
    /// its end; one set aside at a costly step is not: no demanded path
    /// waited on it.
    pub fn came_for(&mut self, path: PathId) {
        match self.bodies.get_mut(&path) {
            Some(Cheap::RanToEnd) => {
                self.bodies.remove(&path);
            }
            Some(Cheap::Running { came_for }) => *came_for = true,
            Some(Cheap::Dropped) | None => {}
        }
    }

    /// Notes that the host took a demand away from the walk's snapshot.
    pub fn demand_taken(&mut self) {
        self.demand_taken = true;
    }

    /// Settles every record as the walk ends: each is a cheap part nobody
    /// came for, but a body that ran to its end whose filed answer stays
    /// kept (`kept`).
    pub fn ended(self, kept: impl Fn(PathId) -> bool, counters: &mut Counters) {
        for (path, cheap) in self.bodies {
            if cheap != Cheap::RanToEnd || !kept(path) {
                counters.count_cheap_part_nobody_came_for();
            }
        }
    }

    /// Settles every record as the snapshot's index is let go before its
    /// walk ended: each is a cheap part nobody came for.
    pub fn let_go(self, counters: &mut Counters) {
        for _ in self.bodies {
            counters.count_cheap_part_nobody_came_for();
        }
    }
}

impl Fingerprinted for CheapParts {
    fn describe(&self, canon: &mut Canon) -> Described {
        let CheapParts {
            bodies,
            demand_taken,
        } = self;
        canon.item(bodies)?;
        canon.flag(*demand_taken);
        Ok(())
    }
}

impl Fingerprinted for Cheap {
    fn describe(&self, canon: &mut Canon) -> Described {
        let tag = match self {
            Cheap::Running { .. } => "running",
            Cheap::Dropped => "dropped",
            Cheap::RanToEnd => "ran to its end",
        };
        canon.tag(tag);
        if let Cheap::Running { came_for } = self {
            canon.flag(*came_for);
        }
        Ok(())
    }
}
