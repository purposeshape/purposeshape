//! Suppression enrichment: reading each changed symbol's declaring source
//! file to establish its opt-outs (`#[allow(dead_code)]`, `#[cfg(test)]`, a
//! `// G-allow:` marker), and diagnosing the declaration lines the jcodemunch
//! index reports out of range for the file as it is now.
//!
//! [`enrich_suppression_flags`] is the entry point the transport in the
//! parent module calls; it RETURNS the stale-index diagnostic for the caller
//! to print.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::{Path, PathBuf};

use crate::source_shape::{
    CfgGate, TEST_ONLY_STRICT, allow_dead_code_attr, g_allow_marker_for, leading_block,
};
use crate::{ChangedSymbol, DeclSuppression};

// -----------------------------------------------------------------------
// read_source_lines_for_enrichment helper

/// Read source lines for suppression-flag enrichment.
///
/// `Ok` carries the file's lines however few, INCLUDING none — an empty
/// file read fine, and its symbols are unlocatable for that reason rather
/// than for want of a reading. `Err` carries a diagnostic naming the path
/// and the I/O error, for the caller to `eprintln!` once per path. Keeping
/// the two apart here is what spares every caller from re-deriving them
/// from an empty vec, which cannot tell them apart.
fn read_source_lines_for_enrichment(path: &Path) -> Result<Vec<String>, String> {
    std::fs::read_to_string(path)
        .map(|s| s.lines().map(str::to_owned).collect())
        .map_err(|e| {
            format!(
                "reify-audit: jcodemunch suppression enrichment: failed to read {}: {e}",
                path.display()
            )
        })
}

// -----------------------------------------------------------------------
// stale-declaration-line classification
// -----------------------------------------------------------------------

/// One out-of-range declaration line: `(file, wire_line, file_line_count)`.
type StaleDeclLine = (String, usize, usize);

/// Why a symbol's wire-reported declaration line could not be located.
///
/// [`decl_line_out_of_range`] folds two conditions into one predicate — a
/// line past EOF and the `0` "no line reported" sentinel — which is right
/// for `extract_suppression`'s guard (both are unlocatable, so both decline
/// to answer) and wrong for the operator, because the two have
/// OPPOSITE remedies. This enum is what keeps the distinction a value
/// rather than a substring of the rendered message, so
/// `stale_decl_line_diagnostic`'s prose can be reworded freely and a
/// genuine mis-bucketing still fails a test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StaleCause {
    /// The wire reported a line beyond the declaring file's current last
    /// line: the jcodemunch index describes a file that has since shrunk.
    /// Re-indexing fixes it.
    PastEof,
    /// The wire reported the `0` sentinel — it emitted no `line` column, or
    /// a value `wire::row_u64` could not read as one, and the adapter's
    /// `.unwrap_or(0)` landed here. That is a grammar-version drift
    /// (`find_references` dropped its `line` column in jcodemunch-mcp
    /// 1.108.54); re-indexing a perfectly current repo would not change one
    /// row.
    NoLineReported,
}

/// Classify one wire-reported declaration line. `0` is the sentinel
/// `wire::changed_symbols_from_wire` and `wire::references_from_rows` produce for
/// an unreadable or absent `line`; anything else that reached
/// [`decl_line_out_of_range`] was a real number past its file's end.
fn stale_cause(wire_line: usize) -> StaleCause {
    if wire_line == 0 {
        StaleCause::NoLineReported
    } else {
        StaleCause::PastEof
    }
}

/// Split out-of-range entries into `(past_eof, no_line)` by [`stale_cause`],
/// preserving input order within each bucket.
///
/// Separated from the rendering in [`stale_decl_line_diagnostic`] so the
/// classification is asserted as VALUES rather than through substrings of
/// the rendered message: pinned to wording, a behaviour-neutral reword reds
/// the suite while a real mis-bucketing that keeps both phrases present goes
/// undetected.
fn partition_stale_decl_lines(
    entries: &[StaleDeclLine],
) -> (Vec<&StaleDeclLine>, Vec<&StaleDeclLine>) {
    entries
        .iter()
        .partition(|(_, wire_line, _)| stale_cause(*wire_line) == StaleCause::PastEof)
}

// -----------------------------------------------------------------------
// stale_decl_line_diagnostic helper

/// Summarise symbols whose wire-reported declaration line fell outside
/// their (successfully read) file's current line range into ONE diagnostic
/// line, mirroring [`read_source_lines_for_enrichment`]'s "return the
/// diagnostic, let the caller `eprintln!` it" idiom.
///
/// `out_of_range` entries are `(file, wire_line, file_line_count)` for
/// symbols where `extract_suppression` hit its totality guard
/// (`decl_line_1based == 0 || decl_line_1based > lines.len()`) — i.e. the
/// jcodemunch index reported a declaration line that no longer exists in
/// the file on disk. Returns `None` on the happy-path empty slice.
///
/// Partitions those entries by [`StaleCause`] and gives each cause its OWN
/// remedy, since they are structurally different failures wearing one
/// predicate. The bucketing is asserted as VALUES, by
/// [`partition_stale_decl_lines`], so the prose below can be reworded
/// freely and a genuine mis-bucketing still reds.
///
/// ONE line however many symbols are affected, naming only each bucket's
/// count and first entry: a per-symbol print would be the stderr storm this
/// module exists to remove. `RealJCodemunchOps::get_changed_symbols` calls
/// this once per invocation.
fn stale_decl_line_diagnostic(out_of_range: &[StaleDeclLine]) -> Option<String> {
    if out_of_range.is_empty() {
        return None;
    }
    let (past_eof, no_line) = partition_stale_decl_lines(out_of_range);

    // Each clause names only its OWN bucket's first entry and count:
    // entries can span files of different lengths, so a line count
    // attributed to all `n` symbols would be wrong for every entry but the
    // one it was read off.
    let mut clauses: Vec<String> = Vec::new();
    if let Some((file, wire_line, file_line_count)) = past_eof.first() {
        // No `>`-shaped claim even in this bucket, where it would be true:
        // keeping both clauses phrased alike is what stops a later reader
        // from reintroducing "line 0 > 200 lines" by copying this one.
        clauses.push(format!(
            "{} symbol(s) have a declaration line past their file's current end \
             (first: {file} line {wire_line}, which has {file_line_count} lines) — \
             the jcodemunch index may be stale; re-index the repo",
            past_eof.len()
        ));
    }
    if let Some((file, wire_line, _file_line_count)) = no_line.first() {
        // Deliberately carries no "re-index" imperative: the file's own
        // line count is irrelevant to a wire that never reported a line, so
        // naming it here would only invite the wrong remedy.
        clauses.push(format!(
            "{} symbol(s) reported no declaration line (first: {file}, reported \
             line {wire_line}) — the jcodemunch wire omitted the `line` column, \
             or sent a value that is not a line number; that is a grammar drift, \
             not a stale index",
            no_line.len()
        ));
    }
    // Still ONE line however many buckets fired — `; `-joined, never
    // newline-joined; see this function's doc on the per-symbol storm.
    Some(format!(
        "reify-audit: jcodemunch suppression enrichment: {}. These symbols are \
         EXCLUDED from P1/P5 orphan detection — their suppression could not be \
         read, and unknown is not \"no opt-out\".",
        clauses.join("; ")
    ))
}

/// Collect `(file, wire_line, file_line_count)` for every symbol whose
/// wire-reported declaration line is out of range for its file, per
/// [`decl_line_out_of_range`] — the SAME predicate `extract_suppression`
/// uses for its own totality guard, so the two can never drift apart: the
/// diagnostic this feeds is only correct when it fires for exactly the
/// symbols `extract_suppression` treats as unlocatable.
///
/// `line_count_for(file)` should return `None` only when the file's line
/// count is UNKNOWN (e.g. the file could not be read), so an unreadable
/// file is reported once by [`read_source_lines_for_enrichment`]'s own
/// diagnostic and not double-reported here. A file that read fine and is
/// empty is a known count of `0`, not an unknown one — it must return
/// `Some(0)`, which makes every one of its symbols out-of-range (nothing
/// is locatable in a 0-line file) and so reportable.
fn collect_stale_decl_lines(
    symbols: &[ChangedSymbol],
    line_count_for: impl Fn(&str) -> Option<usize>,
) -> Vec<StaleDeclLine> {
    symbols
        .iter()
        .filter_map(|sym| {
            let n = line_count_for(&sym.file)?;
            decl_line_out_of_range(sym.line, n).then(|| (sym.file.clone(), sym.line, n))
        })
        .collect()
}

/// Enrich `symbols`' suppression flags IN PLACE by reading each declaring
/// source file under `project_root`, and RETURN the once-per-invocation
/// stale-index diagnostic instead of printing it — the same "return the
/// diagnostic, let the caller `eprintln!` it" idiom as
/// [`read_source_lines_for_enrichment`] and [`stale_decl_line_diagnostic`].
///
/// POSTCONDITION: every symbol's [`ChangedSymbol::suppression`] is assigned
/// here, so the result never depends on what the caller passed in. A
/// declaring file that could not be read, or a declaration line out of range
/// for it, yields `None` — unknown, never "read it, carries no opt-out". A
/// second enrichment of the same slice therefore re-derives the answer
/// rather than retaining the first run's stale judgement.
///
/// Returning it is what makes the stale-index report observable from a test
/// at all: an in-process test cannot read its own process's stderr, so a
/// report printed from inside here could be deleted with the whole suite
/// still green.
///
/// Per-path READ failures are still printed here rather than returned:
/// there is one per unreadable path (not one per invocation), and the
/// caller has no de-duplication this function's own cache does not already
/// provide.
#[must_use = "the stale-index diagnostic must be surfaced, not dropped"]
pub(super) fn enrich_suppression_flags(
    symbols: &mut [ChangedSymbol],
    project_root: &Path,
) -> Option<String> {
    // Cache by path: many symbols share the same file (e.g. decl.rs has
    // 1110+ rows), so reading each file once avoids O(symbols) disk reads.
    // The `Err` arm keeps its message only until it is printed; what the
    // cache carries forward is that this path was already reported, so the
    // stale-index pass below does not report it a second time.
    let mut file_cache: HashMap<PathBuf, Result<Vec<String>, ()>> = HashMap::new();
    for sym in symbols.iter_mut() {
        let path = project_root.join(&sym.file);
        let cached = match file_cache.entry(path) {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(v) => {
                let entry = read_source_lines_for_enrichment(v.key()).map_err(|msg| {
                    eprintln!("{msg}");
                });
                v.insert(entry)
            }
        };
        sym.suppression = cached
            .as_ref()
            .ok()
            .and_then(|lines| extract_suppression(lines, sym.line));
    }
    // A second pass over the now-fully-populated `file_cache` rather than
    // an inline push in the loop above: `collect_stale_decl_lines` is its
    // own independently-tested function (see its doc, and
    // `decl_line_out_of_range`'s), so the wiring here reduces to "call it
    // and hand the result to `stale_decl_line_diagnostic`" — deleting
    // either line fails to compile on an unresolved `out_of_range`.
    let out_of_range = collect_stale_decl_lines(symbols, |file| {
        // `Some(0)` for a readable-but-empty file (nothing is locatable in
        // a 0-line file, so its symbols get summarised), `None` only for a
        // read failure, already reported once per path above.
        file_cache
            .get(&project_root.join(file))
            .and_then(|cached| cached.as_ref().ok().map(Vec::len))
    });
    stale_decl_line_diagnostic(&out_of_range)
}

/// True when a 1-based declaration line is out of range for a file of
/// `line_count` lines: either `0` (the "no line reported" sentinel) or
/// beyond the file's last line.
///
/// Shared by [`extract_suppression`]'s totality guard and
/// [`collect_stale_decl_lines`]'s diagnostic collection so the two can
/// never drift apart — without a shared predicate, a later change to one
/// (e.g. relaxing the guard's `>` to `>=`) could leave the other reporting
/// symbols that were in fact scanned, or silently missing ones that were
/// not.
fn decl_line_out_of_range(decl_line_1based: usize, line_count: usize) -> bool {
    decl_line_1based == 0 || decl_line_1based > line_count
}

// extract_suppression helper
// -----------------------------------------------------------------------

/// Scan the contiguous attribute/comment block immediately above a
/// declaration and extract the opt-outs it carries.
///
/// Returns `Some(DeclSuppression)` when the declaration was located and
/// scanned, `None` when it was not. The two are DIFFERENT answers, and
/// collapsing them is what let an unlocatable declaration read as "the
/// author declined every opt-out".
///
/// Reads the declaration's [`leading_block`] — the contiguous attribute and
/// comment lines directly above it — through `source_shape`'s recognisers:
///
/// - `has_allow_dead_code` — a line [`allow_dead_code_attr`] accepts
///   (`#[allow(.. dead_code ..)]`, or the `#[cfg_attr(_, allow(..))]` form);
/// - `has_cfg_test` — a line whose leading attribute [`TEST_ONLY_STRICT`]
///   admits (`#[cfg(test)]`);
/// - `g_allow_marker` — [`g_allow_marker_for`]: the nearest whole-line
///   `// G-allow:` or `/// G-allow:` marker with a non-blank body, trimmed.
///   `scripts/audit-orphan-producers.sh` applies the same grammar.
///
/// `decl_line_1based` arrives verbatim off the jcodemunch wire as
/// [`ChangedSymbol::line`](crate::ChangedSymbol::line) and is UNTRUSTED: it
/// must never index `lines` unchecked. This function is TOTAL — `0` or a
/// line beyond `lines.len()` returns `None` rather than panicking.
/// (Observed 2026-08-22, before that guard:
/// `index out of bounds: the len is 13165 but the index is 18319`, a stale
/// index pointing past a 13165-line `crates/reify-eval/src/engine_build.rs`.)
///
/// Deliberately does NOT clamp to `lines.len()` and scan from there: that
/// reads an arbitrary unrelated block and could fabricate an
/// `#[allow(dead_code)]` / `// G-allow:` the symbol never carried. `None` —
/// declining to answer — is the only answer that cannot invent one, and
/// [`stale_decl_line_diagnostic`] is what keeps it from being silent.
///
/// Takes `&[String]`, not `&[&str]`, so the caller's cached file contents
/// pass straight through without re-materialising an adapter per symbol.
fn extract_suppression(lines: &[String], decl_line_1based: usize) -> Option<DeclSuppression> {
    if decl_line_out_of_range(decl_line_1based, lines.len()) {
        return None;
    }
    let above = &lines[..decl_line_1based - 1];
    let block = leading_block(above);
    Some(DeclSuppression {
        has_allow_dead_code: block.iter().any(|line| allow_dead_code_attr(line).is_some()),
        has_cfg_test: block
            .iter()
            .any(|line| TEST_ONLY_STRICT.admits(CfgGate::classify(line))),
        g_allow_marker: g_allow_marker_for(above).map(str::to_owned),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::test_helpers::mentions_count;

    // ------------------------------------------------------------------
    // step-13 / step-14: extract_suppression
    // ------------------------------------------------------------------

    #[test]
    fn extract_suppression_all_flags() {
        let src = [
            "#[allow(dead_code)]",
            "#[cfg(test)]",
            "// G-allow: reason text",
            "pub fn my_fn() {}",
        ]
        .map(String::from);
        let found = extract_suppression(&src, 4)
            .expect("line 4 is in range, so the declaration was located");
        assert!(found.has_allow_dead_code, "has_allow_dead_code should be true");
        assert!(found.has_cfg_test, "has_cfg_test should be true");
        assert_eq!(found.g_allow_marker, Some("reason text".to_string()));
    }

    /// The distinction this seam exists for: "the declaration was READ and
    /// carries no opt-out" and "the declaration could not be located, so
    /// nothing was read" must be DIFFERENT answers.
    ///
    /// Under the neutral `(false, false, None)` triple they were byte-identical,
    /// and every consumer read the second as the first — reporting symbols whose
    /// authors had in fact opted out. `Some(DeclSuppression::default())` vs
    /// `None` is what keeps them apart, so the contrast is asserted directly
    /// rather than as two independent equalities that could both hold of one
    /// conflated value.
    #[test]
    fn extract_suppression_reads_a_clean_decl_but_declines_an_unlocatable_one() {
        let src = ["pub fn clean() {}"].map(String::from);
        let clean = extract_suppression(&src, 1);
        assert_eq!(
            clean,
            Some(DeclSuppression::default()),
            "an in-range declaration carrying no opt-out was READ — a positive \
             answer, not a declined one",
        );

        // Every way a declaration goes unlocatable, each distinct from `clean`.
        for (answer, cause) in [
            (extract_suppression(&src, 0), "line 0 (the wire reported none)"),
            (extract_suppression(&src, 2), "a line past lines.len() (stale index)"),
            (extract_suppression(&[], 1), "an empty lines slice"),
        ] {
            assert_eq!(answer, None, "{cause} must decline to answer");
            assert_ne!(
                answer, clean,
                "{cause} must not read as \"the author declined every opt-out\"",
            );
        }
    }

    #[test]
    fn extract_suppression_blank_g_allow_returns_none() {
        let src = ["// G-allow:", "pub fn my_fn() {}"].map(String::from);
        let found = extract_suppression(&src, 2).expect("line 2 is in range");
        assert!(
            found.g_allow_marker.is_none(),
            "blank G-allow: should not produce a marker"
        );
    }

    // ------------------------------------------------------------------
    // extract_suppression: scan stops at blank/code line between attrs
    // ------------------------------------------------------------------

    #[test]
    fn extract_suppression_stops_at_blank_line() {
        // The blank line between the attribute and the declaration means the
        // attribute is NOT contiguous — scanner should stop and not see it.
        let src = [
            "#[allow(dead_code)]",
            "",                    // blank line breaks contiguity
            "pub fn my_fn() {}",
        ]
        .map(String::from);
        let found = extract_suppression(&src, 3).expect("line 3 is in range");
        assert!(
            !found.has_allow_dead_code,
            "scanner should not cross blank line to find #[allow(dead_code)]"
        );
    }

    #[test]
    fn extract_suppression_stops_at_code_line() {
        // A non-attribute, non-comment line stops the upward scan.
        let src = [
            "#[allow(dead_code)]",
            "let x = 1;",          // code line breaks contiguity
            "#[cfg(test)]",
            "pub fn my_fn() {}",
        ]
        .map(String::from);
        let found = extract_suppression(&src, 4).expect("line 4 is in range");
        // cfg(test) is directly above the declaration — should be found.
        assert!(found.has_cfg_test, "cfg(test) is directly above the declaration");
        // allow(dead_code) is separated by a code line — should NOT be found.
        assert!(
            !found.has_allow_dead_code,
            "scanner should not cross code line to find #[allow(dead_code)]"
        );
    }

    /// #7066 A(1): a `///` marker is a G-allow marker here exactly as it is
    /// for the orphan script.
    #[test]
    fn extract_suppression_reads_a_triple_slash_g_allow() {
        let src = ["/// G-allow: reason", "pub fn f() {}"].map(String::from);
        let found = extract_suppression(&src, 2).expect("line 2 is in range");
        assert_eq!(found.g_allow_marker, Some("reason".to_string()));
    }

    #[test]
    fn extract_suppression_trims_a_g_allow_body() {
        let src = ["// G-allow: reason   ", "pub fn f() {}"].map(String::from);
        let found = extract_suppression(&src, 2).expect("line 2 is in range");
        assert_eq!(found.g_allow_marker, Some("reason".to_string()));
    }

    /// In the build its predicate selects, a `cfg_attr` allow opts the item
    /// out of dead-code warnings just as a plain `#[allow(dead_code)]` does.
    #[test]
    fn extract_suppression_reads_a_cfg_attr_dead_code_allow() {
        let src = ["#[cfg_attr(not(test), allow(dead_code))]", "pub fn f() {}"].map(String::from);
        let found = extract_suppression(&src, 2).expect("line 2 is in range");
        assert!(found.has_allow_dead_code);
    }

    /// An inner attribute cannot precede an item, so it ends the block.
    #[test]
    fn extract_suppression_stops_at_an_inner_attribute() {
        let src = ["// G-allow: r", "#![allow(x)]", "pub fn f() {}"].map(String::from);
        let found = extract_suppression(&src, 3).expect("line 3 is in range");
        assert_eq!(found.g_allow_marker, None);
    }

    // ------------------------------------------------------------------
    // step-6 / step-7: extract_suppression totality guard, IN-range boundary
    //
    // Pins the guard's `>` exactly, so a later widening to `>=` cannot go
    // unnoticed: the boundary `== lines.len()` (declaration on the final
    // line) is IN range and must still scan upward. The guard's OUT-of-range
    // half — line 0, past-EOF, empty slice — is pinned by
    // `extract_suppression_reads_a_clean_decl_but_declines_an_unlocatable_one`
    // above, which is also where the declined answer is contrasted against a
    // clean one.
    // ------------------------------------------------------------------

    #[test]
    fn extract_suppression_scans_upward_from_a_final_line_declaration() {
        let src = [
            "fn placeholder() {}",
            "#[allow(dead_code)]",
            "pub fn my_fn() {}",
        ]
        .map(String::from);
        let found = extract_suppression(&src, 3).expect(
            "decl_line_1based == lines.len() is IN range — the guard is strictly `>`",
        );
        assert!(
            found.has_allow_dead_code,
            "decl_line_1based == lines.len() must still scan upward for attrs"
        );
    }

    // ------------------------------------------------------------------
    // decl_line_out_of_range: the shared guard predicate
    // ------------------------------------------------------------------

    #[test]
    fn decl_line_out_of_range_boundary_cases() {
        assert!(
            decl_line_out_of_range(0, 10),
            "line 0 (not reported) is always out of range"
        );
        assert!(
            !decl_line_out_of_range(10, 10),
            "decl_line == line_count (final line) is IN range — strictly `>`, not `>=`"
        );
        assert!(
            decl_line_out_of_range(11, 10),
            "decl_line > line_count is out of range"
        );
        assert!(
            decl_line_out_of_range(1, 0),
            "any positive decl_line is out of range for a 0-line file"
        );
    }

    // ------------------------------------------------------------------
    // collect_stale_decl_lines: the enrichment loop's out-of-range
    // collection, factored out so its wiring is independently testable
    // ------------------------------------------------------------------

    #[test]
    fn collect_stale_decl_lines_only_reports_symbols_out_of_range() {
        fn sym(name: &str, file: &str, line: usize) -> ChangedSymbol {
            ChangedSymbol {
                name: name.to_string(),
                file: file.to_string(),
                line,
                suppression: None,
            }
        }
        let symbols = vec![
            sym("in_range", "a.rs", 5),   // in range for a.rs (10 lines) — excluded
            sym("zero_line", "b.rs", 0),  // line 0 — included
            sym("past_eof", "c.rs", 999), // past c.rs's 3 lines — included
            sym("unreadable", "d.rs", 1), // d.rs has no known line count — excluded
        ];
        let line_counts: HashMap<&str, usize> =
            HashMap::from([("a.rs", 10), ("b.rs", 10), ("c.rs", 3)]);
        let out_of_range =
            collect_stale_decl_lines(&symbols, |file| line_counts.get(file).copied());

        assert_eq!(
            out_of_range,
            vec![("b.rs".to_string(), 0, 10), ("c.rs".to_string(), 999, 3),],
            "must collect exactly the out-of-range symbols whose file's line count is known, \
             in symbol order; got {out_of_range:?}"
        );
    }

    // ------------------------------------------------------------------
    // read_source_lines_for_enrichment
    // ------------------------------------------------------------------

    #[test]
    fn read_source_lines_for_enrichment_nonexistent_path() {
        use std::path::Path;
        let path = Path::new("/nonexistent/path/that/does/not/exist.rs");
        let msg = read_source_lines_for_enrichment(path)
            .expect_err("a nonexistent path must read as an ERROR, not as an empty file");
        assert!(
            msg.contains("/nonexistent/path/that/does/not/exist.rs"),
            "diagnostic must contain the path; got: {msg}"
        );
        assert!(
            msg.contains("read"),
            "diagnostic must mention 'read'; got: {msg}"
        );
    }

    #[test]
    fn read_source_lines_for_enrichment_readable_file() {
        let tmp = tempfile::NamedTempFile::new().expect("create tempfile");
        std::fs::write(tmp.path(), "line one\nline two\nline three\n")
            .expect("write tempfile");
        assert_eq!(
            read_source_lines_for_enrichment(tmp.path()),
            Ok(vec![
                "line one".to_string(),
                "line two".to_string(),
                "line three".to_string()
            ]),
            "a readable file must return its lines"
        );

        // An EMPTY file read fine: `Ok(vec![])`, never the `Err` a
        // failed read produces. The two used to share one `vec![]`, and
        // they have opposite consequences downstream — an unreadable file
        // is already reported, an empty one still owes the operator a
        // stale-index line for every symbol it cannot locate.
        std::fs::write(tmp.path(), "").expect("truncate tempfile");
        assert_eq!(
            read_source_lines_for_enrichment(tmp.path()),
            Ok(Vec::new()),
            "an empty file is a successful read of no lines"
        );
    }

    // ------------------------------------------------------------------
    // step-7 / step-8: stale_decl_line_diagnostic
    //
    // The operator-visible half of the step-6 fix: a symbol whose wire line
    // is out of range no longer panics (step-6), but must not silently
    // degrade into unexplained P1 orphan findings either. This pure helper
    // summarises the out-of-range symbols collected by
    // `RealJCodemunchOps::get_changed_symbols`'s enrichment loop into ONE
    // diagnostic line, mirroring the "return the diagnostic, let the
    // caller `eprintln!` it" idiom of `read_source_lines_for_enrichment`
    // above (including its `reify-audit: jcodemunch` message prefix).
    // ------------------------------------------------------------------

    #[test]
    fn stale_decl_line_diagnostic_summarises_out_of_range_symbols() {
        assert!(
            stale_decl_line_diagnostic(&[]).is_none(),
            "empty slice must produce no diagnostic on the happy path"
        );

        let one = vec![(
            "crates/reify-eval/src/engine_build.rs".to_string(),
            18321usize,
            13165usize,
        )];
        let msg = stale_decl_line_diagnostic(&one).expect("one entry must produce a diagnostic");
        assert!(
            msg.contains("reify-audit: jcodemunch"),
            "diagnostic must carry the reify-audit: jcodemunch prefix; got: {msg}"
        );
        assert!(
            mentions_count(&msg, 1),
            "diagnostic must name the affected count 1; got: {msg}"
        );
        assert!(
            msg.contains("crates/reify-eval/src/engine_build.rs"),
            "diagnostic must name the path; got: {msg}"
        );
        assert!(
            msg.contains("18321"),
            "diagnostic must name the wire line 18321; got: {msg}"
        );
        assert!(
            msg.contains("13165"),
            "diagnostic must name the file's line count 13165; got: {msg}"
        );

        let three = vec![
            (
                "crates/reify-eval/src/engine_build.rs".to_string(),
                18321,
                13165,
            ),
            ("crates/other/src/lib.rs".to_string(), 500, 100),
            ("crates/third/src/mod.rs".to_string(), 42, 10),
        ];
        let msg3 =
            stale_decl_line_diagnostic(&three).expect("three entries must produce a diagnostic");
        assert!(
            mentions_count(&msg3, 3),
            "diagnostic must name the affected count 3; got: {msg3}"
        );
        assert!(
            msg3.contains("crates/reify-eval/src/engine_build.rs"),
            "diagnostic must name only the first entry's path; got: {msg3}"
        );
        assert!(
            !msg3.contains("crates/other/src/lib.rs"),
            "diagnostic must not name the second entry's path; got: {msg3}"
        );
        assert!(
            !msg3.contains("crates/third/src/mod.rs"),
            "diagnostic must not name the third entry's path; got: {msg3}"
        );
        assert!(
            mentions_count(&msg3, 13165),
            "diagnostic must report the FIRST entry's line count; got: {msg3}"
        );
        assert!(
            !mentions_count(&msg3, 100) && !mentions_count(&msg3, 10),
            "the reported line count belongs to the named entry alone — entries \
             can span files of different lengths, so the other entries' counts \
             must not appear; got: {msg3}"
        );
        assert_eq!(
            msg3.lines().count(),
            1,
            "diagnostic must stay one line regardless of the affected count; got: {msg3:?}"
        );
    }

    /// The bucketing itself, asserted as VALUES.
    ///
    /// `decl_line_out_of_range` folds two conditions into one predicate, so
    /// the CLASSIFICATION — not just the rendering — is real behaviour and
    /// needs its own pin. Pinning it only through the rendered message's
    /// prose (as this test's sibling below once did on its own) is brittle
    /// in both directions: a behaviour-neutral reword reds the suite, and a
    /// genuine mis-bucketing that happens to keep both remedy phrases
    /// present goes undetected.
    #[test]
    fn partition_stale_decl_lines_buckets_by_cause() {
        assert_eq!(stale_cause(0), StaleCause::NoLineReported);
        assert_eq!(
            stale_cause(1),
            StaleCause::PastEof,
            "any line the wire actually reported is past-EOF by the time it \
             reaches here — `decl_line_out_of_range` already excluded the \
             in-range ones"
        );
        assert_eq!(stale_cause(18321), StaleCause::PastEof);

        let (past_eof, no_line) = partition_stale_decl_lines(&[]);
        assert!(past_eof.is_empty() && no_line.is_empty());

        let mixed: Vec<StaleDeclLine> = vec![
            ("crates/some/src/lib.rs".to_string(), 0, 200),
            ("crates/other/src/lib.rs".to_string(), 500, 100),
            ("crates/third/src/mod.rs".to_string(), 0, 42),
            ("crates/fourth/src/mod.rs".to_string(), 9, 8),
        ];
        let (past_eof, no_line) = partition_stale_decl_lines(&mixed);
        assert_eq!(
            past_eof
                .iter()
                .map(|(f, _, _)| f.as_str())
                .collect::<Vec<_>>(),
            vec!["crates/other/src/lib.rs", "crates/fourth/src/mod.rs"],
            "past-EOF bucket must hold exactly the entries with a reported line, \
             in input order"
        );
        assert_eq!(
            no_line
                .iter()
                .map(|(f, _, _)| f.as_str())
                .collect::<Vec<_>>(),
            vec!["crates/some/src/lib.rs", "crates/third/src/mod.rs"],
            "no-line bucket must hold exactly the `0`-sentinel entries, in input order"
        );
        assert_eq!(
            past_eof.len() + no_line.len(),
            mixed.len(),
            "the partition must be total — an entry that fell out of both buckets \
             would be an out-of-range symbol reported to nobody"
        );
    }

    /// The two [`StaleCause`]s must carry different REMEDIES: a line past
    /// EOF means the index is stale (re-index), a line of `0` means the wire
    /// reported no usable one (a grammar drift — re-indexing changes
    /// nothing). Without this, `changed_symbols_from_wire`'s `unwrap_or(0)`
    /// routes a future jcodemunch that drops `line` from
    /// `get_changed_symbols` — as it already did for `find_references` —
    /// into telling the operator to re-index a perfectly current repo, once
    /// per symbol's worth of volume.
    ///
    /// Membership and counts are pinned structurally by
    /// [`partition_stale_decl_lines`]; what is left here is the WIRING —
    /// that each bucket's clause carries its OWN bucket's remedy — with one
    /// loose prose anchor per bucket. In a single-bucket message that
    /// positive assertion already catches a swap, since the other bucket's
    /// anchor would be the one present.
    #[test]
    fn stale_decl_line_diagnostic_splits_its_remedy_by_cause() {
        // `wire_line == 0` — the no-line sentinel — on its own.
        let no_line: Vec<StaleDeclLine> = vec![("crates/some/src/lib.rs".to_string(), 0, 200)];
        let msg = stale_decl_line_diagnostic(&no_line).expect("a 0 entry must diagnose");
        assert!(
            msg.contains("`line` column"),
            "the 0 sentinel's clause must carry the grammar-drift remedy, not the \
             stale-index one; got: {msg}"
        );
        assert!(
            msg.contains("reify-audit: jcodemunch"),
            "diagnostic must carry the reify-audit: jcodemunch prefix; got: {msg}"
        );
        assert!(
            msg.contains("crates/some/src/lib.rs"),
            "diagnostic must name the path; got: {msg}"
        );
        assert!(
            mentions_count(&msg, 0),
            "diagnostic must still report the wire line it read (0); got: {msg}"
        );

        // Past EOF on its own.
        let past_eof: Vec<StaleDeclLine> = vec![("crates/other/src/lib.rs".to_string(), 500, 100)];
        let msg_eof =
            stale_decl_line_diagnostic(&past_eof).expect("a past-EOF entry must diagnose");
        assert!(
            msg_eof.contains("re-index"),
            "a line past EOF is exactly the stale-index case; got: {msg_eof}"
        );

        // Mixed: both causes present at once must both be reported, each
        // with its own count and first entry, still on ONE line.
        let mixed: Vec<StaleDeclLine> = vec![
            ("crates/some/src/lib.rs".to_string(), 0, 200),
            ("crates/other/src/lib.rs".to_string(), 500, 100),
            ("crates/third/src/mod.rs".to_string(), 0, 42),
        ];
        let msg_mixed = stale_decl_line_diagnostic(&mixed).expect("mixed entries must diagnose");
        assert!(
            msg_mixed.contains("re-index") && msg_mixed.contains("`line` column"),
            "both causes must be reported when both are present; got: {msg_mixed}"
        );
        let (eof_bucket, no_line_bucket) = partition_stale_decl_lines(&mixed);
        assert!(
            mentions_count(&msg_mixed, no_line_bucket.len()),
            "the no-line bucket's own size must appear; got: {msg_mixed}"
        );
        assert!(
            msg_mixed.contains(no_line_bucket[0].0.as_str())
                && msg_mixed.contains(eof_bucket[0].0.as_str()),
            "each bucket must name its OWN first entry; got: {msg_mixed}"
        );
        assert!(
            !msg_mixed.contains(no_line_bucket[1].0.as_str()),
            "only each bucket's first entry is named; got: {msg_mixed}"
        );
        assert_eq!(
            msg_mixed.lines().count(),
            1,
            "splitting the remedy must not split the line; got: {msg_mixed:?}"
        );
    }

    /// A declaring file that reads FINE but is EMPTY — truncated by the very
    /// refactor that made the index stale — leaves every one of its symbols
    /// unlocatable, and must be summarised rather than silently skipped.
    ///
    /// Its sibling — a file that could not be READ at all — must stay OUT
    /// of that summary: it already has its own per-path diagnostic, and
    /// counting it here too double-reports it. Keeping the two apart is
    /// what [`read_source_lines_for_enrichment`]'s `Result` is for; a
    /// single empty `Vec` for both leaves zero operator output on the input
    /// shape most likely to BE a stale index.
    #[test]
    fn enrich_suppression_flags_reports_a_readable_but_empty_declaring_file() {
        fn sym(file: &str, line: usize) -> ChangedSymbol {
            ChangedSymbol {
                name: "widget".to_string(),
                file: file.to_string(),
                line,
                suppression: None,
            }
        }

        let tmp = tempfile::TempDir::new().expect("create tempdir");
        std::fs::write(tmp.path().join("empty.rs"), "").expect("write empty.rs");

        let mut symbols = vec![sym("empty.rs", 7)];
        let msg = enrich_suppression_flags(&mut symbols, tmp.path()).expect(
            "a readable-but-empty declaring file leaves its symbols unlocatable — \
             that must be reported, not silently skipped",
        );
        assert!(
            msg.contains("empty.rs"),
            "diagnostic must name the empty declaring file; got: {msg}"
        );
        assert_eq!(
            symbols[0].suppression, None,
            "nothing is locatable in a 0-line file — the declaration was never \
             found, so suppression stays UNKNOWN; got {:?}",
            symbols[0]
        );

        // The sibling state must stay OUT of the summary: a file that could
        // not be read at all is already reported once per path by
        // `read_source_lines_for_enrichment`, so counting it here too would
        // double-report it.
        let mut unreadable = vec![sym("does-not-exist.rs", 7)];
        assert!(
            enrich_suppression_flags(&mut unreadable, tmp.path()).is_none(),
            "an unreadable file has its own per-path diagnostic and must not \
             also appear in the stale-index summary"
        );
    }

    /// The third way a declaration goes unlocatable, and the one that had no
    /// test at all before this seam grew an "unknown": the declaring file
    /// could not be READ, so nothing was scanned.
    ///
    /// The sibling above pins the OPERATOR-facing half of this state (an
    /// unreadable file stays out of the stale-index summary because it has
    /// its own per-path diagnostic). This pins the DETECTOR-facing half: what
    /// the symbol itself carries afterwards must be "unknown", never
    /// "checked, carries nothing" — the latter is what turns an unreadable
    /// file into a false-positive orphan for every symbol it declares.
    #[test]
    fn enrich_suppression_flags_leaves_suppression_unknown_for_an_unreadable_declaring_file() {
        let tmp = tempfile::TempDir::new().expect("create tempdir");
        // Deliberately never written: the path does not exist under the root.
        let mut symbols = vec![ChangedSymbol {
            name: "widget".to_string(),
            file: "does-not-exist.rs".to_string(),
            line: 7,
            suppression: None,
        }];

        let _ = enrich_suppression_flags(&mut symbols, tmp.path());

        assert_eq!(
            symbols[0].suppression, None,
            "a declaring file that could not be read leaves suppression \
             UNKNOWN — enrichment scanned nothing, so it may not report that \
             the author declined every opt-out; got {:?}",
            symbols[0]
        );
        assert!(
            !symbols[0].decl_located(),
            "decl_located() is the accessor a detector branches on; got {:?}",
            symbols[0]
        );
    }

    /// The POSTCONDITION, exercised the only way it is distinguishable from
    /// an assignment that fires only when the file read succeeds: a symbol
    /// that arrives already carrying a judgement, whose declaring file cannot
    /// be read now. Enrichment must RE-DERIVE `None` rather than let the
    /// stale `Some(..)` stand — leaving it is precisely the "evidence of
    /// absence" this seam exists to eliminate, and a conditional assignment
    /// passes every other test in this file while failing this one.
    #[test]
    fn enrich_suppression_flags_overwrites_a_judgement_it_can_no_longer_verify() {
        let tmp = tempfile::TempDir::new().expect("create tempdir");
        // Deliberately never written: the path does not exist under the root.
        let mut symbols = vec![ChangedSymbol {
            name: "widget".to_string(),
            file: "does-not-exist.rs".to_string(),
            line: 7,
            suppression: Some(DeclSuppression {
                has_allow_dead_code: true,
                ..DeclSuppression::default()
            }),
        }];

        let _ = enrich_suppression_flags(&mut symbols, tmp.path());

        assert_eq!(
            symbols[0].suppression, None,
            "enrichment establishes its own postcondition rather than assuming \
             the caller's: a declaration it could not read is UNKNOWN, whatever \
             the slice arrived carrying; got {:?}",
            symbols[0]
        );
    }

    /// The diagnostic half of the past-EOF crash reproduction, whose
    /// end-to-end half (`get_changed_symbols` returns the symbol, suppression
    /// unknown) is `tests/jcodemunch_client.rs`'s
    /// `get_changed_symbols_does_not_panic_when_the_wire_line_is_past_eof`.
    ///
    /// The degradation must not be SILENT. `get_changed_symbols` prints the
    /// stale-index diagnostic to the process's own stderr, which an
    /// in-process test cannot read, so this asserts on the seam it prints:
    /// a declaration line past the declaring file's end yields a diagnostic
    /// naming the file and the out-of-range line, and leaves the symbol's
    /// suppression UNKNOWN.
    #[test]
    fn enrich_suppression_flags_reports_a_past_eof_wire_line_as_a_stale_index() {
        let tmp = tempfile::TempDir::new().expect("create tempdir");
        std::fs::write(tmp.path().join("a.rs"), "line one\nline two\nline three\n")
            .expect("write a.rs");
        let mut symbols = vec![ChangedSymbol {
            name: "widget".to_string(),
            file: "a.rs".to_string(),
            line: 99,
            suppression: None,
        }];

        let diagnostic = enrich_suppression_flags(&mut symbols, tmp.path()).expect(
            "a past-EOF declaration line must produce a stale-index diagnostic, \
             not a silently declined answer",
        );

        assert!(
            diagnostic.contains("a.rs"),
            "diagnostic must name the declaring file; got: {diagnostic}"
        );
        assert!(
            diagnostic.contains("99"),
            "diagnostic must name the out-of-range wire line 99; got: {diagnostic}"
        );
        assert_eq!(
            symbols[0].suppression, None,
            "declaration line could not be located past EOF — suppression must \
             stay UNKNOWN, neither fabricated from an unrelated block of the \
             file nor reported as \"carries no opt-out\"; got {:?}",
            symbols[0]
        );
    }
}
