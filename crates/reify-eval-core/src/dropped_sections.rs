//! What the counter of sections started again after a request ended
//! (`Counters::sections_started_again_after_a_request_ended`) remembers of
//! the runs dropped while their section ran: for each path, the key at
//! which the section of the last such run dropped there was asked (the
//! `at` that `Task::ran_section` gave, contract 5.1), where that drop was
//! made because a request ended.
//!
//! A section started at a remembered key, by a run at any path, takes that
//! key out and is counted once: the costly part thrown away there is made
//! again. So each drop accounts for at most one section, and keys match
//! across paths, since two paths of one computation ask their section at
//! one key.
//!
//! The memory holds at most one key per path, a later such drop at a path
//! replacing the key an earlier one left there. So over a session it is no
//! larger than the paths the core has interned, which a slider whose every
//! tick drops the last tick's section does not grow. The price of that
//! bound: a path dropped at one key and then at another forgets the first,
//! so a section started again later at the first key is not counted.
//! Each drop remembered and each section started costs O(log n) in the
//! keys and paths held.

use std::collections::{BTreeMap, BTreeSet};

use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::key::Key;
use crate::path_table::PathId;

#[derive(Default)]
pub(crate) struct DroppedSections {
    /// At each path, the key the section of the run last dropped there,
    /// while it ran, was asked at.
    at_path: BTreeMap<PathId, Key>,
    /// The paths `at_path` holds each key for.
    paths_at: BTreeMap<Key, BTreeSet<PathId>>,
}

impl DroppedSections {
    /// Remembers that a run at `path` was dropped, because a request ended,
    /// while its section, asked at `at`, ran: in place of any key remembered
    /// for `path` before.
    pub fn remember(&mut self, path: PathId, at: Key) {
        if let Some(before) = self.at_path.insert(path, at) {
            self.forget_path_at(before, path);
        }
        self.paths_at.entry(at).or_default().insert(path);
    }

    /// Whether a section asked at `at` starts again what a drop threw away
    /// there: if so, `at` is forgotten for every path that remembered it,
    /// so that the drop is counted once.
    pub fn started_again(&mut self, at: Key) -> bool {
        let Some(paths) = self.paths_at.remove(&at) else {
            return false;
        };
        for path in paths {
            self.at_path.remove(&path);
        }
        true
    }

    fn forget_path_at(&mut self, at: Key, path: PathId) {
        if let Some(paths) = self.paths_at.get_mut(&at) {
            paths.remove(&path);
            if paths.is_empty() {
                self.paths_at.remove(&at);
            }
        }
    }
}

/// Described in the state's fingerprint, not left out with the counters:
/// what it holds decides what a later section start counts.
impl Fingerprinted for DroppedSections {
    fn describe(&self, canon: &mut Canon) -> Described {
        let DroppedSections { at_path, paths_at } = self;
        canon.item(at_path)?;
        canon.item(paths_at)
    }
}
