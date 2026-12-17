//! Integration tests for P5's H2 live-path-stranded pass
//! (`src/p5_phantom_done/live_path.rs`).
//!
//! The `mod p5 { mod tests }` wrapper keeps every test path
//! `p5::tests::<name>`, so `cargo test -p reify-audit p5::tests` selects the
//! tests of this binary and of every other binary that keeps the same
//! wrapper.

mod common;

mod p5 {

use crate::common::schema::{runs_db, seed_db, insert_task_completed_event};
use reify_audit::kind::{Kind, UnexaminedScope};
use reify_audit::{
    AuditContext, ChangedSymbol, DeclSuppression, DoneProvenance, EvidenceRef, MockGitOps,
    MockJCodemunchOps, Pattern, Severity, Subject, TaskMetadata, p5_phantom_done,
};
use std::collections::HashMap;
use std::path::PathBuf;

mod tests {
    use super::*;

    /// A seam that declares itself inert and panics on any query, so a test
    /// using it proves H2 asked nothing.
    struct InertJc;

    impl reify_audit::JCodemunchOps for InertJc {
        fn is_inert(&self) -> bool {
            true
        }
        fn get_changed_symbols(
            &self,
            _since_sha: &str,
            _until_sha: &str,
        ) -> Result<Vec<ChangedSymbol>, reify_audit::JCodemunchCallFailed> {
            panic!("an inert seam was asked get_changed_symbols")
        }
        fn find_references(
            &self,
            _symbol: &ChangedSymbol,
        ) -> Result<Vec<reify_audit::SymbolReference>, reify_audit::JCodemunchCallFailed> {
            panic!("an inert seam was asked find_references")
        }
        fn get_dead_code(
            &self,
            _min_confidence: f64,
        ) -> Result<Vec<reify_audit::DeadSymbol>, reify_audit::JCodemunchCallFailed> {
            panic!("an inert seam was asked get_dead_code")
        }
        fn get_untested_symbols(
            &self,
            _min_confidence: f64,
        ) -> Result<Vec<reify_audit::UntestedSymbol>, reify_audit::JCodemunchCallFailed> {
            panic!("an inert seam was asked get_untested_symbols")
        }
    }

    /// H2 skips an inert seam outright, in the sweep and at pre-done: a
    /// cross-crate done task H2 would otherwise query completes with no query
    /// made and no live-path finding of either kind.
    #[test]
    fn h2_never_queries_an_inert_seam() {
        use reify_audit::JCodemunchOps;

        let files = vec![
            "crates/reify-eval/src/lib.rs".to_string(),
            "crates/reify-compiler/src/compile.rs".to_string(),
        ];
        let conn = seed_db();
        insert_task_completed_event(&conn, "9355");
        let mut git = MockGitOps::new();
        git.set_is_ancestor("c1", "main", true);
        git.set_changed_paths_in_commit("c1", files.clone());
        git.set_log_grep("main", "9355", vec![]);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "9355".to_string(),
            TaskMetadata {
                task_id: "9355".to_string(),
                status: "done".to_string(),
                files,
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("c1".to_string()),
                    note: None,
                }),
                title: "cross-crate task under an inert seam".to_string(),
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
        let jc = InertJc;
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        for (caller, findings) in [
            ("check", p5_phantom_done::check(&ctx).0),
            ("check_pre_done", p5_phantom_done::check_pre_done(&ctx, "9355").0),
        ] {
            assert!(
                !findings.iter().any(|f| matches!(
                    f.pattern(),
                    Pattern::P5LivePathStranded | Pattern::P5LivePathUnexamined
                )),
                "{caller} must emit no live-path finding under an inert seam; got {findings:?}",
            );
        }

        assert!(reify_audit::NoopJCodemunchOps.is_inert());
        assert!(!MockJCodemunchOps::new().is_inert());
    }

    /// H2 integration test: a done task whose file-level corroboration is clean
    /// and whose metadata.files span >=2 distinct crates/<name>/ roots. A
    /// changed capability symbol has no non-test workspace caller (stranded by
    /// a live-path relocation). Expects exactly one P5LivePathStranded Medium finding.
    ///
    /// Replicates the cross-crate relocation pattern from task 1638/1904/2199:
    /// compile_purpose moved from reify-compiler to reify-eval, leaving the old
    /// symbol unreachable on the live path.
    ///
    /// RED until check_live_path_stranded is implemented (step-8).
    #[test]
    fn h2_cross_crate_stranded_symbol_flags_phantom_done() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "H2T1");

        let mut git = MockGitOps::new();
        // File-level corroboration is clean: diff covers all metadata.files.
        git.set_diff_changed_paths(
            "main",
            "h2_commit",
            vec![
                "crates/reify-compiler/src/compile.rs".to_string(),
                "crates/reify-eval/src/lib.rs".to_string(),
            ],
        );
        git.set_log_grep("main", "H2T1", vec![]);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "H2T1".to_string(),
            TaskMetadata {
                task_id: "H2T1".to_string(),
                status: "done".to_string(),
                // Two distinct crates/<name>/ roots: reify-compiler + reify-eval.
                files: vec![
                    "crates/reify-compiler/src/compile.rs".to_string(),
                    "crates/reify-eval/src/lib.rs".to_string(),
                ],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("h2_commit".to_string()),
                    note: None,
                }),
                title: "Relocate compile_purpose to reify-eval".to_string(),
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

        // The changed symbol is in crates/reify-eval/src/lib.rs with no callers.
        let mut jc = MockJCodemunchOps::new();
        jc.set_changed_symbols(
            "h2_commit^1",
            "h2_commit",
            vec![reify_audit::ChangedSymbol {
                name: "compile_purpose".to_string(),
                file: "crates/reify-eval/src/lib.rs".to_string(),
                line: 42,
                suppression: Some(reify_audit::DeclSuppression::default()),
            }],
        );
        // No callers returned → stranded.
        // (set_find_references not called → defaults to empty vec)

        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check(&ctx).0;
        let h2_findings: Vec<_> = findings
            .iter()
            .filter(|f| f.pattern() == Pattern::P5LivePathStranded)
            .collect();
        assert_eq!(
            h2_findings.len(),
            1,
            "expected exactly one P5LivePathStranded finding; got {:?}",
            findings
        );
        let f = h2_findings[0];
        assert_eq!(f.severity(), Severity::Medium, "H2 must fire at Medium; got {:?}", f.severity());
        assert_eq!(f.subject_key(), "H2T1");
        assert_eq!(f.kind(), Kind::P5LivePathStranded);
        assert_eq!(f.subject(), &Subject::Task("H2T1".to_string()));
        // Evidence must cite the symbol's file.
        let file_ev = f.evidence().iter().find_map(|e| match e {
            EvidenceRef::File { path } => Some(path.as_str()),
            _ => None,
        });
        assert!(
            file_ev.is_some_and(|p| p.contains("reify-eval")),
            "evidence must cite the symbol's file in reify-eval; got {:?}",
            f.evidence()
        );

        // check_pre_done must also return the H2 finding (D-1 parity).
        let pre_done = p5_phantom_done::check_pre_done(&ctx, "H2T1").0;
        let h2_pre: Vec<_> = pre_done
            .iter()
            .filter(|f| f.pattern() == Pattern::P5LivePathStranded)
            .collect();
        assert_eq!(
            h2_pre.len(),
            1,
            "check_pre_done must also find P5LivePathStranded; got {:?}",
            pre_done
        );
    }

    /// H2 FP guard (a): a cross-crate done task with a changed symbol that HAS
    /// a non-test workspace caller → not stranded → zero P5LivePathStranded findings.
    ///
    /// RED against naive step-8 impl if it doesn't check for non-test callers
    /// (but step-8 does check, so this is GREEN already — included to lock the contract).
    #[test]
    fn h2_live_non_test_caller_not_flagged() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "H2FP1");

        let mut git = MockGitOps::new();
        git.set_diff_changed_paths(
            "main",
            "h2fp1_commit",
            vec![
                "crates/reify-compiler/src/compile.rs".to_string(),
                "crates/reify-eval/src/lib.rs".to_string(),
            ],
        );
        git.set_log_grep("main", "H2FP1", vec![]);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "H2FP1".to_string(),
            TaskMetadata {
                task_id: "H2FP1".to_string(),
                status: "done".to_string(),
                files: vec![
                    "crates/reify-compiler/src/compile.rs".to_string(),
                    "crates/reify-eval/src/lib.rs".to_string(),
                ],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("h2fp1_commit".to_string()),
                    note: None,
                }),
                title: "Cross-crate with live caller".to_string(),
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

        let mut jc = MockJCodemunchOps::new();
        jc.set_changed_symbols(
            "h2fp1_commit^1",
            "h2fp1_commit",
            vec![reify_audit::ChangedSymbol {
                name: "compile_purpose".to_string(),
                file: "crates/reify-eval/src/lib.rs".to_string(),
                line: 42,
                suppression: Some(reify_audit::DeclSuppression::default()),
            }],
        );
        // There IS a non-test caller → symbol is not stranded.
        jc.set_find_references(
            "crates/reify-eval/src/lib.rs",
            "compile_purpose",
            vec![reify_audit::SymbolReference {
                file: "crates/reify-gui/src/main.rs".to_string(),
                line: 77,
            }],
        );

        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check(&ctx).0;
        let h2_findings: Vec<_> = findings
            .iter()
            .filter(|f| f.pattern() == Pattern::P5LivePathStranded)
            .collect();
        assert!(
            h2_findings.is_empty(),
            "symbol with a live non-test caller must NOT be flagged; got {:?}",
            h2_findings
        );
    }

    /// H2 FP guard (b): a done task whose changed symbol has no caller but whose
    /// metadata.files stay within ONE crate root → not cross-crate → zero
    /// P5LivePathStranded findings. Single-crate orphans are P1's domain.
    ///
    /// RED against naive step-8 impl (which doesn't check the cross-crate gate).
    #[test]
    fn h2_single_crate_not_flagged() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "H2FP2");

        let mut git = MockGitOps::new();
        git.set_diff_changed_paths(
            "main",
            "h2fp2_commit",
            vec![
                "crates/reify-eval/src/lib.rs".to_string(),
                "crates/reify-eval/src/expander.rs".to_string(),
            ],
        );
        git.set_log_grep("main", "H2FP2", vec![]);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "H2FP2".to_string(),
            TaskMetadata {
                task_id: "H2FP2".to_string(),
                status: "done".to_string(),
                // Both files are under crates/reify-eval/ → single crate root.
                files: vec![
                    "crates/reify-eval/src/lib.rs".to_string(),
                    "crates/reify-eval/src/expander.rs".to_string(),
                ],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("h2fp2_commit".to_string()),
                    note: None,
                }),
                title: "Single-crate refactor".to_string(),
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

        let mut jc = MockJCodemunchOps::new();
        // Symbol in the single crate, no callers → would be flagged by naive impl.
        jc.set_changed_symbols(
            "h2fp2_commit^1",
            "h2fp2_commit",
            vec![reify_audit::ChangedSymbol {
                name: "expand_purpose".to_string(),
                file: "crates/reify-eval/src/expander.rs".to_string(),
                line: 15,
                suppression: Some(reify_audit::DeclSuppression::default()),
            }],
        );
        // No callers set → empty.

        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check(&ctx).0;
        let h2_findings: Vec<_> = findings
            .iter()
            .filter(|f| f.pattern() == Pattern::P5LivePathStranded)
            .collect();
        assert!(
            h2_findings.is_empty(),
            "single-crate task must NOT be flagged by H2; got {:?}",
            h2_findings
        );
    }

    /// H2 FP guard (c): a cross-crate done task with a changed symbol that carries
    /// a suppression marker (has_allow_dead_code) → zero P5LivePathStranded findings.
    ///
    /// RED against naive step-8 impl (which doesn't apply suppression guards).
    #[test]
    fn h2_suppressed_symbol_not_flagged() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "H2FP3");

        let mut git = MockGitOps::new();
        git.set_diff_changed_paths(
            "main",
            "h2fp3_commit",
            vec![
                "crates/reify-compiler/src/compile.rs".to_string(),
                "crates/reify-eval/src/lib.rs".to_string(),
            ],
        );
        git.set_log_grep("main", "H2FP3", vec![]);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "H2FP3".to_string(),
            TaskMetadata {
                task_id: "H2FP3".to_string(),
                status: "done".to_string(),
                files: vec![
                    "crates/reify-compiler/src/compile.rs".to_string(),
                    "crates/reify-eval/src/lib.rs".to_string(),
                ],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("h2fp3_commit".to_string()),
                    note: None,
                }),
                title: "Cross-crate with suppressed symbol".to_string(),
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

        let mut jc = MockJCodemunchOps::new();
        // Symbol carries #[allow(dead_code)] → intentional orphan, must be suppressed.
        jc.set_changed_symbols(
            "h2fp3_commit^1",
            "h2fp3_commit",
            vec![reify_audit::ChangedSymbol {
                name: "internal_helper".to_string(),
                file: "crates/reify-eval/src/lib.rs".to_string(),
                line: 100,
                suppression: Some(reify_audit::DeclSuppression {
                    has_allow_dead_code: true,  // opt-out
                    ..Default::default()
                }),
            }],
        );
        // No callers.

        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check(&ctx).0;
        let h2_findings: Vec<_> = findings
            .iter()
            .filter(|f| f.pattern() == Pattern::P5LivePathStranded)
            .collect();
        assert!(
            h2_findings.is_empty(),
            "#[allow(dead_code)] symbol must NOT be flagged by H2; got {:?}",
            h2_findings
        );
    }

    /// H2 FP guard (d): a symbol whose declaration was never LOCATED carries no
    /// opt-out judgement at all, so H2 must skip it rather than strand it.
    ///
    /// The sibling above pins the case where enrichment READ the declaration
    /// and found an opt-out. This is the case where enrichment read nothing —
    /// `opts_out()` is vacuously false, so `is_symbol_suppressed` answers
    /// "no opt-out" and H2 strands a symbol whose author may well have written
    /// `#[allow(dead_code)]`. Same defect as P1's, through the same three
    /// suppression facts.
    ///
    /// Two symbols, asserted as a partition of the pattern-filtered set: the
    /// located sibling must still be stranded, so the guard is shown to be
    /// narrow rather than blanket.
    #[test]
    fn h2_skips_a_symbol_whose_declaration_was_never_located() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "H2FP4");

        let mut git = MockGitOps::new();
        git.set_diff_changed_paths(
            "main",
            "h2fp4_commit",
            vec![
                "crates/reify-compiler/src/compile.rs".to_string(),
                "crates/reify-eval/src/lib.rs".to_string(),
            ],
        );
        git.set_log_grep("main", "H2FP4", vec![]);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "H2FP4".to_string(),
            TaskMetadata {
                task_id: "H2FP4".to_string(),
                status: "done".to_string(),
                // Two distinct crates/<name>/ roots satisfy the cross-crate gate.
                files: vec![
                    "crates/reify-compiler/src/compile.rs".to_string(),
                    "crates/reify-eval/src/lib.rs".to_string(),
                ],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("h2fp4_commit".to_string()),
                    note: None,
                }),
                title: "Cross-crate with an unlocatable declaration".to_string(),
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

        let mut jc = MockJCodemunchOps::new();
        jc.set_changed_symbols(
            "h2fp4_commit^1",
            "h2fp4_commit",
            vec![
                ChangedSymbol {
                    name: "unlocatable_helper".to_string(),
                    file: "crates/reify-eval/src/lib.rs".to_string(),
                    line: 100,
                    // The declaration was never located — suppression UNKNOWN.
                    suppression: None,
                },
                ChangedSymbol {
                    name: "located_helper".to_string(),
                    file: "crates/reify-compiler/src/compile.rs".to_string(),
                    line: 20,
                    // Located and genuinely carrying no opt-out.
                    suppression: Some(DeclSuppression::default()),
                },
            ],
        );
        // No callers for either — nothing is rescued by find_references.

        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check(&ctx).0;
        let h2_findings: Vec<_> = findings
            .iter()
            .filter(|f| f.pattern() == Pattern::P5LivePathStranded)
            .collect();
        assert_eq!(
            h2_findings.len(),
            1,
            "the located symbol must still be stranded and the unlocatable one \
             must not; got {h2_findings:?}",
        );
        assert!(
            h2_findings[0].summary().contains("located_helper"),
            "the surviving finding must be the LOCATED symbol's; got summary: {:?}",
            h2_findings[0].summary()
        );
        assert!(
            !h2_findings
                .iter()
                .any(|f| f.summary().contains("unlocatable_helper")),
            "a symbol whose declaration was never located must not be stranded \
             — nothing read its opt-outs; got {h2_findings:?}",
        );
    }

    /// A sweep that reaches H2 with no usable jcodemunch session examined no
    /// task, so its one unexamined finding is about the whole run: no task
    /// id, no path.
    #[test]
    fn h2_run_level_unexamined_finding_is_about_no_task_and_no_path() {
        let git = MockGitOps::new();
        let jc = MockJCodemunchOps::new();
        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "H2RUN".to_string(),
            TaskMetadata {
                task_id: "H2RUN".to_string(),
                status: "done".to_string(),
                files: vec![
                    "crates/reify-compiler/src/compile.rs".to_string(),
                    "crates/reify-eval/src/lib.rs".to_string(),
                ],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("h2run_commit".to_string()),
                    note: None,
                }),
                title: "Cross-crate task H2 would query".to_string(),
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
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_tasks(task_metadata);

        let f = p5_phantom_done::live_path_run_unexamined(&ctx, "E_JC_INDEX_STALE")
            .expect("a sweep reaching a cross-crate done task records H2 unexamined");
        assert_eq!(f.pattern(), Pattern::P5LivePathUnexamined);
        assert_eq!(f.severity(), Severity::Low);
        assert_eq!(f.subject_key(), "", "got {f:?}");
        assert_eq!(f.evidence(), [], "the run cites nothing");
        assert_eq!(f.kind(), Kind::P5LivePathUnexamined(UnexaminedScope::Run));
        assert_eq!(f.subject(), &Subject::Run);
    }

    /// H2's failed query: a cross-crate done task whose `get_changed_symbols`
    /// query FAILS was not examined, so its zero `P5LivePathStranded`
    /// findings must not read as clean. It yields exactly one Low
    /// `P5LivePathUnexamined` naming the range and the failure, the same
    /// contract P1 keeps with `P1TaskUnexamined`.
    #[test]
    fn h2_failed_changed_symbols_reports_the_task_unexamined() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "H2FP5");

        let mut git = MockGitOps::new();
        git.set_diff_changed_paths(
            "main",
            "h2fp5_commit",
            vec![
                "crates/reify-compiler/src/compile.rs".to_string(),
                "crates/reify-eval/src/lib.rs".to_string(),
            ],
        );
        git.set_log_grep("main", "H2FP5", vec![]);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "H2FP5".to_string(),
            TaskMetadata {
                task_id: "H2FP5".to_string(),
                status: "done".to_string(),
                // Two distinct crates/<name>/ roots satisfy the cross-crate gate.
                files: vec![
                    "crates/reify-compiler/src/compile.rs".to_string(),
                    "crates/reify-eval/src/lib.rs".to_string(),
                ],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("h2fp5_commit".to_string()),
                    note: None,
                }),
                title: "Cross-crate whose changed-symbols query fails".to_string(),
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

        let mut jc = MockJCodemunchOps::new();
        jc.fail_changed_symbols(
            "h2fp5_commit^1",
            "h2fp5_commit",
            "read body: timed out reading response",
        );

        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check(&ctx).0;
        assert!(
            !findings
                .iter()
                .any(|f| f.pattern() == Pattern::P5LivePathStranded),
            "a failed query examined no symbol, so nothing can be stranded; \
             got {findings:?}",
        );
        let unexamined: Vec<_> = findings
            .iter()
            .filter(|f| f.pattern() == Pattern::P5LivePathUnexamined)
            .collect();
        assert_eq!(
            unexamined.len(),
            1,
            "the failed query must yield exactly one P5LivePathUnexamined; \
             got {findings:?}",
        );
        let f = unexamined[0];
        assert_eq!(f.severity(), Severity::Low, "Low keeps the exit code neutral");
        assert_eq!(f.subject_key(), "H2FP5");
        assert_eq!(f.kind(), Kind::P5LivePathUnexamined(UnexaminedScope::Task));
        assert_eq!(f.subject(), &Subject::Task("H2FP5".to_string()));
        assert!(
            f.summary().contains("h2fp5_commit^1..h2fp5_commit"),
            "the summary must name the range that went unexamined; got {:?}",
            f.summary()
        );
        assert!(
            f.summary().contains("timed out reading response"),
            "the summary must carry the failure detail; got {:?}",
            f.summary()
        );
    }

    /// H2's failed lookup: a `find_references` call that FAILS is not an
    /// answer of "no caller", so the symbol is SKIPPED rather than stranded.
    /// The task's other symbol is still examined (`beta` is stranded), and the
    /// skip surfaces as the task's one Low `P5LivePathUnexamined`, naming the
    /// skipped symbol and citing its declaration — P1's contract for the same
    /// failure.
    #[test]
    fn h2_failed_find_references_skips_the_symbol_and_reports_the_task_unexamined() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "H2FP6");

        let mut git = MockGitOps::new();
        git.set_diff_changed_paths(
            "main",
            "h2fp6_commit",
            vec![
                "crates/reify-compiler/src/compile.rs".to_string(),
                "crates/reify-eval/src/lib.rs".to_string(),
            ],
        );
        git.set_log_grep("main", "H2FP6", vec![]);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "H2FP6".to_string(),
            TaskMetadata {
                task_id: "H2FP6".to_string(),
                status: "done".to_string(),
                // Two distinct crates/<name>/ roots satisfy the cross-crate gate.
                files: vec![
                    "crates/reify-compiler/src/compile.rs".to_string(),
                    "crates/reify-eval/src/lib.rs".to_string(),
                ],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("h2fp6_commit".to_string()),
                    note: None,
                }),
                title: "Cross-crate whose first reference lookup fails".to_string(),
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

        let mut jc = MockJCodemunchOps::new();
        jc.set_changed_symbols(
            "h2fp6_commit^1",
            "h2fp6_commit",
            vec![
                ChangedSymbol {
                    name: "alpha".to_string(),
                    file: "crates/reify-eval/src/lib.rs".to_string(),
                    line: 100,
                    suppression: Some(DeclSuppression::default()),
                },
                ChangedSymbol {
                    name: "beta".to_string(),
                    file: "crates/reify-compiler/src/compile.rs".to_string(),
                    line: 20,
                    suppression: Some(DeclSuppression::default()),
                },
            ],
        );
        jc.fail_find_references(
            "crates/reify-eval/src/lib.rs",
            "alpha",
            "read body: timed out reading response",
        );
        jc.set_find_references("crates/reify-compiler/src/compile.rs", "beta", vec![]);

        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check(&ctx).0;
        let stranded: Vec<_> = findings
            .iter()
            .filter(|f| f.pattern() == Pattern::P5LivePathStranded)
            .collect();
        assert_eq!(
            stranded.len(),
            1,
            "only the symbol whose lookup ANSWERED can be stranded; \
             got {findings:?}",
        );
        assert!(
            stranded[0].summary().contains("`beta`") && !stranded[0].summary().contains("`alpha`"),
            "the stranded finding must be `beta`'s alone; got {:?}",
            stranded[0].summary()
        );

        let unexamined: Vec<_> = findings
            .iter()
            .filter(|f| f.pattern() == Pattern::P5LivePathUnexamined)
            .collect();
        assert_eq!(
            unexamined.len(),
            1,
            "the skipped symbol must surface as exactly one \
             P5LivePathUnexamined; got {findings:?}",
        );
        let f = unexamined[0];
        assert_eq!(f.severity(), Severity::Low, "Low keeps the exit code neutral");
        assert_eq!(f.subject_key(), "H2FP6");
        for needle in [
            "`alpha`",
            "h2fp6_commit^1..h2fp6_commit",
            "timed out reading response",
        ] {
            assert!(
                f.summary().contains(needle),
                "the summary must carry {needle:?} (the skipped symbol, the \
                 range and the failure); got {:?}",
                f.summary()
            );
        }
        assert_eq!(
            f.evidence(),
            vec![EvidenceRef::FileLine {
                path: "crates/reify-eval/src/lib.rs".to_string(),
                line: 100,
                symbol: Some("alpha".to_string()),
            }],
            "the evidence must cite the skipped symbol's declaration"
        );
    }
}

} // mod p5
