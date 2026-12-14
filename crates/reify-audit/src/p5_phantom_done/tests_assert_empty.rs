//! P5's H1 pass: an added test fn whose name marks it a placeholder with empty
//! intent, and whose body asserts an empty result, gets a Medium finding.

use crate::kind::Kind;
use crate::{AuditContext, EvidenceRef, Finding, Severity, TaskMetadata};

// Empty/vacuous assertion patterns scanned for by H1 (gate b).
// Each is matched as a substring of added lines within a fn body.
const EMPTY_ASSERTION_PATTERNS: &[&str] = &[
    ".is_empty()",
    "vec![]",
    "Vec::new()",
    "assert_eq!(result, 0)",
    "assert_eq!(result, [])",
    "assert_eq!(0,",
    "assert_eq!([], ",
    "assert_eq!(vec![]",
    "assert_eq!(Vec::new()",
];

// Placeholder/stub markers for H1 fn-name gate (gate a, case-insensitive).
// A test fn name containing any of these signals a deliberately-placeholder
// test rather than a legitimate empty-result test (design caveat task 4140).
//
// NOTE: "empty" is intentionally NOT in this list. Many legitimate test names
// contain the word 'empty' as a domain noun (e.g. `handles_empty_input`,
// `returns_error_on_empty_list`, `empty_collection_is_valid`). Including it
// would generate false positives for tests that correctly assert an empty result
// for an empty input — exactly the class of legitimate test the double-gate is
// designed to spare. The concrete incident fn name
// `activate_expands_geometric_params_placeholder_to_empty_list` still triggers
// via the stronger "placeholder" marker. Per task 4140 §FP-control.
const PLACEHOLDER_MARKERS: &[&str] = &[
    "placeholder",
    "not_yet",
    "notyet",
    "stub",
    "todo",
    "unimplemented",
];

// Empty-intent tokens for H1 fn-name gate (gate c, the third signal added in
// task 4141 to harden against domain-noun false positives).
//
// A test fn name must contain at least one of these tokens in addition to a
// PLACEHOLDER_MARKERS match before the body-empty-assertion gate (gate b) is
// armed. This three-signal gate suppresses domain-noun FPs observed in the
// live corpus during task 4141's validation sweep:
//
//   - `tessellate_sentinel_placeholder_continues_independent_ops`: carries
//     "placeholder" as a geometry-sentinel noun; no empty-intent token → NOT
//     flagged.
//   - `stub_kernel_export_returns_error`: carries "stub" as a kernel-module
//     noun; no empty-intent token → NOT flagged.
//
// The genuine incident pattern still fires:
//   - `activate_expands_geometric_params_placeholder_to_empty_list`: carries
//     both "placeholder" (marker, gate a) AND "empty" (empty-intent, gate c)
//     in its name → still flagged.
//
// Token design rationale:
// - "empty", "none", "nil", "zero", "vacuous", "nothing" are chosen as
//   unambiguous empty-result-intent indicators that do not collide as
//   substrings with common identifiers (e.g. "nil" is not in "until";
//   "none" is not in "independent" or "continues").
// - "no_" (with trailing underscore) is included to match `no_results`,
//   `no_items`, `no_warnings` etc. while excluding common fragments like
//   "independent", "canonical", "not_yet" that don't contain the "no_" bigram.
//
// Precision/recall tradeoff: a masking test whose name carries a marker but
// lacks any empty-intent noun would be missed by this gate. This is the
// correct bias for a visibility-only Medium signal — low-confidence signals
// stay suppressable. Broader tuning (word-boundary marker matching, etc.) is
// filed as a follow-up. Per task 4141 live-corpus FP validation; see
// docs/prds/p5-h1-h2-live-corpus-fp-validation.md.
const EMPTY_INTENT_NAME_TOKENS: &[&str] = &[
    "empty",
    "none",
    "nil",
    "zero",
    "vacuous",
    "nothing",
    "no_",
];

/// Gates (a) and (c) of H1, which always apply together: `fn_name` carries a
/// placeholder marker AND an empty-intent token, so the fn's added lines are
/// scanned for gate (b). The H1 prefilter and the per-path walk both ask
/// through here, so the two cannot disagree on which declarations arm H1.
fn arms_h1(fn_name: &str) -> bool {
    PLACEHOLDER_MARKERS.iter().any(|m| fn_name.contains(m))
        && EMPTY_INTENT_NAME_TOKENS.iter().any(|t| fn_name.contains(t))
}

/// Returns `true` when `line` contains a vacuous empty-assertion pattern
/// (gate b of the H1 double-gate), with one exception: a `.is_empty()` that is
/// part of a negated expression (e.g. `assert!(!result.is_empty())`) does NOT
/// satisfy the gate — asserting non-empty is not a vacuous assertion.
///
/// Negation detection: strip identifier characters (word chars) from the end
/// of the text before `.is_empty()`; if what remains ends with `!`, the call
/// is negated. This correctly handles `!result.is_empty()` (where `!` precedes
/// the receiver, not the dot) while not mistaking `assert!(result.is_empty()`
/// (which ends with `(` after stripping `result`) for a negation.
fn line_has_empty_assertion(line: &str) -> bool {
    for pat in EMPTY_ASSERTION_PATTERNS {
        let Some(pos) = line.find(pat) else {
            continue;
        };
        // Special-case: detect negated `.is_empty()` — asserting NON-empty.
        // Strip word characters from the end of the text before `.is_empty()`.
        // If what remains ends with `!`, the receiver was negated (e.g.
        // `!result.is_empty()`). Does not catch chained calls like
        // `!x.to_vec().is_empty()` (rare in tests; accepted limitation).
        if *pat == ".is_empty()" {
            let before_trimmed = line[..pos].trim_end_matches(|c: char| c.is_alphanumeric() || c == '_');
            if before_trimmed.ends_with('!') {
                continue; // negated: asserting non-empty
            }
        }
        return true;
    }
    false
}

/// Extract the function name from a line that is a Rust `fn` declaration.
/// Returns `None` when the line is not a function declaration. Anchors to the
/// start of the non-whitespace content so that `fn ` occurring inside a doc
/// comment, string literal, or another identifier context is NOT mistakenly
/// treated as a declaration boundary.
///
/// Accepted leading patterns (after stripping leading whitespace):
/// - `fn ` / `pub fn ` / `async fn ` / `pub async fn `
/// - `pub(<vis>) fn ` (e.g. `pub(crate) fn`, `pub(super) fn`)
///
/// Suggestion 4 from the code review (task 4140 amendment pass).
fn extract_fn_name(line: &str) -> Option<String> {
    let trimmed = line.trim_start();
    // Determine whether this trimmed line begins with a fn declaration.
    let is_fn_decl = trimmed.starts_with("fn ")
        || trimmed.starts_with("pub fn ")
        || trimmed.starts_with("async fn ")
        || trimmed.starts_with("pub async fn ")
        || (trimmed.starts_with("pub(") && trimmed.contains(") fn "));
    if !is_fn_decl {
        return None;
    }
    // Find `fn ` within the (already-anchored) trimmed line and extract the name.
    let fn_kw_pos = trimmed.find("fn ")?;
    let after_fn = &trimmed[fn_kw_pos + 3..];
    let name = after_fn.split('(').next()?.trim().to_lowercase();
    if name.is_empty() { None } else { Some(name) }
}

/// H1 — tests-assert-empty pass (three-signal gate, task 4141 precision hardening).
///
/// For each test-path entry in `metadata.files`, reads the added lines via
/// `GitOps::diff_added_lines_in_commit(commit, path)` and emits a
/// `P5TestsAssertEmpty` `Medium` finding ONLY when an added test fn satisfies
/// ALL THREE signals:
///
/// (a) carries a placeholder/not_yet/notyet/stub/todo/unimplemented marker in
///     its fn name (case-insensitive substring match; see `PLACEHOLDER_MARKERS`);
/// (c) carries an empty-intent token (e.g. "empty", "none", "nil", "zero",
///     "no_") in its fn name (see `EMPTY_INTENT_NAME_TOKENS`);
/// (b) has an empty/vacuous assertion within that fn's added lines
///     (see `EMPTY_ASSERTION_PATTERNS` and [`line_has_empty_assertion`]).
///
/// The three-signal gate suppresses the live-corpus domain-noun false positives
/// identified in task 4141's validation sweep (e.g. `tessellate_sentinel_
/// placeholder_continues_independent_ops`, `stub_kernel_export_returns_error`)
/// while preserving recall for the genuine incident pattern
/// `activate_expands_geometric_params_placeholder_to_empty_list` (carries BOTH
/// "placeholder" and "empty" in its name). Design caveat: task 4140 §FP-control;
/// task 4141 live-corpus validation; see
/// docs/prds/p5-h1-h2-live-corpus-fp-validation.md.
///
/// ## 4141 live-corpus validation note
///
/// Task 4141 ran a live H1 sweep and found a non-zero, partly-irreducible FP
/// rate from domain-noun marker usages in the corpus (53 test fns containing
/// "stub" and 25 containing "placeholder" as domain nouns). The third signal
/// (gate c: name-empty-intent) reduces this FP class substantially while
/// preserving the genuine incident pattern. H1 remains at `Severity::Medium`
/// (non-blocking for the D-1 hook) pending a fresh post-refinement NON-vacuous
/// validation sweep; see docs/prds/p5-h1-h2-live-corpus-fp-validation.md §6
/// for the promotion criteria a future task must meet.
///
/// Fn-declaration detection is anchored to the start of the non-whitespace
/// content of the line (via [`extract_fn_name`]) to avoid spurious matches on
/// `fn ` inside doc comments, string literals, or other non-declaration
/// contexts.
///
/// Skipped when `done_provenance.commit` is absent (no commit to diff).
///
/// Prefiltered: one superset of the added lines over all the task's test paths
/// ([`crate::GitOps::added_lines_in_commit_superset`]) holds every
/// line any per-path diff adds, so when none of its lines declares a fn that
/// [`arms_h1`], no per-path walk can fire and none is run. A failed superset
/// query answers nothing, and the per-path walk decides as before; a per-path
/// diff git did not give has no lines to fire on.
///
/// # Known limitation
///
/// H1 only fires when the `fn <name>(` declaration line itself appears among
/// the commit's added lines. If a developer adds assertion lines into a
/// pre-existing placeholder fn (signature unchanged), `current_fn_name` remains
/// `None` and the heuristic silently misses the case. This is an accepted
/// limitation: closing the gap would require a `GitOps::read_file_at_commit`
/// seam not currently available. The incident fixtures all add the whole fn,
/// confirming the heuristic covers the target pattern. Per task 4140
/// §H1-known-limitations.
pub(super) fn check_tests_assert_empty(ctx: &AuditContext, meta: &TaskMetadata) -> Vec<Finding> {
    let Some(commit) = meta.done_provenance.as_ref().and_then(|p| p.commit.as_deref()) else {
        return vec![];
    };
    let test_paths: Vec<String> = meta
        .files
        .iter()
        .filter(|p| crate::source_shape::is_test_path(p))
        .cloned()
        .collect();
    if test_paths.is_empty() {
        return vec![];
    }
    if let Ok(union) = ctx
        .git()
        .added_lines_in_commit_superset(commit, &test_paths)
        && !union
            .iter()
            .any(|(_, line)| extract_fn_name(line).is_some_and(|name| arms_h1(&name)))
    {
        return vec![];
    }

    let mut findings = Vec::new();
    for path in &test_paths {
        let added = ctx
            .git()
            .diff_added_lines_in_commit(commit, path)
            .unwrap_or_default();
        // Walk added lines tracking the current fn name.
        // State machine: once we see an anchored fn declaration, we record the
        // lowercased fn name until the next declaration, accumulating the fn's
        // added lines. A placeholder-named fn whose accumulated lines contain a
        // vacuous assertion (and is not a negated non-empty assertion) fires the
        // finding. Uses extract_fn_name to anchor detection to declaration lines
        // only, and line_has_empty_assertion to exclude negated .is_empty() calls.
        let mut current_fn_name: Option<String> = None;
        let mut fn_armed = false;
        let mut fn_has_empty_assertion = false;
        let mut found_in_file = false;

        for (_, line) in &added {
            // Detect a new fn declaration (anchored to declaration start).
            if let Some(fn_name) = extract_fn_name(line) {
                // Flush the previous fn if it triggered all three gates.
                if fn_armed && fn_has_empty_assertion {
                    found_in_file = true;
                }
                fn_armed = arms_h1(&fn_name);
                fn_has_empty_assertion = false;
                current_fn_name = Some(fn_name);
            }

            // Within a fn, check for vacuous assertions (excluding negated !is_empty()).
            // Gates a and c (the fn name) must pass before we arm gate b.
            if current_fn_name.is_some() && fn_armed && line_has_empty_assertion(line) {
                fn_has_empty_assertion = true;
            }
        }
        // Flush the last fn.
        if fn_armed && fn_has_empty_assertion {
            found_in_file = true;
        }

        if found_in_file {
            findings.push(Finding::for_task(
                Kind::P5TestsAssertEmpty,
                Severity::Medium,
                &meta.task_id,
                format!(
                    "added test in {} carries a placeholder fn name AND empty-intent token \
                     AND asserts an empty/vacuous result — possible placeholder test masking \
                     a not-yet-implemented capability (task 4141 H1 three-signal gate)",
                    path
                ),
            )
            .with_evidence(EvidenceRef::File { path: path.clone() }));
        }
    }
    findings
}
