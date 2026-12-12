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

use serde::Deserialize;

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
            let got = exit.map_or("none (killed by a signal)".to_owned(), |code| code.to_string());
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

fn expectation(text: &str) -> Expectation {
    toml::from_str(text).unwrap_or_else(|e| panic!("bad expectation {text:?}: {e}"))
}

#[test]
fn expectation_matches_whole_lines_and_substrings() {
    let value = expectation("exit = 0\nlines = [\"Entry.a = 10\"]");
    let misses = value.misses(Some(0), "Entry.a = 1000\n");
    assert_eq!(misses.len(), 1, "a value line must match a whole line: {misses:?}");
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
    assert_eq!(misses.len(), 1, "a forbidden substring present is a miss: {misses:?}");
    assert!(misses[0].contains("has no member"), "{misses:?}");

    let misses = clean.misses(Some(1), "");
    assert_eq!(misses.len(), 1, "a wrong exit code is a miss: {misses:?}");
    assert!(misses[0].contains("exit 1, expected 0"), "{misses:?}");
    let misses = clean.misses(None, "");
    assert_eq!(misses.len(), 1, "a run with no exit code is a miss: {misses:?}");
    assert!(misses[0].contains("killed by a signal"), "{misses:?}");
}
