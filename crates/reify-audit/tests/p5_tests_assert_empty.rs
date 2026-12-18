//! Integration tests for P5's H1 tests-assert-empty pass
//! (`src/p5_phantom_done/tests_assert_empty.rs`).
//!
//! The `mod p5 { mod tests }` wrapper keeps every test path
//! `p5::tests::<name>`, so `cargo test -p reify-audit p5::tests` selects the
//! tests of this binary and of every other binary that keeps the same
//! wrapper.

mod common;

mod p5 {

use crate::common::schema::{runs_db, seed_db, insert_task_completed_event};
use reify_audit::kind::Kind;
use reify_audit::{
    AuditContext, DoneProvenance, EvidenceRef, Finding, MockGitOps, MockJCodemunchOps, Pattern,
    Severity, Subject, TaskMetadata, p5_phantom_done,
};
use std::collections::HashMap;
use std::path::PathBuf;

mod tests {
    use super::*;

    // ── H1 test helper ───────────────────────────────────────────────────────
    //
    // Build the full single-file AuditContext fixture, run `p5_phantom_done::check`,
    // and return only the Pattern::P5TestsAssertEmpty findings.
    //
    // Use this for H1 tests that involve exactly one metadata.files path; the
    // commit sha is derived deterministically from task_id (lowercase + "_commit")
    // so callers don't have to manage separate identifiers.
    //
    // Multi-file or check_pre_done tests should build their own context because
    // they need richer fixture control (multiple paths, H2 JCodemunch stubs, …).
    fn run_h1_single_file(
        task_id: &str,
        path: &str,
        added_lines: Vec<(usize, String)>,
    ) -> Vec<Finding> {
        run_h1_single_file_with(task_id, path, added_lines, |_, _| {})
    }

    /// [`run_h1_single_file`], letting `seed` add answers to the mock; it is
    /// handed the derived commit sha.
    fn run_h1_single_file_with(
        task_id: &str,
        path: &str,
        added_lines: Vec<(usize, String)>,
        seed: impl FnOnce(&mut MockGitOps, &str),
    ) -> Vec<Finding> {
        let conn = seed_db();
        insert_task_completed_event(&conn, task_id);

        let commit = format!("{}_commit", task_id.to_lowercase());
        let mut git = MockGitOps::new();
        git.set_diff_changed_paths("main", &commit, vec![path.to_string()]);
        git.set_log_grep("main", task_id, vec![]);
        git.set_diff_added_lines_in_commit(&commit, path, added_lines);
        seed(&mut git, &commit);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            task_id.to_string(),
            TaskMetadata {
                task_id: task_id.to_string(),
                status: "done".to_string(),
                files: vec![path.to_string()],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some(commit),
                    note: None,
                }),
                title: format!("{} single-file test task", task_id),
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
            },
        );

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        p5_phantom_done::check(&ctx).0
            .into_iter()
            .filter(|f| f.pattern() == Pattern::P5TestsAssertEmpty)
            .collect()
    }
    // ── end H1 test helper ────────────────────────────────────────────────────

    /// The added lines of a placeholder test that arms all three H1 signals.
    fn firing_h1_lines() -> Vec<(usize, String)> {
        vec![
            (1, "fn placeholder_returns_empty_list() {".to_string()),
            (2, "    assert!(result.is_empty());".to_string()),
            (3, "}".to_string()),
        ]
    }

    /// The H1 prefilter is authoritative for "no candidate": when the task's
    /// one added-lines superset declares no fn that arms H1, the per-path
    /// walk is skipped. The per-path answer here WOULD fire, so a finding
    /// proves the walk ran anyway.
    #[test]
    fn h1_prefilter_without_an_armed_fn_skips_the_per_path_walk() {
        let findings = run_h1_single_file_with(
            "9355",
            "crates/x/tests/h1.rs",
            firing_h1_lines(),
            |git, commit| {
                git.set_added_lines_in_commit_superset(
                    commit,
                    Ok(vec![(1, "    let unrelated = 1;".to_string())]),
                );
            },
        );
        assert!(findings.is_empty(), "the prefilter found no candidate; got {findings:?}");
    }

    /// A failed superset query answers nothing, so the per-path walk decides.
    #[test]
    fn h1_prefilter_failure_falls_back_to_the_per_path_walk() {
        let findings = run_h1_single_file_with(
            "9356",
            "crates/x/tests/h1.rs",
            firing_h1_lines(),
            |git, commit| {
                git.set_added_lines_in_commit_superset(commit, Err("boom".to_string()));
            },
        );
        assert_eq!(findings.len(), 1, "the per-path walk must still run; got {findings:?}");
    }

    /// Unseeded, the mock's superset is the concatenation of its per-path
    /// answers, so a firing fn reaches the walk.
    #[test]
    fn h1_prefilter_with_an_armed_fn_runs_the_per_path_walk() {
        let findings = run_h1_single_file("9357", "crates/x/tests/h1.rs", firing_h1_lines());
        assert_eq!(findings.len(), 1, "an armed fn must reach the walk; got {findings:?}");
    }

    /// H1 integration test: a done task whose file-level corroboration is clean
    /// (diff covers metadata.files, task_completed event present) but whose added
    /// test lines contain a placeholder-named fn with a vacuous empty assertion.
    ///
    /// Replicates the task 1638/1904/2199 phantom-done pattern:
    /// the test fn `activate_expands_geometric_params_placeholder_to_empty_list`
    /// asserts `is_empty()` — both the placeholder marker in the fn name AND the
    /// empty-assertion signal are present → one P5TestsAssertEmpty Medium finding.
    ///
    /// RED until check_tests_assert_empty is implemented (step-4).
    #[test]
    fn h1_placeholder_empty_assertion_test_flags_phantom_done() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "H1T1");

        let mut git = MockGitOps::new();
        // File-level corroboration is clean: diff covers both files.
        git.set_diff_changed_paths(
            "main",
            "h1_commit",
            vec![
                "crates/reify-eval/src/expander.rs".to_string(),
                "crates/reify-eval/tests/expander_tests.rs".to_string(),
            ],
        );
        git.set_log_grep("main", "H1T1", vec![]);

        // Seed the added lines in the test file: a placeholder fn with is_empty().
        // The fn name contains "placeholder" (marker) and "empty_list" (vacuous hint);
        // the body asserts is_empty() — both gates triggered.
        git.set_diff_added_lines_in_commit(
            "h1_commit",
            "crates/reify-eval/tests/expander_tests.rs",
            vec![
                (10, "    #[test]".to_string()),
                (11, "    fn activate_expands_geometric_params_placeholder_to_empty_list() {".to_string()),
                (12, "        let result = activate_expands_geometric_params();".to_string()),
                (13, "        assert!(result.is_empty());".to_string()),
                (14, "    }".to_string()),
            ],
        );

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "H1T1".to_string(),
            TaskMetadata {
                task_id: "H1T1".to_string(),
                status: "done".to_string(),
                files: vec![
                    "crates/reify-eval/src/expander.rs".to_string(),
                    "crates/reify-eval/tests/expander_tests.rs".to_string(),
                ],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("h1_commit".to_string()),
                    note: None,
                }),
                title: "Activate geometric param expansion".to_string(),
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
            },
        );

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check(&ctx).0;
        let h1_findings: Vec<_> = findings
            .iter()
            .filter(|f| f.pattern() == Pattern::P5TestsAssertEmpty)
            .collect();
        assert_eq!(
            h1_findings.len(),
            1,
            "expected exactly one P5TestsAssertEmpty finding; got {:?}",
            findings
        );
        let f = h1_findings[0];
        assert_eq!(f.severity(), Severity::Medium, "H1 must fire at Medium; got {:?}", f.severity());
        assert_eq!(f.subject_key(), "H1T1");
        assert_eq!(f.kind(), Kind::P5TestsAssertEmpty);
        assert_eq!(f.subject(), &Subject::Task("H1T1".to_string()));
        // Evidence must cite the test file.
        let file_ev = f.evidence().iter().find_map(|e| match e {
            EvidenceRef::File { path } => Some(path.as_str()),
            _ => None,
        });
        assert!(
            file_ev.is_some_and(|p| p.contains("expander_tests.rs")),
            "evidence must cite the test file; got {:?}",
            f.evidence()
        );

        // check_pre_done must also return the H1 finding (D-1 parity).
        let pre_done = p5_phantom_done::check_pre_done(&ctx, "H1T1").0;
        let h1_pre: Vec<_> = pre_done
            .iter()
            .filter(|f| f.pattern() == Pattern::P5TestsAssertEmpty)
            .collect();
        assert_eq!(
            h1_pre.len(),
            1,
            "check_pre_done must also find P5TestsAssertEmpty; got {:?}",
            pre_done
        );
    }

    /// H1 FP guard (a): a done task whose added test fn has NO placeholder/empty/
    /// not_yet/stub marker in its name, but DOES assert an empty result.
    ///
    /// A test like `fn returns_no_warnings_for_valid_input()` that asserts
    /// `is_empty()` is a LEGITIMATE empty-result test — not a placeholder.
    /// The double-gate must suppress it: zero P5TestsAssertEmpty findings.
    ///
    /// RED against the naive step-4 impl (which fires on any empty assertion).
    #[test]
    fn h1_legit_empty_assertion_without_marker_not_flagged() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "H1FP1");

        let mut git = MockGitOps::new();
        git.set_diff_changed_paths(
            "main",
            "h1fp1_commit",
            vec![
                "crates/reify-lint/src/checker.rs".to_string(),
                "crates/reify-lint/tests/checker_tests.rs".to_string(),
            ],
        );
        git.set_log_grep("main", "H1FP1", vec![]);

        // Test fn name has NO placeholder/stub/empty/not_yet marker.
        // It legitimately tests that a valid input produces no warnings.
        git.set_diff_added_lines_in_commit(
            "h1fp1_commit",
            "crates/reify-lint/tests/checker_tests.rs",
            vec![
                (5, "    #[test]".to_string()),
                (6, "    fn returns_no_warnings_for_valid_input() {".to_string()),
                (7, "        let result = check_valid_input();".to_string()),
                (8, "        assert!(result.is_empty(), \"valid input should produce no warnings\");".to_string()),
                (9, "    }".to_string()),
            ],
        );

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "H1FP1".to_string(),
            TaskMetadata {
                task_id: "H1FP1".to_string(),
                status: "done".to_string(),
                files: vec![
                    "crates/reify-lint/src/checker.rs".to_string(),
                    "crates/reify-lint/tests/checker_tests.rs".to_string(),
                ],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("h1fp1_commit".to_string()),
                    note: None,
                }),
                title: "Add lint checker for valid input".to_string(),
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
            },
        );

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check(&ctx).0;
        let h1_findings: Vec<_> = findings
            .iter()
            .filter(|f| f.pattern() == Pattern::P5TestsAssertEmpty)
            .collect();
        assert!(
            h1_findings.is_empty(),
            "legit empty-assertion test without placeholder marker must NOT be flagged; \
             got {:?}",
            h1_findings
        );
    }

    /// H1 FP guard (b): a done task whose added test fn name DOES carry a
    /// placeholder marker (e.g. "stub") but whose added lines assert a
    /// NON-empty result.
    ///
    /// A test named `fn stub_returns_items()` that asserts `len() == 3` is not
    /// vacuous — the name has a marker but the assertion is real.
    /// The double-gate must suppress it: zero P5TestsAssertEmpty findings.
    ///
    /// RED against the naive step-4 impl (which doesn't check the fn name at all).
    /// This test is GREEN even on the naive impl because the naive impl
    /// checks for empty assertion patterns, and `len() == 3` doesn't match.
    /// Step-5 is designed to produce RED only for case (a) above.
    /// This test is included for completeness to lock in the double-gate contract.
    #[test]
    fn h1_marker_without_empty_assertion_not_flagged() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "H1FP2");

        let mut git = MockGitOps::new();
        git.set_diff_changed_paths(
            "main",
            "h1fp2_commit",
            vec![
                "crates/reify-eval/src/evaluator.rs".to_string(),
                "crates/reify-eval/tests/eval_tests.rs".to_string(),
            ],
        );
        git.set_log_grep("main", "H1FP2", vec![]);

        // Test fn name has "stub" marker but the assertion is non-empty (len == 3).
        git.set_diff_added_lines_in_commit(
            "h1fp2_commit",
            "crates/reify-eval/tests/eval_tests.rs",
            vec![
                (20, "    #[test]".to_string()),
                (21, "    fn stub_returns_items() {".to_string()),
                (22, "        let result = evaluate_stub();".to_string()),
                (23, "        assert_eq!(result.len(), 3, \"stub should return 3 items\");".to_string()),
                (24, "    }".to_string()),
            ],
        );

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "H1FP2".to_string(),
            TaskMetadata {
                task_id: "H1FP2".to_string(),
                status: "done".to_string(),
                files: vec![
                    "crates/reify-eval/src/evaluator.rs".to_string(),
                    "crates/reify-eval/tests/eval_tests.rs".to_string(),
                ],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("h1fp2_commit".to_string()),
                    note: None,
                }),
                title: "Evaluate stub items".to_string(),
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
            },
        );

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check(&ctx).0;
        let h1_findings: Vec<_> = findings
            .iter()
            .filter(|f| f.pattern() == Pattern::P5TestsAssertEmpty)
            .collect();
        assert!(
            h1_findings.is_empty(),
            "placeholder-named fn with non-empty assertion must NOT be flagged; \
             got {:?}",
            h1_findings
        );
    }

    /// H1 FP guard (negation): a placeholder-named fn that asserts
    /// `assert!(!result.is_empty())` (negated — asserting NON-empty) must NOT
    /// be flagged.
    ///
    /// The `.is_empty()` pattern in gate (b) fires only when NOT immediately
    /// preceded by `!`. A test like `fn placeholder_checks_non_empty_result()`
    /// that asserts `!result.is_empty()` is a real correctness check, not a
    /// vacuous placeholder — the double-gate must suppress it.
    ///
    /// Locks the negation-guard added in the amendment pass (task 4140 review
    /// suggestion 1).
    #[test]
    fn h1_negated_is_empty_not_flagged() {
        // fn name has "placeholder" marker BUT asserts !is_empty() (non-empty).
        let findings = run_h1_single_file(
            "H1NEG1",
            "crates/reify-eval/tests/neg_tests.rs",
            vec![
                (1, "    #[test]".to_string()),
                (2, "    fn placeholder_checks_non_empty_result() {".to_string()),
                (3, "        let result = compute();".to_string()),
                (4, "        assert!(!result.is_empty(), \"result must not be empty\");".to_string()),
                (5, "    }".to_string()),
            ],
        );
        assert!(
            findings.is_empty(),
            "placeholder-named fn asserting !is_empty() (non-empty) must NOT be flagged; \
             got {:?}",
            findings
        );
    }

    /// H1 FP guard (empty-as-domain-noun): a test fn whose name contains 'empty'
    /// as a descriptive noun (e.g. `handles_empty_input_returns_no_warnings`) but
    /// that legitimately asserts `is_empty()` must NOT be flagged.
    ///
    /// 'empty' was formerly in PLACEHOLDER_MARKERS, which caused false positives
    /// for names like `handles_empty_input`, `returns_error_on_empty_list`, and
    /// `empty_collection_is_valid`. This test locks the non-flagging after
    /// dropping 'empty' from the marker set (task 4140 review suggestion 2).
    #[test]
    fn h1_empty_in_name_legitimate_assertion_not_flagged() {
        // fn name contains 'empty' as a domain noun — no stronger placeholder marker.
        // The fn legitimately asserts is_empty() for a valid empty-input case.
        let findings = run_h1_single_file(
            "H1EMPTY",
            "crates/reify-lint/tests/empty_tests.rs",
            vec![
                (1, "    #[test]".to_string()),
                (2, "    fn handles_empty_input_returns_no_warnings() {".to_string()),
                (3, "        let result = lint_empty_input();".to_string()),
                (4, "        assert!(result.is_empty(), \"empty input should produce no warnings\");".to_string()),
                (5, "    }".to_string()),
            ],
        );
        assert!(
            findings.is_empty(),
            "fn with 'empty' as a domain noun (not a placeholder marker) must NOT be flagged; \
             got {:?}",
            findings
        );
    }

    /// H1 FP guard — domain-noun "placeholder" in a test fn name that is a
    /// LEGITIMATE product-module sentinel test, NOT a placeholder test.
    ///
    /// Real corpus name: `tessellate_sentinel_placeholder_continues_independent_ops`
    /// (crates/reify-eval/tests/harness_geometry/geometry_error_handling.rs). The word
    /// "placeholder" here describes a sentinel value / code-path placeholder in
    /// the *geometry kernel*, not a not-yet-implemented test. The fn body
    /// legitimately asserts `is_empty()` because the sentinel path produces an
    /// empty geometry list.
    ///
    /// RED against the current two-gate (name-marker AND body-empty-assertion):
    /// fn_name.contains("placeholder") is true, and the body has is_empty() —
    /// so the two-gate fires, producing a false positive. After the three-signal
    /// gate (name-marker AND name-empty-intent AND body-empty-assertion) the
    /// name lacks any empty-intent token ("empty", "none", "nil", "zero",
    /// "vacuous", "nothing", "no_") and is correctly suppressed.
    #[test]
    fn h1_domain_noun_placeholder_in_sentinel_not_flagged() {
        // Real corpus fn name: contains "placeholder" as a domain noun (sentinel
        // geometry value), NOT as a marker for "not yet implemented". The body
        // legitimately asserts that the sentinel path produces an empty geometry list.
        let findings = run_h1_single_file(
            "H1DN1",
            "crates/reify-eval/tests/harness_geometry/geometry_error_handling.rs",
            vec![
                (1, "    #[test]".to_string()),
                (2, "    fn tessellate_sentinel_placeholder_continues_independent_ops() {".to_string()),
                (3, "        let result = tessellate_with_sentinel_placeholder();".to_string()),
                (4, "        assert!(result.is_empty(), \"sentinel placeholder path yields no geometry\");".to_string()),
                (5, "    }".to_string()),
            ],
        );
        assert!(
            findings.is_empty(),
            "domain-noun 'placeholder' (sentinel geometry fn) must NOT be flagged as \
             phantom-done; got {:?}",
            findings
        );
    }

    /// H1 FP guard — domain-noun "stub" in a test fn name that tests a
    /// LEGITIMATE stub-kernel module, NOT a placeholder test.
    ///
    /// Real corpus pattern: `stub_kernel_export_returns_error`
    /// (crates/reify-kernel-occt/src/stubs.rs). The word "stub" names the
    /// product module (a kernel stub / shim layer), not a not-yet-implemented
    /// test body. The fn body asserts an error code via assert_eq!(result, 0)
    /// (a zero error code meaning success — legitimate empty/zero assertion).
    ///
    /// RED against the current two-gate: fn_name.contains("stub") is true, and
    /// "assert_eq!(result, 0)" is in EMPTY_ASSERTION_PATTERNS — so the two-gate
    /// fires, a false positive. After the three-signal gate the name lacks any
    /// empty-intent token and is correctly suppressed.
    #[test]
    fn h1_domain_noun_stub_kernel_not_flagged() {
        // Real corpus pattern: "stub" is the product module name (kernel stub/shim),
        // not a marker for an unimplemented test. assert_eq!(result, 0) is a
        // legitimate zero-error-code assertion. Use the bare form (no message arg)
        // so the EMPTY_ASSERTION_PATTERNS substring "assert_eq!(result, 0)" matches.
        let findings = run_h1_single_file(
            "H1DN2",
            "crates/reify-kernel-occt/tests/stub_tests.rs",
            vec![
                (1, "    #[test]".to_string()),
                (2, "    fn stub_kernel_export_returns_error() {".to_string()),
                (3, "        let result = stub_kernel_export();".to_string()),
                (4, "        assert_eq!(result, 0);".to_string()),
                (5, "    }".to_string()),
            ],
        );
        assert!(
            findings.is_empty(),
            "domain-noun 'stub' (stub-kernel module fn) must NOT be flagged as \
             phantom-done; got {:?}",
            findings
        );
    }
}

} // mod p5
