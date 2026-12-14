//! The runs of one entry, and which rows each run compares
//! (docs/prds/solve-on-the-core.md section 5.11 and 12.5, "Two runs of one
//! entry").
//!
//! An entry that lists candidates is run with the reference. An entry that
//! needs a search's word is also run with the searches, its candidates
//! ignored. An entry that does neither has one run. A run is ready when the
//! words it waits for are built: the reference waits for every word the
//! entry needs but a search's, the searches for every word but
//! `nested-point`, the single run for every word. A disputed entry has no
//! run. This is the readiness rule of the corpus. Rows are placed by
//! derivation and two keys: a row about a root that lists no candidates,
//! a row marked `run = "searches"` and a row marked
//! `nested_point = "unbuilt"` are left out of the reference run; in the
//! run with the searches, a `nested_point = "built"` row is compared only
//! once `nested-point` is built and an `"unbuilt"` row only until then.
//! The single run compares every row but one marked for the searches. A
//! row about no path (the compile outcome, the roots) is the entry's, and
//! is compared in every run. A row is compared exactly in every run, but
//! for a number in the run with the searches of an entry needing a search
//! that states a tolerance, which is compared within that tolerance.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt;

use reify_core::DefinitionName;

use crate::bookkeeping::{Built, unbuilt_by_owner};
use crate::expectation::{Expectation, Form, NestedPointGate, RowRun};
use crate::needs::{Need, Owner};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Run {
    /// With the reference, on the listed candidates.
    Reference,
    /// With the searches, the candidates ignored.
    Searches,
    /// The one run of an entry with neither candidates nor a search's word.
    Single,
}

impl Run {
    /// Whether the run waits for `need`: the reference for every word but
    /// a search's, the searches for every word but `nested-point`, which
    /// gates rows and not the run, and the single run for every word.
    fn waits_for(self, need: Need) -> bool {
        match self {
            Run::Reference => !need.is_search(),
            Run::Searches => need != Need::NestedPoint,
            Run::Single => true,
        }
    }
}

impl fmt::Display for Run {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Run::Reference => "reference",
            Run::Searches => "searches",
            Run::Single => "single",
        })
    }
}

/// A run that is ready, with what places its rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadyRun {
    pub run: Run,
    pub nested_point_built: bool,
}

/// One run of an entry: the unbuilt words it waits for, and the unbuilt
/// words that gate some of its rows, each by owner.
pub struct RunState {
    pub run: Run,
    pub waiting_on: BTreeMap<Owner, Vec<Need>>,
    pub rows_gated_on: BTreeMap<Owner, Vec<Need>>,
    nested_point_built: bool,
}

impl RunState {
    pub fn is_ready(&self) -> bool {
        self.waiting_on.is_empty()
    }
}

/// Whether an entry's runs can run, run by run.
pub enum EntryRuns {
    Disputed,
    Runs(Vec<RunState>),
}

/// The runs of an entry needing `needs`, with candidates listed for
/// `candidate_roots`, under the words `built`.
pub fn runs_of(
    needs: &[Need],
    candidate_roots: &HashSet<DefinitionName>,
    built: &Built,
    disputed: bool,
) -> EntryRuns {
    if disputed {
        return EntryRuns::Disputed;
    }
    let nested_point_built = built.contains(Need::NestedPoint);
    let states = runs_for(needs, candidate_roots)
        .into_iter()
        .map(|run| {
            let gates = |need: &&Need| run == Run::Searches && **need == Need::NestedPoint;
            RunState {
                run,
                waiting_on: unbuilt_by_owner(
                    needs.iter().filter(|need| run.waits_for(**need)),
                    built,
                ),
                rows_gated_on: unbuilt_by_owner(needs.iter().filter(gates), built),
                nested_point_built,
            }
        })
        .collect();
    EntryRuns::Runs(states)
}

impl EntryRuns {
    /// The runs that can run.
    pub fn ready_runs(&self) -> Vec<ReadyRun> {
        let EntryRuns::Runs(states) = self else {
            return Vec::new();
        };
        states
            .iter()
            .filter(|state| state.is_ready())
            .map(|state| ReadyRun {
                run: state.run,
                nested_point_built: state.nested_point_built,
            })
            .collect()
    }

    pub fn label(&self) -> &'static str {
        match self {
            EntryRuns::Disputed => "disputed",
            EntryRuns::Runs(_) if self.ready_runs().is_empty() => "waiting",
            EntryRuns::Runs(_) => "ready",
        }
    }

    /// The owners of the unbuilt words a run waits for or a row is gated
    /// on: the owners the entry is counted under in waiting.toml.
    pub fn waiting_owners(&self) -> BTreeSet<Owner> {
        let EntryRuns::Runs(states) = self else {
            return BTreeSet::new();
        };
        states
            .iter()
            .flat_map(|state| state.waiting_on.keys().chain(state.rows_gated_on.keys()))
            .copied()
            .collect()
    }
}

/// `owner (word, word), owner (word)`.
fn owners_text(unbuilt: &BTreeMap<Owner, Vec<Need>>) -> String {
    let owners: Vec<String> = unbuilt
        .iter()
        .map(|(owner, needs)| {
            let words: Vec<&str> = needs.iter().map(|need| need.word()).collect();
            format!("{owner} ({})", words.join(", "))
        })
        .collect();
    owners.join(", ")
}

/// The single run prints what it waits on, as the one-run rule did; an
/// entry with two runs names each.
impl fmt::Display for EntryRuns {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let EntryRuns::Runs(states) = self else {
            return Ok(());
        };
        let parts: Vec<String> = states
            .iter()
            .filter_map(|state| {
                let mut text = match (state.run, state.is_ready()) {
                    (Run::Single, true) => return None,
                    (Run::Single, false) => format!("on {}", owners_text(&state.waiting_on)),
                    (run, true) => format!("{run} ready"),
                    (run, false) => format!("{run} on {}", owners_text(&state.waiting_on)),
                };
                if !state.rows_gated_on.is_empty() {
                    text.push_str(&format!(
                        ", its rows gated on {}",
                        owners_text(&state.rows_gated_on)
                    ));
                }
                Some(text)
            })
            .collect();
        f.write_str(&parts.join("; "))
    }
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

/// Whether `ready` compares `row`, for an entry whose candidates are listed
/// for `candidate_roots`.
pub fn compared_in(
    row: &Expectation,
    ready: ReadyRun,
    candidate_roots: &HashSet<DefinitionName>,
) -> bool {
    let Some(path) = &row.path else {
        return true;
    };
    match ready.run {
        Run::Single => row.run != Some(RowRun::Searches),
        Run::Reference => {
            row.run != Some(RowRun::Searches)
                && row.nested_point != Some(NestedPointGate::Unbuilt)
                && candidate_roots.contains(path.root())
        }
        Run::Searches => match row.nested_point {
            None => true,
            Some(NestedPointGate::Built) => ready.nested_point_built,
            Some(NestedPointGate::Unbuilt) => !ready.nested_point_built,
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
        [false, true].into_iter().any(|nested_point_built| {
            let ready = ReadyRun {
                run,
                nested_point_built,
            };
            compared_in(row, ready, candidate_roots)
        })
    })
}

/// How a run compares a row's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparison {
    Exact,
    /// Within the tolerance a real search states (docs/prds/solve-on-the-core.md
    /// section 5.6), which leaf λ compares.
    WithinSearchTolerance,
}

/// How `run` of an entry needing `needs` compares a row of `form`: within
/// the search's tolerance where the run is the one with the searches, some
/// word the entry needs is a search that states a tolerance, and the form
/// pins a number; exactly otherwise.
pub fn comparison(form: &Form, run: Run, needs: &[Need]) -> Comparison {
    let states_a_tolerance = needs.iter().any(|need| need.states_a_tolerance());
    if run == Run::Searches && states_a_tolerance && form.pins_a_number() {
        Comparison::WithinSearchTolerance
    } else {
        Comparison::Exact
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashSet};

    use super::{Comparison, EntryRuns, ReadyRun, Run, compared_in, comparison, runs_of};
    use crate::bookkeeping::{Built, waiting_counts};
    use crate::corpus_tree;
    use crate::entry::EntryRecord;
    use crate::expectation::Form;
    use crate::needs::{Need, Owner};

    fn built(words: &[&str]) -> Built {
        let mut words = words.to_vec();
        words.sort_unstable();
        let listed: Vec<String> = words.iter().map(|word| format!("\"{word}\"")).collect();
        let (built, problems) = Built::parse(&format!("built = [{}]\n", listed.join(", ")));
        assert!(problems.is_empty(), "built.toml text parses: {problems:?}");
        built
    }

    const CANDIDATES: &str = r#"
[[candidates.unknown]]
path = "Asm/auto[a.len]"
values = ["40mm", "48mm"]
"#;

    fn record(needs: &[&str], head: &str, rows: &str) -> EntryRecord {
        let needs: Vec<String> = needs.iter().map(|need| format!("\"{need}\"")).collect();
        let text = format!(
            "tests = \"t\"\nrule = \"r\"\nprovenance = \"p\"\nneeds = [{}]\n\
             answer_basis = \"stated\"\n{head}\n{rows}",
            needs.join(", ")
        );
        EntryRecord::from_toml(&text).unwrap_or_else(|error| panic!("the record loads: {error}"))
    }

    const ONE_ROW: &str = "[[expect]]\npath = \"Asm.x\"\nvalue = \"1 mm\"\n";

    fn states(record: &EntryRecord, built: &Built, disputed: bool) -> EntryRuns {
        runs_of(&record.needs, &record.candidate_roots(), built, disputed)
    }

    fn ready(runs: &EntryRuns) -> Vec<Run> {
        runs.ready_runs().iter().map(|ready| ready.run).collect()
    }

    const SEARCHED: &[&str] = &["instance", "unknown", "reference", "real-search"];

    #[test]
    fn an_entry_with_candidates_and_a_search_word_has_both_runs() {
        let entry = record(SEARCHED, CANDIDATES, ONE_ROW);
        let reference_built = states(&entry, &built(&["instance", "unknown", "reference"]), false);
        assert_eq!(ready(&reference_built), [Run::Reference]);
        assert_eq!(
            reference_built.to_string(),
            "reference ready; searches on #11848 (real-search)"
        );
        assert_eq!(
            reference_built
                .waiting_owners()
                .into_iter()
                .collect::<Vec<_>>(),
            [Owner(11848)]
        );

        let nothing_built = states(&entry, &built(&["instance", "unknown"]), false);
        assert!(ready(&nothing_built).is_empty());
        assert_eq!(
            nothing_built.to_string(),
            "reference on #11840 (reference); searches on #11840 (reference), #11848 \
             (real-search)"
        );
    }

    #[test]
    fn the_search_run_does_not_wait_for_nested_point() {
        let needs = [
            "instance",
            "unknown",
            "reference",
            "real-search",
            "nested-point",
        ];
        let entry = record(&needs, CANDIDATES, ONE_ROW);
        let runs = states(&entry, &built(&needs[..4]), false);
        assert_eq!(ready(&runs), [Run::Reference, Run::Searches]);
        assert_eq!(
            runs.to_string(),
            "reference ready; searches ready, its rows gated on #11857 (nested-point)"
        );
        assert_eq!(
            runs.waiting_owners().into_iter().collect::<Vec<_>>(),
            [Owner(11857)],
            "an entry whose rows wait on `nested-point` is counted under its owner"
        );
    }

    #[test]
    fn an_entry_with_neither_has_one_run_ready_when_every_word_is_built() {
        let entry = record(&["instance", "constraint"], "", ONE_ROW);
        let waiting = states(&entry, &built(&["instance"]), false);
        assert!(ready(&waiting).is_empty());
        assert_eq!(waiting.label(), "waiting");
        assert_eq!(waiting.to_string(), "on #10646 (constraint)");
        let all_built = states(&entry, &built(&["constraint", "instance"]), false);
        assert_eq!(ready(&all_built), [Run::Single]);
        assert_eq!(all_built.label(), "ready");
        assert_eq!(all_built.to_string(), "");
    }

    #[test]
    fn a_disputed_entry_has_no_ready_run() {
        let entry = record(SEARCHED, CANDIDATES, ONE_ROW);
        let runs = states(&entry, &built(SEARCHED), true);
        assert!(ready(&runs).is_empty());
        assert_eq!(runs.label(), "disputed");
    }

    #[test]
    fn the_committed_waiting_counts_are_the_owners_the_runs_wait_on() {
        let root = corpus_tree::corpus_root();
        let mut problems = Vec::new();
        let (built, found) = Built::parse(&corpus_tree::bookkeeping_text(
            &root,
            corpus_tree::BUILT,
            &mut problems,
        ));
        problems.extend(found);
        let (entries, found) = corpus_tree::load_corpus(&root);
        problems.extend(found);
        assert!(problems.is_empty(), "the corpus loads: {problems:?}");
        let mut by_runs: BTreeMap<Owner, usize> = BTreeMap::new();
        for entry in &entries {
            let runs = states(&entry.record, &built, false);
            for owner in runs.waiting_owners() {
                *by_runs.entry(owner).or_insert(0) += 1;
            }
        }
        assert_eq!(by_runs, waiting_counts(&entries, &built));
    }

    /// Rows about `Asm`, whose candidates are listed, and about `Rig`, whose
    /// are not.
    const PLACED_ROWS: &str = r#"
[[expect]]
path = "Asm.x"
value = "1 mm"

[[expect]]
path = "Asm.y"
value = "2 mm"
run = "searches"

[[expect]]
path = "Asm.a.len"
decision = { word = "none-found" }
nested_point = "unbuilt"

[[expect]]
path = "Rig.gap"
value = "3 mm"

[[expect]]
path = "Asm.a.len"
value = "48 mm"
nested_point = "built"
"#;

    fn kept(entry: &EntryRecord, run: ReadyRun) -> Vec<usize> {
        let roots: HashSet<_> = entry.candidate_roots();
        (0..entry.expect.len())
            .filter(|&at| compared_in(&entry.expect[at], run, &roots))
            .collect()
    }

    fn placed() -> EntryRecord {
        record(
            &[
                "instance",
                "unknown",
                "reference",
                "real-search",
                "nested-point",
            ],
            CANDIDATES,
            PLACED_ROWS,
        )
    }

    #[test]
    fn the_reference_leaves_out_rows_for_the_searches_and_rows_of_unlisted_roots() {
        for nested_point_built in [false, true] {
            let run = ReadyRun {
                run: Run::Reference,
                nested_point_built,
            };
            assert_eq!(kept(&placed(), run), [0, 4]);
        }
    }

    #[test]
    fn the_searches_compare_a_nested_point_row_by_whether_its_word_is_built() {
        let before = ReadyRun {
            run: Run::Searches,
            nested_point_built: false,
        };
        assert_eq!(kept(&placed(), before), [0, 1, 2, 3]);
        let after = ReadyRun {
            run: Run::Searches,
            nested_point_built: true,
        };
        assert_eq!(kept(&placed(), after), [0, 1, 3, 4]);
    }

    /// The form of a one-row entry needing `needs`, and the words it needs.
    fn one_row(needs: &[&str], body: &str) -> (Form, Vec<Need>) {
        let entry = record(
            needs,
            "",
            &format!("[[expect]]\npath = \"Asm.x\"\n{body}\n"),
        );
        (entry.expect[0].form.clone(), entry.needs.clone())
    }

    const A_NUMBER: &str = r#"value = "3 mm""#;

    #[test]
    fn the_reference_compares_a_number_exactly() {
        let (form, needs) = one_row(SEARCHED, A_NUMBER);
        assert_eq!(comparison(&form, Run::Reference, &needs), Comparison::Exact);
    }

    #[test]
    fn with_a_search_that_states_a_tolerance_a_number_is_compared_within_it() {
        for body in [
            A_NUMBER,
            r#"value = "3""#,
            r#"decision = { word = "decided", range = { above = "1 mm", at_most = "2 mm" } }"#,
            r#"decision = { word = "decided", near = { value = "3.06", within = "0.000001" } }"#,
            r#"value = "Plate{t: 3 mm}""#,
        ] {
            let (form, needs) = one_row(SEARCHED, body);
            assert_eq!(
                comparison(&form, Run::Searches, &needs),
                Comparison::WithinSearchTolerance,
                "{body}"
            );
        }
    }

    #[test]
    fn with_the_searches_a_value_holding_no_number_is_compared_exactly() {
        for body in [
            r#"value = "true""#,
            r#"value = '"acme"'"#,
            r#"value = "undefined""#,
        ] {
            let (form, needs) = one_row(SEARCHED, body);
            assert_eq!(
                comparison(&form, Run::Searches, &needs),
                Comparison::Exact,
                "{body}"
            );
        }
    }

    #[test]
    fn with_the_discrete_search_alone_a_number_is_compared_exactly() {
        let (form, needs) = one_row(&["instance", "discrete-search"], A_NUMBER);
        assert_eq!(comparison(&form, Run::Searches, &needs), Comparison::Exact);
    }

    #[test]
    fn the_single_run_keeps_every_row() {
        let rows = "[[expect]]\npath = \"Asm.x\"\nvalue = \"1 mm\"\n\n\
                    [[expect]]\npath = \"Rig.gap\"\nverdict = \"satisfied\"\n\n\
                    [[expect]]\ncompile = \"ok\"\n";
        let entry = record(&["instance", "constraint"], "", rows);
        let run = ReadyRun {
            run: Run::Single,
            nested_point_built: false,
        };
        assert_eq!(kept(&entry, run), [0, 1, 2]);
    }
}
