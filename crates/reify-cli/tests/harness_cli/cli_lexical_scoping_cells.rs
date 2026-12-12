//! Runs every cell of the cross-module lexical-scoping catalogue through the
//! `reify` binary and checks it against its expectation and the known-failures
//! baseline (docs/prds/v0_6/cross-module-lexical-scoping.md §7).
//!
//! `tests/fixtures/lexical_scoping/cells.toml` holds one entry per cell; a cell
//! runs `reify <args>` with its directory as cwd. An expectation (PRD §10 Q1) is
//! checked against the run's stdout followed by its stderr:
//! - `exit` is required, and a run killed by a signal misses it;
//! - each `lines` entry states a value and must equal a whole output line, both trimmed;
//! - each `contains` entry states a diagnostic and must appear as a substring;
//! - each `forbid` entry must not appear as a substring.
//!
//! `known_failures.toml` holds one row per cell that does not meet its
//! expectation yet, naming the task that owns it. The diff that makes a cell
//! meet its expectation deletes that cell's row.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::common;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CellsFile {
    cells: BTreeMap<String, Cell>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Cell {
    dir: String,
    args: Vec<String>,
    #[serde(default)]
    control: bool,
    expect: Expectation,
    observed: Observed,
}

/// The catalogue's dated observation of a cell, and whether it met the cell's Required.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Observed {
    exit: i32,
    passed: bool,
    output: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Expectation {
    exit: i32,
    #[serde(default)]
    lines: Vec<String>,
    #[serde(default)]
    contains: Vec<String>,
    #[serde(default)]
    forbid: Vec<String>,
}

impl Expectation {
    /// One message per unmet check; empty when the run meets the expectation.
    fn misses(&self, exit: Option<i32>, output: &str) -> Vec<String> {
        let mut misses = Vec::new();
        if exit != Some(self.exit) {
            let got = exit.map_or("none (killed by a signal)".to_owned(), |code| {
                code.to_string()
            });
            misses.push(format!("exit {got}, expected {}", self.exit));
        }
        let output_lines: Vec<&str> = output.lines().map(str::trim).collect();
        for line in &self.lines {
            if !output_lines.contains(&line.trim()) {
                misses.push(format!("no output line equal to `{line}`"));
            }
        }
        for needle in &self.contains {
            if !output.contains(needle.as_str()) {
                misses.push(format!("output does not contain `{needle}`"));
            }
        }
        for needle in &self.forbid {
            if output.contains(needle.as_str()) {
                misses.push(format!("output contains forbidden `{needle}`"));
            }
        }
        misses
    }
}

/// The text an expectation is checked against: stdout, then stderr, never
/// joined into one line.
fn combined_output(stdout: &str, stderr: &str) -> String {
    if stdout.is_empty() || stdout.ends_with('\n') {
        format!("{stdout}{stderr}")
    } else {
        format!("{stdout}\n{stderr}")
    }
}

fn fixture_root() -> PathBuf {
    PathBuf::from(common::fixture_path("lexical_scoping"))
}

fn load_toml<T: DeserializeOwned>(path: &Path) -> T {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    toml::from_str(&text).unwrap_or_else(|e| panic!("cannot parse {}: {e}", path.display()))
}

fn load_cells() -> BTreeMap<String, Cell> {
    load_toml::<CellsFile>(&fixture_root().join("cells.toml")).cells
}

/// A cell's `dir` is relative to the directory holding cells.toml.
fn cell_dir(root: &Path, cell: &Cell) -> PathBuf {
    root.join(&cell.dir)
}

/// A known_failures.toml row: the task that owns a cell not meeting its expectation yet.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BaselineRow {
    owner: String,
}

type Baseline = BTreeMap<String, BaselineRow>;

const BASELINE_PATH: &str = "crates/reify-cli/tests/fixtures/lexical_scoping/known_failures.toml";

fn load_baseline() -> Baseline {
    load_toml(&common::workspace_root().join(BASELINE_PATH))
}

/// One cell run: its unmet checks, and the command, cwd, exit and output.
struct Outcome {
    misses: Vec<String>,
    report: String,
}

enum Finding {
    StaleRow {
        id: String,
        owner: String,
    },
    Regression {
        id: String,
        misses: Vec<String>,
        report: String,
    },
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Finding::StaleRow { id, owner } => write!(
                f,
                "cell {id} now meets its expectation: delete the row \
                 `\"{id}\" = {{ owner = \"{owner}\" }}` from {BASELINE_PATH}"
            ),
            Finding::Regression { id, misses, report } => write!(
                f,
                "cell {id} misses its expectation and has no row in {BASELINE_PATH} \
                 (a cell outside the baseline must keep meeting it): {}\n{report}",
                misses.join("; ")
            ),
        }
    }
}

fn reconcile(baseline: &Baseline, outcomes: &BTreeMap<String, Outcome>) -> Vec<Finding> {
    let finding = |(id, outcome): (&String, &Outcome)| match baseline.get(id) {
        Some(row) if outcome.misses.is_empty() => Some(Finding::StaleRow {
            id: id.clone(),
            owner: row.owner.clone(),
        }),
        None if !outcome.misses.is_empty() => Some(Finding::Regression {
            id: id.clone(),
            misses: outcome.misses.clone(),
            report: outcome.report.clone(),
        }),
        _ => None,
    };
    outcomes.iter().filter_map(finding).collect()
}

fn baseline_problems(cells: &BTreeMap<String, Cell>, baseline: &Baseline) -> Vec<String> {
    let mut problems = Vec::new();
    for (id, row) in baseline {
        match cells.get(id) {
            None => problems.push(format!("row {id:?}: no such cell in cells.toml")),
            Some(cell) if cell.control => problems.push(format!(
                "row {id:?}: a control never takes a baseline row; a failing control is a base regression"
            )),
            Some(_) => {}
        }
        let digits = row.owner.strip_prefix('#').unwrap_or_default();
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            problems.push(format!(
                "row {id:?}: owner {:?} is not `#` and a task number",
                row.owner
            ));
        }
    }
    problems
}

/// Bounds this one test's process fan-out; nextest already runs other tests beside it.
const MAX_WORKERS: usize = 8;

fn run_cell(root: &Path, cell: &Cell) -> Outcome {
    let dir = cell_dir(root, cell);
    let args: Vec<&str> = cell.args.iter().map(String::as_str).collect();
    let (status, stdout, stderr) = common::run_with_args_in(&dir, &args);
    let misses = cell
        .expect
        .misses(status.code(), &combined_output(&stdout, &stderr));
    let report = format!(
        "`reify {}` in {}: exit {:?}\n--- stdout\n{stdout}--- stderr\n{stderr}",
        args.join(" "),
        dir.display(),
        status.code()
    );
    Outcome { misses, report }
}

fn run_cells(root: &Path, cells: &BTreeMap<String, Cell>) -> BTreeMap<String, Outcome> {
    let queue = Mutex::new(cells.iter().collect::<Vec<_>>());
    let next = || queue.lock().expect("cell queue poisoned").pop();
    let workers = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(MAX_WORKERS);
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    while let Some((id, cell)) = next() {
                        done.push((id.clone(), run_cell(root, cell)));
                    }
                    done
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| {
                h.join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    })
}

fn expectation(text: &str) -> Expectation {
    toml::from_str(text).unwrap_or_else(|e| panic!("bad expectation {text:?}: {e}"))
}

#[test]
fn expectation_matches_whole_lines_and_substrings() {
    let value = expectation("exit = 0\nlines = [\"Entry.a = 10\"]");
    let misses = value.misses(Some(0), "Entry.a = 1000\n");
    assert_eq!(
        misses.len(),
        1,
        "a value line must match a whole line: {misses:?}"
    );
    assert!(misses[0].contains("`Entry.a = 10`"), "{misses:?}");
    assert!(value.misses(Some(0), "S.v = 1\nEntry.a = 10\n").is_empty());

    let indented = expectation("exit = 0\nlines = [\"OK Big2#0[0]\"]");
    assert!(indented.misses(Some(0), "  OK Big2#0[0]\n").is_empty());

    let diagnostic = expectation("exit = 1\ncontains = [\"nmod::Inner\"]");
    let output = combined_output("Entry.x = 1", "error: ambiguous nmod::Inner\n");
    assert!(diagnostic.misses(Some(1), &output).is_empty());
    let misses = diagnostic.misses(Some(1), "error: unresolved name\n");
    assert_eq!(misses.len(), 1, "{misses:?}");
    assert!(misses[0].contains("nmod::Inner"), "{misses:?}");

    let clean = expectation("exit = 0\nforbid = [\"has no member\"]");
    let misses = clean.misses(Some(0), "error: Plate has no member 'u'\n");
    assert_eq!(
        misses.len(),
        1,
        "a forbidden substring present is a miss: {misses:?}"
    );
    assert!(misses[0].contains("has no member"), "{misses:?}");

    let misses = clean.misses(Some(1), "");
    assert_eq!(misses.len(), 1, "a wrong exit code is a miss: {misses:?}");
    assert!(misses[0].contains("exit 1, expected 0"), "{misses:?}");
    let misses = clean.misses(None, "");
    assert_eq!(
        misses.len(),
        1,
        "a run with no exit code is a miss: {misses:?}"
    );
    assert!(misses[0].contains("killed by a signal"), "{misses:?}");
}

#[test]
fn combined_output_never_joins_stdout_and_stderr_into_one_line() {
    let value = expectation("exit = 1\nlines = [\"Entry.x = 1\"]");
    let output = combined_output("Entry.x = 1", "error: e\n");
    assert_eq!(output, "Entry.x = 1\nerror: e\n");
    assert!(value.misses(Some(1), &output).is_empty(), "{output:?}");
    assert_eq!(
        combined_output("Entry.x = 1\n", "error: e\n"),
        "Entry.x = 1\nerror: e\n"
    );
    assert_eq!(combined_output("", "error: e\n"), "error: e\n");
}

#[test]
fn cells_manifest_is_well_formed() {
    let root = fixture_root();
    let mut problems = Vec::new();
    for (id, cell) in &load_cells() {
        match cell.args.last() {
            None => problems.push(format!("{id}: `args` is empty")),
            Some(entry) => {
                let entry_path = cell_dir(&root, cell).join(entry);
                if !entry_path.is_file() {
                    problems.push(format!("{id}: no entry file {}", entry_path.display()));
                }
            }
        }
        if cell.expect.exit != 0 && cell.expect.contains.is_empty() {
            problems.push(format!(
                "{id}: exit {} needs a `contains` naming its Error",
                cell.expect.exit
            ));
        }
        if cell.control && !cell.observed.passed {
            problems.push(format!("{id}: a control's observation must have passed"));
        }
    }
    assert!(problems.is_empty(), "cells.toml:\n{}", problems.join("\n"));
}

/// The non-vacuity self-test: each expectation must separate the catalogue's
/// failing observation from its passing one.
#[test]
fn catalogue_observations_discriminate_expectations() {
    let mut problems = Vec::new();
    for (id, cell) in &load_cells() {
        let observed = &cell.observed;
        let met = cell
            .expect
            .misses(Some(observed.exit), &observed.output)
            .is_empty();
        if met && !observed.passed {
            problems.push(format!(
                "{id}: vacuous, the catalogue's failing observation meets it"
            ));
        } else if !met && observed.passed {
            problems.push(format!("{id}: contradicts the catalogue's recorded pass"));
        }
    }
    assert!(
        problems.is_empty(),
        "expectations in cells.toml:\n{}",
        problems.join("\n")
    );
}

fn baseline_of(rows: &[(&str, &str)]) -> Baseline {
    let row = |owner: &str| BaselineRow {
        owner: owner.to_owned(),
    };
    rows.iter()
        .map(|(id, owner)| (id.to_string(), row(owner)))
        .collect()
}

#[test]
fn reconcile_names_the_row_to_delete_and_each_regression() {
    let outcome = |misses: &[&str]| Outcome {
        misses: misses.iter().map(|m| m.to_string()).collect(),
        report: "`reify eval main.ri` in X: exit Some(1)".to_owned(),
    };
    let baseline = baseline_of(&[("X-01", "#1234"), ("X-02", "#1234")]);
    let outcomes = BTreeMap::from([
        ("X-01".to_owned(), outcome(&[])),
        ("X-02".to_owned(), outcome(&["exit 1, expected 0"])),
        (
            "X-03".to_owned(),
            outcome(&["no output line equal to `S.v = 10`"]),
        ),
        ("X-04".to_owned(), outcome(&[])),
    ]);
    let findings: Vec<String> = reconcile(&baseline, &outcomes)
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(findings.len(), 2, "{findings:#?}");
    let stale = &findings[0];
    assert!(
        stale.contains(r##""X-01" = { owner = "#1234" }"##),
        "{stale}"
    );
    assert!(stale.contains(BASELINE_PATH), "{stale}");
    let regression = &findings[1];
    assert!(
        regression.contains("X-03") && regression.contains("`S.v = 10`"),
        "{regression}"
    );
    assert!(regression.contains(BASELINE_PATH), "{regression}");
    assert!(regression.contains("`reify eval main.ri`"), "{regression}");
}

#[test]
fn baseline_problems_reject_unknown_control_and_malformed_rows() {
    let cell = |control: bool| Cell {
        dir: String::new(),
        args: Vec::new(),
        control,
        expect: expectation("exit = 0"),
        observed: Observed {
            exit: 0,
            passed: true,
            output: String::new(),
        },
    };
    let cells = BTreeMap::from([
        ("X-01".to_owned(), cell(false)),
        ("X-02".to_owned(), cell(true)),
    ]);
    let problems_with =
        |id: &str, owner: &str| baseline_problems(&cells, &baseline_of(&[(id, owner)]));
    assert!(problems_with("X-01", "#11484").is_empty());
    for (id, owner) in [("X-09", "#11484"), ("X-02", "#11484")]
        .into_iter()
        .chain(["11484", "#", "#12a", "-", "#11484 "].map(|owner| ("X-01", owner)))
    {
        let problems = problems_with(id, owner);
        assert_eq!(
            problems.len(),
            1,
            "row {id:?} owner {owner:?}: {problems:?}"
        );
        assert!(problems[0].contains(id), "{problems:?}");
    }
}

#[test]
fn every_cell_misses_its_expectation_exactly_when_baselined() {
    let cells = load_cells();
    let baseline = load_baseline();
    let problems = baseline_problems(&cells, &baseline);
    assert!(
        problems.is_empty(),
        "{BASELINE_PATH}:\n{}",
        problems.join("\n")
    );
    let findings = reconcile(&baseline, &run_cells(&fixture_root(), &cells));
    let rendered: Vec<String> = findings.iter().map(ToString::to_string).collect();
    assert!(
        findings.is_empty(),
        "{} finding(s):\n\n{}",
        findings.len(),
        rendered.join("\n\n")
    );
}
