//! The PDROP coverage ledger — the grammar of the committed
//! `crates/reify-audit/pdrop-baseline.txt`.
//!
//! The file lists the stdlib `@optimized` targets that carry no C1
//! `HonoredSetDeclaration` yet, one trampoline id per line: the Shape-2
//! debt PDROP accepts while the declaring leaves land. PDROP and its
//! generator settle these rows with [`crate::ratchet_ledger::Ledger`]'s set
//! algebra; the [`pdrop`](crate::pdrop) module doc says what a row means.
//!
//! This module knows nothing about how a target is found undeclared —
//! `pdrop.rs` derives the live rows; this is only the format of one
//! committed file.

use std::collections::BTreeSet;

/// The committed ledger, read only when git-tracked (an untracked copy is
/// inert).
pub const BASELINE_PATH: &str = "crates/reify-audit/pdrop-baseline.txt";

/// The one home of the generator's invocation from the repo root.
macro_rules! generator_invocation {
    () => {
        "cargo run -p reify-audit --bin pdrop-baseline-gen -- --project-root ."
    };
}

macro_rules! regenerate_command {
    () => {
        concat!(generator_invocation!(), " --write")
    };
}

/// The command that rewrites [`BASELINE_PATH`] in place, shrink-only. The
/// stale-baseline-entry remedy and [`BASELINE_HEADER`] quote it.
pub(crate) const REGENERATE_COMMAND: &str = regenerate_command!();

/// The command that adds every undeclared target to the ledger. The
/// trampoline-undeclared remedy quotes it, as the reviewed last resort.
pub(crate) const ADMIT_COMMAND: &str = concat!(generator_invocation!(), " --admit-new --write");

/// The preamble [`render_baseline`] writes above the rows. Every line is a
/// `#` comment, so [`parse_baseline`] reads none of it as a row.
const BASELINE_HEADER: &str = concat!(
    "\
# PDROP baseline — stdlib @optimized targets with no C1 declaration yet.
#
# One trampoline id per line: an `@optimized(\"<id>\")` target of a tracked
# stdlib .ri file that no HonoredSetDeclaration in crates/<crate>/src/ names
# (INV-PD-1; docs/prds/v0_6/trampoline-param-drop-closure.md). What a row
# means and how PDROP settles it: the `pdrop` module doc in
# crates/reify-audit/src/pdrop.rs.
#
# GENERATED — do not hand-edit. Regenerate with:
#   ",
    regenerate_command!(),
    "
# Never redirect its stdout into this file: the shell truncates it first.
#
# This file may only SHRINK. A leaf that lands a trampoline's declaration
# deletes that trampoline's row in the same diff: a row left behind is a
# High `stale-baseline-entry`, because it would let the declaration be
# deleted silently. `--admit-new` is the only way to add a row, and every
# row it adds must be justified in review; the real fix is to land the
# trampoline's C1 HonoredSetDeclaration beside its extraction code.
#
# A target missing from this file with no declaration is a High
# `trampoline-undeclared` from `reify-audit --pattern PDROP`.
"
);

/// A ledger line that is not one well-formed row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MalformedRow {
    /// The 1-based line in the file.
    pub(crate) line: usize,
    pub(crate) reason: String,
}

/// A ledger file's rows, and every line that is not a well-formed row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ParsedBaseline {
    pub(crate) rows: BTreeSet<String>,
    pub(crate) malformed: Vec<MalformedRow>,
}

/// Every row of a ledger file. Blank and `#` lines are skipped; any other
/// line, trimmed, is one trampoline id. A line holding whitespace inside
/// its id, or repeating an earlier row, is malformed and read as no row.
pub(crate) fn parse_baseline(content: &str) -> ParsedBaseline {
    let mut parsed = ParsedBaseline::default();
    for (index, raw) in content.lines().enumerate() {
        let id = raw.trim();
        if id.is_empty() || id.starts_with('#') {
            continue;
        }
        let malformed = |reason: String| MalformedRow {
            line: index + 1,
            reason,
        };
        if id.contains(char::is_whitespace) {
            parsed.malformed.push(malformed(format!(
                "{id:?} holds whitespace, so it is not one trampoline id"
            )));
        } else if !parsed.rows.insert(id.to_string()) {
            parsed
                .malformed
                .push(malformed(format!("`{id}` is a duplicate row")));
        }
    }
    parsed
}

/// The well-formed rows of a ledger file: [`parse_baseline`]'s rows, the
/// shape `ratchet_ledger::committed_rows` reads.
pub(crate) fn baseline_rows(content: &str) -> BTreeSet<String> {
    parse_baseline(content).rows
}

/// The ledger file's bytes: the `BASELINE_HEADER` preamble, then one id per
/// line, sorted. An empty set renders the header alone.
pub fn render_baseline(rows: &BTreeSet<String>) -> String {
    let mut out = String::from(BASELINE_HEADER);
    for row in rows {
        out.push_str(row);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn rows<const N: usize>(items: [&str; N]) -> BTreeSet<String> {
        items.into_iter().map(str::to_string).collect()
    }

    #[test]
    fn the_scope_file_names_this_baseline() {
        assert_eq!(
            crate::scope_predicates::declared("pdrop.baseline"),
            BASELINE_PATH.into()
        );
    }

    #[test]
    fn parse_baseline_reads_one_trampoline_per_non_comment_non_blank_line() {
        let parsed = parse_baseline(
            "# header\n\nsolver::buckling\n   \n  # indented comment\n  modal::free_vibration\t\n",
        );
        assert_eq!(
            parsed.rows,
            rows(["modal::free_vibration", "solver::buckling"])
        );
        assert!(parsed.malformed.is_empty(), "{:?}", parsed.malformed);
    }

    /// A row holding whitespace is not one trampoline id, and a repeated row
    /// is a hand edit: each is reported at its own line, and neither is read
    /// as a row.
    #[test]
    fn parse_baseline_reports_each_malformed_row_with_its_line() {
        let parsed = parse_baseline(
            "# header\nsolver::buckling\nsolver:: bad\nsolver::buckling\nmodal::x y\n",
        );
        assert_eq!(parsed.rows, rows(["solver::buckling"]));
        let lines: Vec<usize> = parsed.malformed.iter().map(|m| m.line).collect();
        assert_eq!(lines, [3, 4, 5], "{:?}", parsed.malformed);
        assert!(
            parsed.malformed[0].reason.contains("whitespace"),
            "{:?}",
            parsed.malformed[0]
        );
        assert!(
            parsed.malformed[1].reason.contains("duplicate"),
            "{:?}",
            parsed.malformed[1]
        );
    }

    #[test]
    fn render_baseline_writes_the_header_then_the_sorted_ids() {
        let ledger = rows([
            "trajectory::simulate",
            "fdm::slice",
            "modal::free_vibration",
        ]);
        assert_eq!(
            render_baseline(&ledger),
            format!("{BASELINE_HEADER}fdm::slice\nmodal::free_vibration\ntrajectory::simulate\n")
        );
    }

    #[test]
    fn render_baseline_round_trips_through_parse_baseline() {
        let ledger = rows(["fdm::slice", "solver::buckling", "trajectory::simulate"]);
        let parsed = parse_baseline(&render_baseline(&ledger));
        assert_eq!(parsed.rows, ledger);
        assert!(parsed.malformed.is_empty(), "{:?}", parsed.malformed);
    }

    #[test]
    fn an_empty_ledger_renders_the_header_alone() {
        assert_eq!(render_baseline(&BTreeSet::new()), BASELINE_HEADER);
        assert!(parse_baseline(BASELINE_HEADER).rows.is_empty());
    }
}
