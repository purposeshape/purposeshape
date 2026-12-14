//! The entries of the corpus that are checked: those with at least one
//! ready run (runs.rs::runs_of, the one readiness rule), each with its
//! ready runs and the rows each compares (row_placement.rs).
//!
//! A run is checked as the entry the instance plan's runner knew: the
//! entry with only the rows the run compares, loaded with the entry's
//! candidates in the reference or single run and with none in the run with
//! the searches (`run_entry`). The compile outcome and the roots are the
//! entry's, checked once whichever run is ready.

use crate::bookkeeping::{Built, Disputed};
use crate::corpus_tree::{self, LoadedEntry, Problem};
use crate::row_placement::{ReadyRun, Run, compared_in};
use crate::runs::runs_of;

/// An entry with at least one ready run, and those runs.
pub struct ReadyEntry {
    pub entry: LoadedEntry,
    pub runs: Vec<ReadyRun>,
}

impl ReadyEntry {
    /// Each ready run, and the entry as that run checks it.
    pub fn run_entries(&self) -> impl Iterator<Item = (ReadyRun, LoadedEntry)> + '_ {
        self.runs
            .iter()
            .map(|&run| (run, run_entry(&self.entry, run)))
    }
}

/// `entry` as `run` checks it: only the rows the run compares, and no
/// candidates in the run with the searches.
pub fn run_entry(entry: &LoadedEntry, run: ReadyRun) -> LoadedEntry {
    let candidate_roots = entry.record.candidate_roots();
    let mut as_run = entry.clone();
    as_run
        .record
        .expect
        .retain(|row| compared_in(row, run, &candidate_roots));
    if run.run == Run::Searches {
        as_run.record.candidates = None;
    }
    as_run
}

/// Every entry of the corpus with a ready run, and every problem met
/// loading it and its bookkeeping.
pub fn ready_entries() -> (Vec<ReadyEntry>, Vec<Problem>) {
    let root = corpus_tree::corpus_root();
    let mut problems = Vec::new();
    let (built, found) = Built::parse(&corpus_tree::bookkeeping_text(
        &root,
        corpus_tree::BUILT,
        &mut problems,
    ));
    problems.extend(found);
    let (disputed, found) = Disputed::parse(&corpus_tree::bookkeeping_text(
        &root,
        corpus_tree::DISPUTED,
        &mut problems,
    ));
    problems.extend(found);
    let (entries, found) = corpus_tree::load_corpus(&root);
    problems.extend(found);

    let ready = entries
        .into_iter()
        .filter_map(|entry| {
            let runs = runs_of(
                &entry.record.needs,
                &entry.record.candidate_roots(),
                &built,
                disputed.lists(&entry.id),
            )
            .ready_runs();
            (!runs.is_empty()).then_some(ReadyEntry { entry, runs })
        })
        .collect();
    (ready, problems)
}
