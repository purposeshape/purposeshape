//! P5's H2 pass: a cross-crate done task's changed symbols that no non-test
//! workspace caller reaches, and the findings that say when H2 examined nothing.

use crate::caller_lookup::CallerLookups;
use crate::kind::{Kind, UnexaminedScope};
use crate::{
    AuditContext, ChangedSymbol, EvidenceRef, Finding, JCodemunchCallFailed, Severity, TaskMetadata,
};

/// H2 — live-path-stranded pass (with cross-crate gate + suppression guards, step-10).
///
/// Emits `P5LivePathStranded` `Medium` only when ALL of:
///
/// 1. **Cross-crate gate**: `metadata.files` span >=2 distinct `crates/<name>/`
///    roots (computed by [`crate_root_count`]). Single-crate orphans are P1's
///    grace-windowed domain; H2 scopes to the documented cross-crate relocation
///    pattern to avoid duplicating noisy P1 findings.
/// 2. **No commit**: skipped when `done_provenance.commit` is absent.
/// 3. **Per-symbol locatability guard**: the declaration could not be located
///    ([`crate::ChangedSymbol::decl_located`]), so whether its author opted out
///    is UNKNOWN rather than "no" — SKIPPED, not stranded. Shaped identically
///    to `p1_producer_orphan`'s so the two detectors cannot drift.
/// 4. **Per-symbol suppression guards** (reuses P1's opt-out set):
///    - Symbol file starts with `crates/reify-stdlib/` (scope-exclude).
///    - `has_allow_dead_code` or `has_cfg_test` (intentional-orphan opt-outs).
///    - Non-blank `// G-allow:` marker (the last two via
///      [`crate::DeclSuppression::opts_out`]).
/// 5. **No non-test workspace caller**: `find_references` answers with only
///    test-path refs (or none) for the symbol ([`crate::caller_lookup::has_non_test_caller`]).
///    A lookup that FAILS answers nothing: the symbol is skipped, not
///    stranded.
///
/// Design rationale: cross-crate gate keeps H2 off of P1's single-crate turf;
/// suppression guards keep H2 and P1 semantically consistent. Task 4140 §H2.
///
/// ## 4141 live-corpus validation note
///
/// Task 4141 found H2 could not be live-validated: every P5 run bound
/// `NoopJCodemunchOps`, whose `get_changed_symbols` answers nothing, so a
/// zero-finding H2 sweep was **vacuous**. A `--pattern P5` run (and a default
/// sweep) now handshakes for H2 (the bin's `needs_jcodemunch`), and a run
/// whose seam is unavailable, and which sweeps a task H2 would examine,
/// records H2 as one run-level [`Pattern::P5LivePathUnexamined`](crate::Pattern::P5LivePathUnexamined)
/// (`live_path_run_unexamined`) rather than reading as clean. `--pre-done` and `--no-jcodemunch` still bind the
/// stub. H2 stays `Severity::Medium` (non-blocking for the D-1 hook) until a
/// promotion meets `docs/prds/p5-h1-h2-live-corpus-fp-validation.md` §6: a
/// non-vacuous live sweep with a measured FP rate ≤ 5%.
///
/// A FAILED `get_changed_symbols` query yields one Low
/// [`Pattern::P5LivePathUnexamined`](crate::Pattern::P5LivePathUnexamined) ([`live_path_unexamined`]), as P1 does.
/// So does a task with one or more FAILED `find_references` lookups
/// ([`live_path_symbols_unexamined`]): one finding naming every skipped
/// symbol, while the task's other symbols are still examined. An answered
/// query that left nothing to examine — an empty slice, or every
/// symbol with an unlocatable declaration — gets a stderr vacuous breadcrumb
/// via [`h2_vacuous_breadcrumb`] (task 4144).
///
/// An inert seam ([`crate::JCodemunchOps::is_inert`], e.g. `--no-jcodemunch`,
/// and always at pre-done) is not queried at all: every task is skipped here,
/// and each entry point instead prints ONE line naming how many cross-crate
/// tasks went unexamined ([`h2_inert_skip_breadcrumb`]) rather than one
/// vacuous line per task.
pub(super) fn check_live_path_stranded(ctx: &AuditContext, meta: &TaskMetadata) -> Vec<Finding> {
    if ctx.jcodemunch().is_inert() {
        return vec![];
    }
    let Some((since_sha, until_sha)) = h2_range(meta) else {
        return vec![];
    };

    let symbols = match ctx.jcodemunch().get_changed_symbols(&since_sha, until_sha) {
        Ok(symbols) => symbols,
        Err(failure) => {
            return vec![live_path_unexamined(
                &meta.task_id,
                &since_sha,
                until_sha,
                &failure,
            )];
        }
    };
    if let Some(msg) = h2_vacuous_breadcrumb(&symbols, &meta.task_id, &since_sha, until_sha) {
        eprintln!("{msg}");
    }
    let examinable = symbols.into_iter().filter(|symbol| {
        // Same three-state reading as p1_producer_orphan: an unlocatable
        // declaration means UNKNOWN, not "no opt-out". Skip rather than strand.
        //
        // Per-symbol guards: stdlib scope-exclude, intentional-orphan opt-outs
        // (#[allow(dead_code)], #[cfg(test)]), and non-blank G-allow marker.
        // Delegated to crate::jcodemunch_ops::is_symbol_suppressed so that P1 and P5 H2 share
        // the same opt-out semantics and cannot drift independently.
        symbol.decl_located() && !crate::jcodemunch_ops::is_symbol_suppressed(symbol)
    });
    // A failed lookup is not "no caller": skip and record the symbol,
    // as p1_producer_orphan does, and examine the rest.
    let lookups = crate::caller_lookup::lookup_callers(ctx.jcodemunch(), examinable);
    let mut findings: Vec<Finding> = lookups
        .unconsumed
        .iter()
        .map(|symbol| stranded_finding(&meta.task_id, symbol))
        .collect();
    findings.extend(live_path_symbols_unexamined(
        &meta.task_id,
        &since_sha,
        until_sha,
        &lookups,
    ));
    findings
}

/// The Medium `P5LivePathStranded` finding for a changed `symbol` of done
/// task `task_id` that has no non-test workspace caller.
fn stranded_finding(task_id: &str, symbol: &ChangedSymbol) -> Finding {
    Finding::for_task(
        Kind::P5LivePathStranded,
        Severity::Medium,
        task_id,
        format!(
            "changed symbol `{}` at {}:{} has no non-test workspace caller — \
             possible live-path stranding from a cross-crate relocation \
             (task 4140 H2)",
            symbol.name, symbol.file, symbol.line
        ),
    )
    .with_evidence(EvidenceRef::File {
        path: symbol.file.clone(),
    })
}

/// The `get_changed_symbols` range `(since, until)` H2 queries for `meta`, or
/// `None` when H2 does not examine it: a task whose `metadata.files` span
/// fewer than two `crates/<name>/` roots (P1's single-crate domain), or one
/// with no provenance commit.
fn h2_range(meta: &TaskMetadata) -> Option<(String, &str)> {
    if crate_root_count(&meta.files) < 2 {
        return None;
    }
    let commit = meta.done_provenance.as_ref()?.commit.as_deref()?;
    Some((format!("{commit}^1"), commit))
}

/// The finding for a cross-crate done task H2 could not examine because its
/// `get_changed_symbols` query failed. Low, so it never moves the exit code,
/// and worded so that the task's lack of `P5LivePathStranded` findings
/// cannot be read as a clean result. `evidence` is empty: the failed query
/// returned no symbol or file to cite.
fn live_path_unexamined(
    task_id: &str,
    since_sha: &str,
    until_sha: &str,
    failure: &JCodemunchCallFailed,
) -> Finding {
    Finding::for_task(
        Kind::P5LivePathUnexamined(UnexaminedScope::Task),
        Severity::Low,
        task_id,
        format!(
            "H2 could not examine done task {task_id}: \
             the {since_sha}..{until_sha} query failed ({failure}); zero \
             live-path-stranded findings for this task are not a clean result \
             — re-run once jcodemunch answers"
        ),
    )
}

/// The finding for a cross-crate done task some of whose symbols H2 could
/// not examine because their `find_references` lookups failed, or `None`
/// when every lookup answered. Low, and worded so that those symbols' lack
/// of `P5LivePathStranded` findings cannot be read as a clean result; the
/// task's other symbols were examined, so a stranded finding beside it is
/// genuine.
///
/// One finding per task however many lookups failed: the summary names every
/// skipped symbol and the first failure, and `evidence` cites each skipped
/// symbol's declaration ([`crate::caller_lookup::SkippedSymbols`]).
fn live_path_symbols_unexamined(
    task_id: &str,
    since_sha: &str,
    until_sha: &str,
    lookups: &CallerLookups,
) -> Option<Finding> {
    let skipped = lookups.skipped()?;
    Some(
        Finding::for_task(
            Kind::P5LivePathUnexamined(UnexaminedScope::Task),
            Severity::Low,
            task_id,
            format!(
                "H2 could not examine {count} symbol(s) of \
                 done task {task_id} from {since_sha}..{until_sha} ({names}): \
                 {first_failure}; zero live-path-stranded findings for them are \
                 not a clean result — re-run once jcodemunch answers",
                count = skipped.count,
                names = skipped.names,
                first_failure = skipped.first_failure,
            ),
        )
        .with_all_evidence(skipped.evidence),
    )
}

/// The run-level finding for a run whose `swept` tasks H2 examined none of,
/// because it had no usable jcodemunch session: `reason` says why. `None`
/// when no swept task is one H2 would have queried (one with an
/// [`h2_range`]), since their zero H2 findings are then clean whatever the
/// seam.
pub(super) fn run_unexamined_finding<'a>(
    swept: impl IntoIterator<Item = &'a TaskMetadata>,
    reason: &str,
) -> Option<Finding> {
    let reaches_h2 = swept.into_iter().any(|meta| h2_range(meta).is_some());
    reaches_h2.then(|| {
        Finding::run_level(
            Kind::P5LivePathUnexamined(UnexaminedScope::Run),
            Severity::Low,
            format!(
                "H2 ran without jcodemunch this run ({reason}); \
                 zero live-path-stranded findings are not a clean result — re-run \
                 once jcodemunch answers"
            ),
        )
    })
}

/// The one stderr line an entry point prints when H2 skipped its `audited`
/// tasks because the seam is inert — a sweep's whole corpus, or the pre-done
/// hook's one task — or `None` when the seam is live or no audited task is one
/// H2 would have queried.
pub(super) fn h2_inert_skip_breadcrumb(
    ctx: &AuditContext,
    audited: &[&TaskMetadata],
) -> Option<String> {
    if !ctx.jcodemunch().is_inert() {
        return None;
    }
    let skipped = audited
        .iter()
        .filter(|meta| h2_range(meta).is_some())
        .count();
    (skipped > 0).then(|| {
        format!(
            "reify-audit: H2 (live-path-stranded) skipped for {skipped} cross-crate \
             task(s): the jcodemunch seam is inert, so none was queried — zero \
             live-path-stranded findings are not a clean result"
        )
    })
}

/// Returns a `reify-audit:` prefixed stderr breadcrumb message when H2's
/// per-symbol pass examined NOTHING, so operators can distinguish a vacuous
/// sweep from a legitimately clean corpus. Two ways in, each with its own
/// clause because each has its own remedy:
///
/// - `get_changed_symbols` returned nothing — jcodemunch is unwired, or the
///   range really does introduce no symbol.
/// - Symbols arrived but not one declaration was locatable
///   ([`crate::jcodemunch_ops::wholly_unlocatable_count`]), so the guard below skipped every
///   row. This one is the quiet failure: the jcodemunch grammar drift that
///   produces it used to announce itself as a false-positive storm.
///
/// Returns `None` when at least one symbol was examined (normal sweep; no
/// annotation needed). Mirrors the `Option<String>`-diagnostic pattern from
/// `jcodemunch_client.rs::read_source_lines_for_enrichment`.
fn h2_vacuous_breadcrumb(
    symbols: &[ChangedSymbol],
    task_id: &str,
    since_sha: &str,
    until_sha: &str,
) -> Option<String> {
    let cause = if symbols.is_empty() {
        format!(
            "get_changed_symbols returned empty for {since_sha}..{until_sha} \
             (corpus clean OR jcodemunch not wired / NoopJCodemunchOps)"
        )
    } else {
        let unlocatable = crate::jcodemunch_ops::wholly_unlocatable_count(symbols)?;
        format!(
            "all {unlocatable} symbol(s) from {since_sha}..{until_sha} had an \
             unlocatable declaration and were skipped unexamined (jcodemunch \
             substrate degraded, not a clean corpus)"
        )
    };
    Some(format!(
        "reify-audit: H2 (live-path-stranded) vacuous for task {task_id}: \
         {cause} — H2 produced no findings"
    ))
}

/// Count the number of distinct `crates/<name>/` roots referenced by `files`.
///
/// A path contributes a root if it starts with `crates/` and has at least one
/// more path component (the crate name). For example:
/// - `crates/reify-eval/src/lib.rs` → root `reify-eval`
/// - `crates/reify-compiler/src/compile.rs` → root `reify-compiler`
/// - `gui/src/main.rs` → no root (not under `crates/`)
/// - `Cargo.lock` → no root
///
/// Used by H2 to enforce the cross-crate gate (>=2 roots required).
fn crate_root_count(files: &[String]) -> usize {
    let roots: std::collections::HashSet<&str> = files
        .iter()
        .filter_map(|f| {
            let rest = f.strip_prefix("crates/")?;
            rest.split('/').next()
        })
        .collect();
    roots.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DeclSuppression, DoneProvenance, MockGitOps, MockJCodemunchOps};
    use std::path::PathBuf;

    /// Asserts `h2_vacuous_breadcrumb` returns `Some` (with task-id and the
    /// word "vacuous") for an empty symbols slice, and `None` once a symbol
    /// was actually examined. The third state — a non-empty slice in which
    /// nothing was examinable — is its own test below.
    #[test]
    fn h2_vacuous_breadcrumb_fires_when_empty_and_is_silent_once_a_symbol_is_examined() {
        // Empty slice → Some(msg) containing the task id and "vacuous".
        let result = h2_vacuous_breadcrumb(&[], "4144", "abc123^1", "abc123");
        let msg = result.expect("expected Some for empty symbols slice");
        assert!(
            msg.contains("4144"),
            "breadcrumb message must contain task_id '4144'; got: {msg}"
        );
        assert!(
            msg.contains("vacuous"),
            "breadcrumb message must contain 'vacuous'; got: {msg}"
        );

        // Non-empty slice → None.
        let sym = ChangedSymbol {
            name: "my_fn".to_string(),
            file: "crates/foo/src/lib.rs".to_string(),
            line: 42,
            // Located and clean: the non-empty case only needs a symbol that
            // exists, and a located one keeps the fixture off the unlocatable
            // path entirely.
            suppression: Some(DeclSuppression::default()),
        };
        let result = h2_vacuous_breadcrumb(&[sym], "4144", "abc123^1", "abc123");
        assert!(
            result.is_none(),
            "expected None once a declaration was examined; got: {result:?}"
        );
    }

    /// The third state, and the quiet one: symbols DID arrive, but not one
    /// declaration was locatable, so H2's first guard skipped every row. An
    /// `is_empty()`-only vacuity check cannot see this, and the jcodemunch
    /// grammar drift that produces it (a release that stops emitting `line`,
    /// as 1.108.54 did for `find_references`) stopped being loud the moment
    /// unlocatable symbols began being skipped instead of stranded.
    #[test]
    fn h2_vacuous_breadcrumb_fires_when_no_declaration_was_locatable() {
        let unlocatable = |name: &str| ChangedSymbol {
            name: name.to_string(),
            file: "crates/foo/src/lib.rs".to_string(),
            // The wire's "no line reported" sentinel — one of the three ways
            // a declaration goes unlocatable; `suppression: None` is what all
            // three leave behind, and what the guard reads.
            line: 0,
            suppression: None,
        };
        let symbols = vec![unlocatable("alpha"), unlocatable("beta")];

        let msg = h2_vacuous_breadcrumb(&symbols, "4144", "abc123^1", "abc123")
            .expect("an all-unlocatable sweep must produce a breadcrumb");
        assert!(
            msg.contains("4144") && msg.contains("vacuous"),
            "breadcrumb must carry the task id and name the sweep vacuous; got: {msg}"
        );
        assert!(
            msg.contains('2'),
            "breadcrumb must name how many symbols went unexamined; got: {msg}"
        );
        assert_eq!(
            msg.lines().count(),
            1,
            "breadcrumb must stay one line; got: {msg:?}"
        );

        // One examinable symbol is enough to make the sweep real.
        let mixed = vec![
            unlocatable("alpha"),
            ChangedSymbol {
                name: "beta".to_string(),
                file: "crates/foo/src/lib.rs".to_string(),
                line: 42,
                suppression: Some(DeclSuppression::default()),
            },
        ];
        assert_eq!(
            h2_vacuous_breadcrumb(&mixed, "4144", "abc123^1", "abc123"),
            None,
            "a sweep that examined even one declaration is not vacuous"
        );
    }

    /// Integration: `check_live_path_stranded` with `MockJCodemunchOps`
    /// (which returns `vec![]` by default for all `get_changed_symbols` calls)
    /// and >=2 distinct crate roots returns no findings.
    ///
    /// This pins the empty-symbols branch: once both the cross-crate gate
    /// (>=2 roots) and the commit gate pass, the vacuous path is reached and
    /// the function exits cleanly without producing spurious
    /// `Pattern::P5LivePathStranded` findings.  Capturing the stderr
    /// breadcrumb itself is not necessary — the absence of findings is the
    /// observable contract.
    #[test]
    fn h2_vacuous_path_returns_no_findings() {
        let git = MockGitOps::new();
        // Default MockJCodemunchOps: get_changed_symbols returns vec![] for
        // any (since_sha, until_sha) pair not explicitly seeded — mirrors
        // NoopJCodemunchOps behaviour.
        let jc = MockJCodemunchOps::new();

        let meta = TaskMetadata {
            task_id: "4144".to_string(),
            status: "done".to_string(),
            // Two distinct crates/<name>/ roots → cross-crate gate passes.
            files: vec![
                "crates/reify-eval/src/lib.rs".to_string(),
                "crates/reify-compiler/src/compile.rs".to_string(),
            ],
            done_provenance: Some(DoneProvenance {
                kind: Some("merged".to_string()),
                commit: Some("deadbeef".to_string()),
                note: None,
            }),
            title: "multi-crate vacuous H2 test task".to_string(),
            prd: None,
            consumer_ref: None,
            audit_foundation: None,
            done_at: None,
            dependencies: vec![],
            has_old_core_release: false,
            has_deferred_watch: false,
            trigger_met: false,
            do_not_complete: false,
            delivered_checks: vec![],
        };

        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc);

        let findings = check_live_path_stranded(&ctx, &meta);
        assert!(
            findings.is_empty(),
            "vacuous H2 sweep (empty get_changed_symbols, >=2 crate roots) \
             must yield no findings; got {findings:?}"
        );
    }

    /// A cross-crate task with a provenance commit: one H2 would query.
    fn cross_crate_meta(task_id: &str) -> TaskMetadata {
        TaskMetadata {
            task_id: task_id.to_string(),
            status: "done".to_string(),
            files: vec![
                "crates/reify-eval/src/lib.rs".to_string(),
                "crates/reify-compiler/src/compile.rs".to_string(),
            ],
            done_provenance: Some(DoneProvenance {
                kind: Some("merged".to_string()),
                commit: Some("deadbeef".to_string()),
                note: None,
            }),
            title: "cross-crate task".to_string(),
            prd: None,
            consumer_ref: None,
            audit_foundation: None,
            done_at: None,
            dependencies: vec![],
            has_old_core_release: false,
            has_deferred_watch: false,
            trigger_met: false,
            do_not_complete: false,
            delivered_checks: vec![],
        }
    }

    /// The inert-skip line counts exactly the audited tasks H2 would have
    /// queried, for the pre-done hook's one task as for a sweep, and is
    /// silent under a live seam or when no audited task is one H2 queries.
    #[test]
    fn h2_inert_skip_breadcrumb_counts_the_tasks_h2_would_have_queried() {
        let git = MockGitOps::new();
        let inert_jc = crate::NoopJCodemunchOps;
        let live_jc = MockJCodemunchOps::new();
        let context_over =
            |jcodemunch| AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, jcodemunch);
        let inert = context_over(&inert_jc);
        let live = context_over(&live_jc);
        let cross = cross_crate_meta("1");
        let single_crate = TaskMetadata {
            files: vec!["crates/reify-eval/src/lib.rs".to_string()],
            ..cross_crate_meta("2")
        };
        let no_commit = TaskMetadata {
            done_provenance: None,
            ..cross_crate_meta("3")
        };

        let msg = h2_inert_skip_breadcrumb(&inert, &[&cross])
            .expect("the pre-done hook's one cross-crate task is reported");
        assert!(
            msg.contains("skipped for 1 cross-crate task(s)") && msg.contains("not a clean result"),
            "got {msg:?}",
        );
        assert!(
            h2_inert_skip_breadcrumb(&inert, &[&cross, &single_crate, &no_commit, &cross])
                .expect("a sweep with cross-crate tasks is reported")
                .contains("skipped for 2 cross-crate task(s)"),
        );
        assert_eq!(
            h2_inert_skip_breadcrumb(&inert, &[&single_crate, &no_commit]),
            None
        );
        assert_eq!(h2_inert_skip_breadcrumb(&live, &[&cross]), None);
    }

    /// The run-level finding fires only when some swept task is one H2 would
    /// have queried: a cross-crate task with a provenance commit.
    #[test]
    fn run_unexamined_finding_fires_only_when_a_swept_task_reaches_h2() {
        let cross = cross_crate_meta("1");
        let single_crate = TaskMetadata {
            files: vec!["crates/reify-eval/src/lib.rs".to_string()],
            ..cross_crate_meta("2")
        };
        let no_commit = TaskMetadata {
            done_provenance: None,
            ..cross_crate_meta("3")
        };

        let finding = run_unexamined_finding([&single_crate, &cross], "seam unbound")
            .expect("a swept cross-crate task reaches H2");
        assert_eq!(
            finding.kind(),
            Kind::P5LivePathUnexamined(UnexaminedScope::Run)
        );
        assert!(finding.detail().contains("seam unbound"), "got {finding:?}");
        assert_eq!(
            run_unexamined_finding([&single_crate], "seam unbound"),
            None
        );
        assert_eq!(run_unexamined_finding([&no_commit], "seam unbound"), None);
        assert_eq!(run_unexamined_finding([], "seam unbound"), None);
    }
}
