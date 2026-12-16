//! When each run of an entry is ready (docs/prds/solve-on-the-core.md
//! section 5.11 and 12.5, "Two runs of one entry"): the readiness rule of
//! the corpus. Which runs an entry has, and which rows each compares, is
//! row_placement.rs's.
//!
//! A run is ready when the words it waits for are built: the reference
//! waits for every word the entry needs but a search's, the searches for
//! every word but the words that gate rows (`nested-point`, `rooms-search`),
//! which gate rows and not the run, the single run for every word. A
//! disputed entry has no run. The rows of the run with the searches are
//! gated on every word that gates rows; the reference's, on
//! `rooms-search` alone (expectation.rs `ROW_GATES`).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt;

use reify_core::DefinitionName;

use crate::bookkeeping::{Built, unbuilt_by_owner};
use crate::expectation::RowGate;
use crate::needs::{Need, Owner};
use crate::row_placement::{BuiltGates, ReadyRun, Run, runs_for};

/// Whether `run` waits for `need`: the reference for every word but a
/// search's, the searches for every word but the words that gate rows
/// (`nested-point`, `rooms-search`), which gate rows and not the run, and
/// the single run for every word.
fn waits_for(run: Run, need: Need) -> bool {
    match run {
        Run::Reference => !need.is_search(),
        Run::Searches => !need.gates_rows(),
        Run::Single => true,
    }
}

/// One run of an entry: the unbuilt words it waits for, and the unbuilt
/// words that gate some of its rows, each by owner.
pub struct RunState {
    pub run: Run,
    pub waiting_on: BTreeMap<Owner, Vec<Need>>,
    pub rows_gated_on: BTreeMap<Owner, Vec<Need>>,
    built_gates: BuiltGates,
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
    let built_gates = BuiltGates::of(
        Need::ALL
            .iter()
            .copied()
            .filter(|word| built.contains(*word)),
    );
    let states = runs_for(needs, candidate_roots)
        .into_iter()
        .map(|run| {
            let gates = |need: &&Need| match run {
                Run::Searches => need.gates_rows(),
                Run::Reference => need.gates_rows() && RowGate::reference_waits_for(**need),
                Run::Single => false,
            };
            RunState {
                run,
                waiting_on: unbuilt_by_owner(
                    needs.iter().filter(|need| waits_for(run, **need)),
                    built,
                ),
                rows_gated_on: unbuilt_by_owner(needs.iter().filter(gates), built),
                built_gates,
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
                built_gates: state.built_gates,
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{EntryRuns, Run, runs_of};
    use crate::bookkeeping::{Built, waiting_counts};
    use crate::corpus_tree;
    use crate::entry::EntryRecord;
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
    fn the_search_run_does_not_wait_for_rooms_search() {
        let needs = [
            "instance",
            "unknown",
            "reference",
            "default-search",
            "rooms-search",
            "nested-point",
        ];
        let entry = record(&needs, CANDIDATES, ONE_ROW);
        let mut built_words = needs[..4].to_vec();
        built_words.push("nested-point");
        let runs = states(&entry, &built(&built_words), false);
        assert_eq!(ready(&runs), [Run::Reference, Run::Searches]);
        assert_eq!(
            runs.to_string(),
            "reference ready, its rows gated on #12086 (rooms-search); searches ready, its \
             rows gated on #12086 (rooms-search)",
            "the reference compares a `rooms_search = \"built\"` row only once its word is \
             built, as the searches do"
        );
        assert_eq!(
            runs.waiting_owners().into_iter().collect::<Vec<_>>(),
            [Owner(12086)],
            "an entry whose rows wait on `rooms-search` is counted under its owner"
        );
        let searches = runs
            .ready_runs()
            .into_iter()
            .find(|ready| ready.run == Run::Searches)
            .expect("the run with the searches is ready");
        assert!(searches.built_gates.contains(Need::NestedPoint));
        assert!(!searches.built_gates.contains(Need::RoomsSearch));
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
}
