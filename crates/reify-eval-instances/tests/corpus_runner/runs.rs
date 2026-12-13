//! The runs of one entry, and which rows each run compares
//! (docs/prds/solve-on-the-core.md section 5.11 and 12.5, "Two runs of one
//! entry").
//!
//! An entry that lists candidates is run with the reference. An entry that
//! needs a search's word is also run with the searches, its candidates
//! ignored. An entry that does neither has one run. Rows are placed by
//! derivation and two keys: a row about a root that lists no candidates,
//! a row marked `run = "searches"` and a row marked
//! `nested_point = "unbuilt"` are left out of the reference run; in the
//! run with the searches, a `nested_point = "built"` row is compared only
//! once `nested-point` is built and an `"unbuilt"` row only until then.
//! The single run compares every row but one marked for the searches. A
//! row about no path (the compile outcome, the roots) is the entry's, and
//! is compared in every run.

use std::collections::HashSet;

use reify_core::DefinitionName;

use crate::expectation::{Expectation, NestedPointGate, RowRun};
use crate::needs::Need;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Run {
    /// With the reference, on the listed candidates.
    Reference,
    /// With the searches, the candidates ignored.
    Searches,
    /// The one run of an entry with neither candidates nor a search's word.
    Single,
}

/// The runs of an entry needing `needs` whose candidates are listed for
/// `candidate_roots`.
pub fn runs_for(needs: &[Need], candidate_roots: &HashSet<DefinitionName>) -> Vec<Run> {
    let reference = !candidate_roots.is_empty();
    let searches = needs.iter().any(|need| need.is_search());
    match (reference, searches) {
        (false, false) => vec![Run::Single],
        (reference, searches) => [(reference, Run::Reference), (searches, Run::Searches)]
            .into_iter()
            .filter_map(|(has, run)| has.then_some(run))
            .collect(),
    }
}

/// Whether `run` compares `row`, for an entry whose candidates are listed
/// for `candidate_roots`, while `nested-point` is built or not.
pub fn compared_in(
    row: &Expectation,
    run: Run,
    candidate_roots: &HashSet<DefinitionName>,
    nested_point_built: bool,
) -> bool {
    let Some(path) = &row.path else {
        return true;
    };
    match run {
        Run::Single => row.run != Some(RowRun::Searches),
        Run::Reference => {
            row.run != Some(RowRun::Searches)
                && row.nested_point != Some(NestedPointGate::Unbuilt)
                && candidate_roots.contains(path.root())
        }
        Run::Searches => match row.nested_point {
            None => true,
            Some(NestedPointGate::Built) => nested_point_built,
            Some(NestedPointGate::Unbuilt) => !nested_point_built,
        },
    }
}

/// Whether some run of an entry needing `needs`, with candidates listed for
/// `candidate_roots`, compares `row` while `nested-point` is built or while
/// it is not.
pub fn compared_in_some_run(
    row: &Expectation,
    needs: &[Need],
    candidate_roots: &HashSet<DefinitionName>,
) -> bool {
    runs_for(needs, candidate_roots).into_iter().any(|run| {
        [false, true]
            .into_iter()
            .any(|built| compared_in(row, run, candidate_roots, built))
    })
}
