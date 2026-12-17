//! Integration tests for the P5 phantom-done detector.
//!
//! User-observable signal (per task description and
//! `docs/architecture-audit/f-infra-design.md` §10):
//!   `cargo test -p reify-audit p5::tests`
//!
//! Cargo's test filter matches a path-substring against test paths
//! *within* the integration-test binary (the binary's own filename is not
//! part of those paths). To make the substring `p5::tests` resolve, the
//! file body is wrapped in `mod p5 { mod tests { ... } }` so each test's
//! path becomes `p5::tests::<name>`.
//!
//! All tests use in-memory rusqlite + MockGitOps so they remain hermetic
//! (no real git repo, no real runs.db file).

mod common;

mod p5 {

use crate::common::schema::{runs_db, seed_db, insert_task_completed_event};
use crate::common::p5_fixtures::{
    MERGED_NO_EVENT, corpus, landed_merged, runs_db_failing_every_query, swept_meta,
};
use reify_audit::kind::{Kind, PdiagKind, PtodoKind, UnexaminedScope};
use reify_audit::task_rows::{DbUse, Degradation, RunsDb, runs_db_degraded};
use reify_audit::{
    AuditContext, DoneProvenance, EvidenceRef, Finding, GitCommit, GitMethod, MockGitOps,
    MockJCodemunchOps, Pattern, Severity, Subject, TaskMetadata, p5_phantom_done,
};
use std::collections::HashMap;
use std::path::PathBuf;

mod tests {
    use super::*;

    #[test]
    fn happy_path_returns_no_findings() {
        // Seed runs.db with a clean done task: a `task_completed` event exists
        // and metadata.files is corroborated by the claimed merge commit.
        let conn = seed_db();
        insert_task_completed_event(&conn, "1000");

        // MockGitOps reports the claimed commit's diff covers metadata.files
        // and nothing is gitignored.
        let mut git = MockGitOps::new();
        git.set_diff_changed_paths(
            "main",
            "abc123",
            vec!["crates/x/foo.rs".to_string()],
        );
        git.set_log_grep("main", "1000", vec![]);
        // (gitignored: default false for any path not explicitly set)

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "1000".to_string(),
            TaskMetadata {
                task_id: "1000".to_string(),
                status: "done".to_string(),
                files: vec!["crates/x/foo.rs".to_string()],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("abc123".to_string()),
                    note: None,
                }),
                title: "Wire foo into bar".to_string(),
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
        assert!(
            findings.is_empty(),
            "expected no findings on clean happy-path; got {:?}",
            findings
        );
    }

    /// Pin the public-API surface of every detector type by destructuring
    /// or exhaustively matching each variant. Renaming a field, adding a
    /// variant without an arm, or changing a tuple's arity will fail this
    /// test at compile time — which is exactly what we want from downstream
    /// crates (T-4 CLI, eventual D-1 hook) that depend on a stable shape.
    ///
    /// Unlike a `let _ = Pattern::Variant` sanity-touch, the exhaustive
    /// `match` here forces a test update on enum extensions and the struct
    /// destructure forces one on field additions/renames.
    #[test]
    fn api_surface_pin() {
        // Severity: every variant must be reachable.
        for s in [Severity::Low, Severity::Medium, Severity::High] {
            match s {
                Severity::Low | Severity::Medium | Severity::High => {}
            }
        }

        // Pattern: every variant; adding another must force this test to gain arms.
        for p in [
            Pattern::P5PhantomDone,
            Pattern::P2ConsumerStub,
            Pattern::P1ProducerOrphan,
            Pattern::P1TaskUnexamined,
            Pattern::P5MetadataFilesGitignored,
            Pattern::PDeadCode,
            Pattern::PDeadCodeUnexamined,
            Pattern::PUntested,
            Pattern::PUntestedUnexamined,
            Pattern::P5TestsAssertEmpty,
            Pattern::P5LivePathStranded,
            Pattern::P5LivePathUnexamined,
            Pattern::PTodo,
            Pattern::PDsSentinel,
            Pattern::PDiag,
            Pattern::PDocCover,
            Pattern::PDeliveredCheckPath,
            Pattern::PManifestCite,
            Pattern::PPrdStatus,
            Pattern::PLineCite,
            Pattern::POldCoreHold,
        ] {
            match p {
                Pattern::P5PhantomDone => {}
                Pattern::P2ConsumerStub => {}
                Pattern::P1ProducerOrphan => {}
                Pattern::P1TaskUnexamined => {}
                Pattern::P5MetadataFilesGitignored => {}
                Pattern::PDeadCode => {}
                Pattern::PDeadCodeUnexamined => {}
                Pattern::PUntested => {}
                Pattern::PUntestedUnexamined => {}
                Pattern::P5TestsAssertEmpty => {}
                Pattern::P5LivePathStranded => {}
                Pattern::P5LivePathUnexamined => {}
                Pattern::PTodo => {}
                Pattern::PDsSentinel => {}
                Pattern::PDiag => {}
                Pattern::PDocCover => {}
                Pattern::PDeliveredCheckPath => {}
                Pattern::PManifestCite => {}
                Pattern::PPrdStatus => {}
                Pattern::PLineCite => {}
                Pattern::POldCoreHold => {}
            }
        }

        // EvidenceRef: every variant exhaustively destructured.
        let refs = [
            EvidenceRef::File {
                path: "x".to_string(),
            },
            EvidenceRef::FileLine {
                path: "x".to_string(),
                line: 1,
                symbol: Some("y".to_string()),
            },
            EvidenceRef::Commit {
                sha: "s".to_string(),
                subject: "t".to_string(),
            },
            EvidenceRef::MetadataFiles {
                entries: vec!["e".to_string()],
            },
            EvidenceRef::RunsDb {
                table: "events".to_string(),
                key: "k".to_string(),
            },
            EvidenceRef::DeliveredCheck {
                check_name: "c".to_string(),
                paths: vec!["p".to_string()],
            },
        ];
        for r in refs {
            match r {
                EvidenceRef::File { path: _ } => {}
                EvidenceRef::FileLine { path: _, line: _, symbol: _ } => {}
                EvidenceRef::Commit { sha: _, subject: _ } => {}
                EvidenceRef::MetadataFiles { entries: _ } => {}
                EvidenceRef::RunsDb { table: _, key: _ } => {}
                EvidenceRef::DeliveredCheck { check_name: _, paths: _ } => {}
            }
        }

        // Finding: built through each constructor, read through every accessor.
        let file = |path: &str| EvidenceRef::File { path: path.to_string() };
        let at_line = Finding::at_line(
            Kind::PTodo(PtodoKind::Untracked),
            Severity::High,
            "a.rs",
            3,
            Some("f".to_string()),
            "// TODO: x",
        );
        let at_path = Finding::at_path(
            Kind::PDiag(PdiagKind::Ratchet),
            Severity::High,
            "crates/x/src/a.rs",
            "crates/x/src/a.rs has 2 code-less Diagnostic::error/warning site(s)",
        );
        let for_task = Finding::for_task(Kind::P5PhantomDone, Severity::Medium, "7", "no provenance")
            .with_evidence(file("b.rs"));
        let run_level = Finding::run_level(
            Kind::P1TaskUnexamined(UnexaminedScope::Run),
            Severity::Low,
            "P1 ran without jcodemunch",
        );
        let read = |f: &Finding| -> (
            Pattern,
            Kind,
            Severity,
            Subject,
            String,
            String,
            Vec<EvidenceRef>,
            Option<usize>,
            String,
        ) {
            (
                f.pattern(),
                f.kind(),
                f.severity(),
                f.subject().clone(),
                f.subject_key().to_string(),
                f.detail().to_string(),
                f.evidence().to_vec(),
                f.line(),
                f.summary().to_string(),
            )
        };
        assert_eq!(
            read(&at_line),
            (
                Pattern::PTodo,
                Kind::PTodo(PtodoKind::Untracked),
                Severity::High,
                Subject::Path("a.rs".to_string()),
                "a.rs".to_string(),
                "// TODO: x".to_string(),
                vec![EvidenceRef::FileLine {
                    path: "a.rs".to_string(),
                    line: 3,
                    symbol: Some("f".to_string()),
                }],
                Some(3),
                "untracked: line 3: // TODO: x".to_string(),
            ),
        );
        assert_eq!(
            read(&at_path),
            (
                Pattern::PDiag,
                Kind::PDiag(PdiagKind::Ratchet),
                Severity::High,
                Subject::Path("crates/x/src/a.rs".to_string()),
                "crates/x/src/a.rs".to_string(),
                "crates/x/src/a.rs has 2 code-less Diagnostic::error/warning site(s)".to_string(),
                vec![file("crates/x/src/a.rs")],
                None,
                "pdiag-ratchet: crates/x/src/a.rs has 2 code-less Diagnostic::error/warning site(s)"
                    .to_string(),
            ),
        );
        assert_eq!(
            read(&for_task),
            (
                Pattern::P5PhantomDone,
                Kind::P5PhantomDone,
                Severity::Medium,
                Subject::Task("7".to_string()),
                "7".to_string(),
                "no provenance".to_string(),
                vec![file("b.rs")],
                None,
                "no provenance".to_string(),
            ),
        );
        assert_eq!(
            read(&run_level),
            (
                Pattern::P1TaskUnexamined,
                Kind::P1TaskUnexamined(UnexaminedScope::Run),
                Severity::Low,
                Subject::Run,
                String::new(),
                "P1 ran without jcodemunch".to_string(),
                vec![],
                None,
                "task-unexamined: P1 ran without jcodemunch".to_string(),
            ),
        );

        // GitCommit: destructure every field by name.
        let GitCommit { sha: _, subject: _ } = GitCommit {
            sha: "s".to_string(),
            subject: "t".to_string(),
        };

        // TaskMetadata / DoneProvenance: destructure every field by name.
        let TaskMetadata {
            task_id: _,
            status: _,
            files: _,
            done_provenance: _,
            title: _,
            prd: _,
            consumer_ref: _,
            audit_foundation: _,
            done_at: _,
            dependencies: _,
            has_old_core_release: _,
            has_deferred_watch: _,
            trigger_met: _,
            do_not_complete: _,
            delivered_checks: _,
        } = TaskMetadata {
            task_id: "0".to_string(),
            status: "done".to_string(),
            files: vec![],
            done_provenance: Some(DoneProvenance {
                kind: None,
                commit: None,
                note: None,
            }),
            title: "Wire foo into bar".to_string(),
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
        let DoneProvenance {
            kind: _,
            commit: _,
            note: _,
        } = DoneProvenance {
            kind: None,
            commit: None,
            note: None,
        };
    }

    /// Models the May-09 task 3242 incident
    /// (`~/.claude/projects/-home-leo-src-reify/memory/project_task3242_unblock.md`):
    /// kind=merged, claimed commit not reachable from main, single-file
    /// `crates/reify-shell-extract/src/pruning.rs` edit. The corroborating
    /// diff does NOT cover that path → high-severity phantom-done.
    #[test]
    fn task_3242_shape_returns_high_severity_phantom_done() {
        let conn = seed_db();
        // Task completed event is present (the orchestrator did write one) —
        // the smoking gun is that the *git* corroboration fails, not the DB.
        insert_task_completed_event(&conn, "3242");

        let mut git = MockGitOps::new();
        // log_grep returns empty → no sibling-FF rescue.
        git.set_log_grep("main", "3242", vec![]);
        // diff of the claimed commit against main does NOT include
        // pruning.rs → metadata.files mismatch → phantom-done.
        git.set_diff_changed_paths(
            "main",
            "7958491da22f",
            // Only some unrelated path showed up in the claimed commit.
            vec!["docs/unrelated.md".to_string()],
        );

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "3242".to_string(),
            TaskMetadata {
                task_id: "3242".to_string(),
                status: "done".to_string(),
                files: vec!["crates/reify-shell-extract/src/pruning.rs".to_string()],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("7958491da22f".to_string()),
                    note: None,
                }),
                title: "Wire foo into bar".to_string(),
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
        assert_eq!(
            findings.len(),
            1,
            "expected exactly one phantom-done finding; got {:?}",
            findings
        );
        let f = &findings[0];
        assert_eq!(f.pattern(), Pattern::P5PhantomDone);
        assert_eq!(f.severity(), Severity::High);
        assert_eq!(f.subject_key(), "3242");
        assert_eq!(f.kind(), Kind::P5PhantomDone);
        assert_eq!(f.subject(), &Subject::Task("3242".to_string()));

        // Evidence must include a MetadataFiles ref naming the missing path.
        let metadata_files_evidence = f.evidence().iter().find_map(|e| match e {
            EvidenceRef::MetadataFiles { entries } => Some(entries),
            _ => None,
        });
        let entries = metadata_files_evidence.expect("MetadataFiles evidence present");
        assert!(
            entries
                .iter()
                .any(|p| p == "crates/reify-shell-extract/src/pruning.rs"),
            "expected pruning.rs in MetadataFiles evidence; got {:?}",
            entries
        );
    }

    /// Models the Cargo.lock-only false-positive
    /// (`~/.claude/projects/-home-leo-src-reify/memory/project_post_merge_equivalence_false_positive_cargo_lock.md`):
    /// every "real" metadata.files path is covered by the claimed commit's
    /// diff; only Cargo.lock fell out because main absorbed an unrelated
    /// dependency bump in the meantime. Should downgrade to Severity::Low
    /// rather than scream Severity::High.
    #[test]
    fn cargo_lock_only_divergence_downgrades_to_low() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "2000");

        let mut git = MockGitOps::new();
        // Claimed commit's diff covers ONLY foo.rs — Cargo.lock is missing.
        git.set_diff_changed_paths(
            "main",
            "def456",
            vec!["crates/reify-x/src/foo.rs".to_string()],
        );
        // Sibling-FF rescue is irrelevant for the Cargo.lock case.
        git.set_log_grep("main", "2000", vec![]);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "2000".to_string(),
            TaskMetadata {
                task_id: "2000".to_string(),
                status: "done".to_string(),
                files: vec![
                    "crates/reify-x/src/foo.rs".to_string(),
                    "Cargo.lock".to_string(),
                ],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("def456".to_string()),
                    note: None,
                }),
                title: "Wire foo into bar".to_string(),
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
        assert_eq!(
            findings.len(),
            1,
            "expected exactly one finding (downgraded); got {:?}",
            findings
        );
        let f = &findings[0];
        assert_eq!(f.pattern(), Pattern::P5PhantomDone);
        assert_eq!(
            f.severity(),
            Severity::Low,
            "Cargo.lock-only divergence must downgrade to Low; got {:?}",
            f.severity()
        );
        assert_eq!(f.kind(), Kind::P5PhantomDone);
        assert_eq!(f.subject(), &Subject::Task("2000".to_string()));
        assert!(
            f.summary().to_lowercase().contains("cargo.lock"),
            "summary should mention Cargo.lock; got {:?}",
            f.summary()
        );
        let metadata_files_evidence = f.evidence().iter().find_map(|e| match e {
            EvidenceRef::MetadataFiles { entries } => Some(entries),
            _ => None,
        });
        let entries = metadata_files_evidence.expect("MetadataFiles evidence present");
        assert!(
            entries.iter().any(|p| p == "Cargo.lock"),
            "expected Cargo.lock in MetadataFiles evidence; got {:?}",
            entries
        );
    }

    /// Models the convergent-fast-forward false-positive
    /// (`~/.claude/projects/-home-leo-src-reify/memory/project_unblock_convergent_ff_worktree_reap.md`):
    /// the task's branch tip got reaped after a sibling FF; the claimed
    /// commit no longer reaches main, but `git log main --grep <task_id>`
    /// finds the sibling commit whose diff covers all metadata.files.
    /// Should downgrade to Severity::Low and cite the sibling SHA.
    #[test]
    fn convergent_fast_forward_downgrades_to_low() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "4000");

        let mut git = MockGitOps::new();
        // Primary corroboration FAILS: the claimed branch tip diffs empty
        // against main (worktree was reaped, branch tip no longer reachable).
        git.set_diff_changed_paths("main", "old_branch_tip", vec![]);
        // Sibling rescue: log_grep finds a parallel task's SHA whose diff
        // covers both metadata.files entries.
        let sibling = GitCommit {
            sha: "sib_sha_aaaa".to_string(),
            subject: "task 4000 — sibling fast-forward absorbed our work".to_string(),
        };
        git.set_log_grep("main", "4000", vec![sibling.clone()]);
        git.set_diff_changed_paths(
            "main",
            "sib_sha_aaaa",
            vec![
                "crates/x/foo.rs".to_string(),
                "crates/x/bar.rs".to_string(),
            ],
        );

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "4000".to_string(),
            TaskMetadata {
                task_id: "4000".to_string(),
                status: "done".to_string(),
                files: vec![
                    "crates/x/foo.rs".to_string(),
                    "crates/x/bar.rs".to_string(),
                ],
                done_provenance: Some(DoneProvenance {
                    kind: Some("found_on_main".to_string()),
                    commit: Some("old_branch_tip".to_string()),
                    note: None,
                }),
                title: "Wire foo into bar".to_string(),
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
        assert_eq!(
            findings.len(),
            1,
            "expected exactly one finding (downgraded); got {:?}",
            findings
        );
        let f = &findings[0];
        assert_eq!(f.pattern(), Pattern::P5PhantomDone);
        assert_eq!(
            f.severity(),
            Severity::Low,
            "convergent-FF should downgrade to Low; got {:?}",
            f.severity()
        );
        let s = f.summary().to_lowercase();
        assert!(
            s.contains("convergent") || s.contains("sibling") || s.contains("fast-forward"),
            "summary should mention convergent / sibling / fast-forward; got {:?}",
            f.summary()
        );
        // Evidence must cite the sibling commit SHA.
        let cited_sibling = f.evidence().iter().any(|e| match e {
            EvidenceRef::Commit { sha, .. } => sha == "sib_sha_aaaa",
            _ => false,
        });
        assert!(
            cited_sibling,
            "expected EvidenceRef::Commit citing sib_sha_aaaa; got {:?}",
            f.evidence()
        );
    }

    /// Degenerate Cargo.lock-only case: when `metadata.files` contains ONLY
    /// `Cargo.lock` (no other entries to corroborate), the `lone_cargo_lock`
    /// guard's precondition is violated — there are no "other entries" that
    /// were covered by the diff to validate the low-noise claim. Should NOT
    /// downgrade to Low; instead fall through to sibling-FF rescue (empty) and
    /// emit High. See S1.5 in the carry-forward plan.
    #[test]
    fn cargo_lock_only_with_single_metadata_file_does_not_downgrade() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "7000");

        let mut git = MockGitOps::new();
        // Empty primary diff: claimed commit covers nothing, so Cargo.lock is
        // in `missing`. No sibling-FF rescue either.
        git.set_diff_changed_paths("main", "degenerate_sha", vec![]);
        git.set_log_grep("main", "7000", vec![]);
        // (gitignored: default false for any path not explicitly set)

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "7000".to_string(),
            TaskMetadata {
                task_id: "7000".to_string(),
                status: "done".to_string(),
                // Only one file: Cargo.lock. No corroborating entries exist.
                files: vec!["Cargo.lock".to_string()],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("degenerate_sha".to_string()),
                    note: None,
                }),
                title: "Wire foo into bar".to_string(),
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
        assert_eq!(
            findings.len(),
            1,
            "expected exactly one finding; got {:?}",
            findings
        );
        let f = &findings[0];
        assert_eq!(
            f.severity(),
            Severity::High,
            "degenerate single-file Cargo.lock must NOT downgrade to Low; got {:?}",
            f.severity()
        );
        assert_eq!(f.pattern(), Pattern::P5PhantomDone);
        assert!(
            f.summary().to_lowercase().contains("mismatch")
                || f.summary().to_lowercase().contains("not reachable"),
            "summary should mention mismatch or not reachable; got {:?}",
            f.summary()
        );
    }

    /// Defect 2, on the SWEEP path: a task whose claimed commit has LANDED
    /// must corroborate via that commit's own delta, not via `main..<commit>`.
    ///
    /// `main..<commit>` is a two-point TREE diff. Once `<commit>` is an
    /// ancestor of main the two trees agree on exactly the paths the commit
    /// introduced, so the task's own files are EXCLUDED by construction and
    /// what comes back is the reverse-delta of whatever landed afterwards.
    /// MEASURED on the live repo: for merge `bc8f74a4d4`, `main..M` returned
    /// 6 paths and all six of that task's own files were absent from the set.
    ///
    /// The fixture reproduces exactly that shape: the claimed commit IS an
    /// ancestor, the degenerate reverse-delta names only an unrelated later
    /// merge's file, and there is no sibling rescue available — so the primary
    /// leg alone must decide, and it must decide correctly.
    #[test]
    fn landed_ancestor_commit_corroborates_via_its_own_delta() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "6345A");

        let mut git = MockGitOps::new();
        // The claimed commit is on main.
        git.set_is_ancestor("mergesha", "main", true);
        // The degenerate reverse-delta: an unrelated later merge's file, and
        // NOT the task's own.
        git.set_diff_changed_paths(
            "main",
            "mergesha",
            vec!["crates/reify-other/src/unrelated.rs".to_string()],
        );
        // The true delta.
        git.set_changed_paths_in_commit(
            "mergesha",
            vec!["crates/reify-x/src/landed.rs".to_string()],
        );
        // No sibling rescue — the primary leg alone must decide.
        git.set_log_grep("main", "6345A", vec![]);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "6345A".to_string(),
            TaskMetadata {
                task_id: "6345A".to_string(),
                status: "done".to_string(),
                files: vec!["crates/reify-x/src/landed.rs".to_string()],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("mergesha".to_string()),
                    note: None,
                }),
                title: "A task whose merge commit has landed".to_string(),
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
        assert!(
            findings.is_empty(),
            "a task whose landed merge commit's own delta covers metadata.files must \
             produce no finding — reading the degenerate main..<commit> instead is the \
             false-High this fix removes; got {:?}",
            findings
        );
    }

    /// A claimed commit whose ancestry git did not answer is corroborated by
    /// NEITHER diff. `main..<commit>` is the right delta only for a
    /// non-ancestor; reading the unanswered fork as "not an ancestor" would let
    /// the degenerate reverse-delta of later landings corroborate the claim,
    /// silently, whatever it happens to name.
    ///
    /// The control differs only in that git ANSWERS "not an ancestor", where
    /// `main..<commit>` IS the branch delta and must corroborate cleanly. The
    /// declared file is tracked on main, so the uncorroborated claim falls to
    /// the deliverable-presence rescue's Low rather than to a High.
    #[test]
    fn an_unanswered_ancestry_question_lets_neither_diff_corroborate() {
        let sweep = |fail_ancestry: bool| {
            let conn = seed_db();
            insert_task_completed_event(&conn, "6345U");
            let mut git = MockGitOps::new();
            // Names the declared file, so it corroborates whenever it is read.
            git.set_diff_changed_paths(
                "main",
                "unansweredsha",
                vec!["crates/reify-x/src/landed.rs".to_string()],
            );
            git.set_path_tracked_on("main", "crates/reify-x/src/landed.rs", true);
            git.set_log_grep("main", "6345U", vec![]);
            if fail_ancestry {
                git.fail(GitMethod::IsAncestor);
            }
            let mut task_metadata = HashMap::new();
            task_metadata.insert(
                "6345U".to_string(),
                TaskMetadata {
                    task_id: "6345U".to_string(),
                    status: "done".to_string(),
                    files: vec!["crates/reify-x/src/landed.rs".to_string()],
                    done_provenance: Some(DoneProvenance {
                        kind: Some("merged".to_string()),
                        commit: Some("unansweredsha".to_string()),
                        note: None,
                    }),
                    title: "A task whose claimed commit's ancestry git did not answer"
                        .to_string(),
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
        };

        let findings = sweep(true);
        assert_eq!(
            findings.len(),
            1,
            "an unanswered ancestry question must not let main..<commit> corroborate \
             the claim; got {:?}",
            findings
        );
        assert_eq!(findings[0].severity(), Severity::Low, "{:?}", findings[0]);

        let findings = sweep(false);
        assert!(
            findings.is_empty(),
            "a commit git answered is not an ancestor is corroborated by its \
             main..<commit> branch delta; got {:?}",
            findings
        );
    }

    /// A `log_grep` rescue must only fire on a commit that references the task
    /// id as a WHOLE NUMBER.
    ///
    /// `git log --grep=<id>` is a bare substring match, so `--grep=593` matches
    /// "Merge task/5937 into main". The pure-reachability fallback fires
    /// whenever `siblings` is non-empty, so a short or colliding id silently
    /// downgrades a genuine phantom-done to Low — a FALSE NEGATIVE. (The code
    /// comments recorded this as an accepted task-4464 bias toward fewer
    /// false-Highs; this task is explicitly the false-negative direction, so
    /// the bias is now inverted.)
    ///
    /// The positive control in the same test proves the filter NARROWS the
    /// match rather than disabling the rescue.
    #[test]
    fn log_grep_rescue_requires_task_id_digit_boundary() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "593");
        insert_task_completed_event(&conn, "5937");

        let mut git = MockGitOps::new();

        // --- the collision: `--grep=593` also matches 5937 and 5930 ---
        git.set_log_grep(
            "main",
            "593",
            vec![
                GitCommit {
                    sha: "c7f659fd6a".to_string(),
                    subject: "Merge task/5937 into main".to_string(),
                },
                GitCommit {
                    sha: "aa11bb22".to_string(),
                    subject: "Merge task/5930 into main".to_string(),
                },
            ],
        );
        // Neither colliding commit covers task 593's deliverable.
        git.set_diff_changed_paths(
            "main",
            "c7f659fd6a",
            vec!["crates/reify-other/src/a.rs".to_string()],
        );
        git.set_diff_changed_paths(
            "main",
            "aa11bb22",
            vec!["crates/reify-other/src/b.rs".to_string()],
        );
        // The claimed commit covers nothing.
        git.set_diff_changed_paths("main", "staleref", vec![]);

        // --- the positive control: task 5937's OWN landing commit ---
        git.set_log_grep(
            "main",
            "5937",
            vec![GitCommit {
                sha: "c7f659fd6a".to_string(),
                subject: "Merge task/5937 into main".to_string(),
            }],
        );
        git.set_diff_changed_paths("main", "staleref5937", vec![]);

        // `path_tracked_on` and `is_ancestor` stay at their `false` defaults for
        // every path/commit — no other rescue is available to either task.

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "593".to_string(),
            TaskMetadata {
                task_id: "593".to_string(),
                status: "done".to_string(),
                files: vec!["crates/reify-x/src/never_landed.rs".to_string()],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("staleref".to_string()),
                    note: None,
                }),
                title: "A genuine phantom-done with a short id".to_string(),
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
        task_metadata.insert(
            "5937".to_string(),
            TaskMetadata {
                task_id: "5937".to_string(),
                status: "done".to_string(),
                files: vec!["crates/reify-y/src/landed_via_sibling.rs".to_string()],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("staleref5937".to_string()),
                    note: None,
                }),
                title: "The task the colliding subject actually names".to_string(),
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

        let for_593: Vec<&Finding> = findings.iter().filter(|f| f.subject_key() == "593").collect();
        assert_eq!(
            for_593.len(),
            1,
            "expected exactly one finding for task 593; got {:?}",
            for_593
        );
        assert_eq!(for_593[0].pattern(), Pattern::P5PhantomDone);
        assert_eq!(
            for_593[0].severity(),
            Severity::High,
            "\"Merge task/5937 into main\" must NOT rescue task 593 — a substring \
             collision is not landing evidence; got {:?}",
            for_593[0]
        );

        let for_5937: Vec<&Finding> = findings.iter().filter(|f| f.subject_key() == "5937").collect();
        assert_eq!(
            for_5937.len(),
            1,
            "expected exactly one finding for task 5937; got {:?}",
            for_5937
        );
        assert_eq!(
            for_5937[0].severity(),
            Severity::Low,
            "the filter must NARROW the rescue, not disable it: the same subject \
             \"Merge task/5937 into main\" must still rescue task 5937; got {:?}",
            for_5937[0]
        );
    }

    /// Fix 1 downgrade (RED — S1): when the claimed provenance commit is
    /// unreachable AND no sibling-FF covers the missing set, but every
    /// metadata.files entry resolves to a tracked path on main (dir-aware,
    /// via path_tracked_on), the deliverable landed and only the provenance
    /// pointer is stale — downgrade High → Low.
    ///
    /// This FAILS on current code, which returns Severity::High
    /// "metadata.files mismatch / commit not reachable from main".
    #[test]
    fn deliverable_present_on_main_downgrades_to_low() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "4100");

        let mut git = MockGitOps::new();
        // Claimed commit covers nothing → everything in metadata.files is "missing".
        git.set_diff_changed_paths("main", "stale_sha", vec![]);
        // No sibling-FF rescue.
        git.set_log_grep("main", "4100", vec![]);
        // Both metadata.files entries are present on main: one is a regular
        // file, the other exercises the dir-aware case (a directory that
        // contains tracked files → git ls-tree returns non-empty).
        git.set_path_tracked_on("main", "crates/reify-x/src/foo.rs", true);
        git.set_path_tracked_on("main", "gui/src-tauri/src/tests", true);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "4100".to_string(),
            TaskMetadata {
                task_id: "4100".to_string(),
                status: "done".to_string(),
                files: vec![
                    "crates/reify-x/src/foo.rs".to_string(),
                    "gui/src-tauri/src/tests".to_string(),
                ],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("stale_sha".to_string()),
                    note: None,
                }),
                title: "Fix 1 downgrade test task".to_string(),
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
        assert_eq!(
            findings.len(),
            1,
            "expected exactly one finding; got {:?}",
            findings
        );
        let f = &findings[0];
        assert_eq!(f.pattern(), Pattern::P5PhantomDone);
        assert_eq!(
            f.severity(),
            Severity::Low,
            "all entries present on main → must downgrade to Low; got {:?}",
            f.severity()
        );
        let s = f.summary().to_lowercase();
        assert!(
            s.contains("deliverable") && s.contains("present"),
            "summary should mention 'deliverable' and 'present'; got {:?}",
            f.summary()
        );
        let metadata_files_evidence = f.evidence().iter().find_map(|e| match e {
            EvidenceRef::MetadataFiles { entries } => Some(entries),
            _ => None,
        });
        let entries = metadata_files_evidence
            .expect("MetadataFiles evidence must be present");
        assert!(
            !entries.is_empty(),
            "MetadataFiles evidence must be non-empty (the missing set); got {:?}",
            entries
        );
    }

    /// Fix 1 true-positive guard (RED — S3): when one metadata.files entry IS
    /// present on main but another is genuinely absent, the finding must stay
    /// High and the MetadataFiles evidence must cite ONLY the absent entry,
    /// not the present one.
    ///
    /// This FAILS after S2, whose surviving High finding still cites the full
    /// `missing` set (both present.rs and absent.rs), so the "must not contain
    /// present.rs" assertion fails.
    #[test]
    fn partially_absent_deliverable_stays_high_and_cites_only_absent() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "4101");

        let mut git = MockGitOps::new();
        // Empty primary diff → everything in metadata.files is in `missing`.
        git.set_diff_changed_paths("main", "stale_sha_2", vec![]);
        // No sibling-FF rescue.
        git.set_log_grep("main", "4101", vec![]);
        // present.rs is on main; absent.rs is NOT (defaults to false).
        git.set_path_tracked_on("main", "crates/reify-x/src/present.rs", true);
        // crates/reify-x/src/absent.rs → not set → defaults false (genuinely absent).

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "4101".to_string(),
            TaskMetadata {
                task_id: "4101".to_string(),
                status: "done".to_string(),
                files: vec![
                    "crates/reify-x/src/present.rs".to_string(),
                    "crates/reify-x/src/absent.rs".to_string(),
                ],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("stale_sha_2".to_string()),
                    note: None,
                }),
                title: "Partially-absent deliverable test task".to_string(),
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
        assert_eq!(
            findings.len(),
            1,
            "expected exactly one finding; got {:?}",
            findings
        );
        let f = &findings[0];
        assert_eq!(f.pattern(), Pattern::P5PhantomDone);
        assert_eq!(
            f.severity(),
            Severity::High,
            "absent entry remains → must stay High; got {:?}",
            f.severity()
        );
        let s = f.summary().to_lowercase();
        assert!(
            s.contains("mismatch") || s.contains("not reachable"),
            "summary should mention 'mismatch' or 'not reachable'; got {:?}",
            f.summary()
        );
        let metadata_files_evidence = f.evidence().iter().find_map(|e| match e {
            EvidenceRef::MetadataFiles { entries } => Some(entries),
            _ => None,
        });
        let entries = metadata_files_evidence.expect("MetadataFiles evidence must be present");
        assert!(
            entries.iter().any(|p| p == "crates/reify-x/src/absent.rs"),
            "absent.rs must appear in evidence; got {:?}",
            entries
        );
        assert!(
            !entries.iter().any(|p| p == "crates/reify-x/src/present.rs"),
            "present.rs must NOT appear in evidence (it is on main); got {:?}",
            entries
        );
    }

    /// Fix 2 downgrade + true-positive preservation (RED — S5): a merged task
    /// with NO task_completed event in runs.db but whose claimed commit IS an
    /// ancestor of main must downgrade to Low (rebuild coverage gap, not a
    /// defect). A sibling task with a non-ancestor commit must stay High.
    ///
    /// On current code BOTH tasks are High, so the 4200 "must be Low" assertion
    /// FAILS (red-first); the 4201 High assertion locks the true-positive after
    /// the fix.
    #[test]
    fn merged_no_event_but_commit_ancestor_downgrades_to_low() {
        let conn = seed_db();
        // Deliberately DO NOT insert task_completed events for 4200 or 4201
        // so the runs.db Ok(false) arm fires for both.

        let mut git = MockGitOps::new();
        // Task 4200: ancestor_sha is an ancestor of main → eligible for Low.
        git.set_is_ancestor("ancestor_sha", "main", true);
        // Task 4201: orphan_sha is NOT an ancestor of main → must stay High.
        // (not set → defaults false)

        // Provide empty diffs/log-greps so other legs don't rescue these tasks.
        git.set_diff_changed_paths("main", "ancestor_sha", vec![]);
        git.set_diff_changed_paths("main", "orphan_sha", vec![]);
        git.set_log_grep("main", "4200", vec![]);
        git.set_log_grep("main", "4201", vec![]);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "4200".to_string(),
            TaskMetadata {
                task_id: "4200".to_string(),
                status: "done".to_string(),
                files: vec!["crates/x/foo.rs".to_string()],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("ancestor_sha".to_string()),
                    note: None,
                }),
                title: "Ancestor-corroborated task".to_string(),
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
        task_metadata.insert(
            "4201".to_string(),
            TaskMetadata {
                task_id: "4201".to_string(),
                status: "done".to_string(),
                files: vec!["crates/x/bar.rs".to_string()],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("orphan_sha".to_string()),
                    note: None,
                }),
                title: "Orphan-commit task".to_string(),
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
        // Find findings for each task.
        let f4200 = findings.iter().find(|f| f.subject_key() == "4200")
            .expect("finding for task 4200 must exist");
        let f4201 = findings.iter().find(|f| f.subject_key() == "4201")
            .expect("finding for task 4201 must exist");

        assert_eq!(
            f4200.severity(),
            Severity::Low,
            "ancestor commit → must downgrade to Low; got {:?}",
            f4200.severity()
        );
        let s4200 = f4200.summary().to_lowercase();
        assert!(
            s4200.contains("deliverable") && s4200.contains("ancestor"),
            "summary should mention 'deliverable' and 'ancestor'; got {:?}",
            f4200.summary()
        );

        assert_eq!(
            f4201.severity(),
            Severity::High,
            "non-ancestor commit → must stay High; got {:?}",
            f4201.severity()
        );
        let s4201 = f4201.summary().to_lowercase();
        assert!(
            s4201.contains("no task_completed event") || s4201.contains("task_completed"),
            "summary should mention 'no task_completed event'; got {:?}",
            f4201.summary()
        );
    }

    /// Fix 2 Low finding must cite the corroborating ancestor commit (RED — S7):
    /// the evidence must include an EvidenceRef::Commit whose sha equals the
    /// claimed commit.
    ///
    /// This FAILS after S6, whose Low finding carries only EvidenceRef::RunsDb
    /// evidence and no Commit ref.
    #[test]
    fn ancestor_corroboration_cites_commit_evidence() {
        let conn = seed_db();
        // No task_completed event → Ok(false) arm fires.

        let mut git = MockGitOps::new();
        git.set_is_ancestor("ancestor_sha2", "main", true);
        // Provide empty diffs/log-greps so other legs don't rescue.
        git.set_diff_changed_paths("main", "ancestor_sha2", vec![]);
        git.set_log_grep("main", "4202", vec![]);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "4202".to_string(),
            TaskMetadata {
                task_id: "4202".to_string(),
                status: "done".to_string(),
                files: vec!["crates/x/foo.rs".to_string()],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("ancestor_sha2".to_string()),
                    note: None,
                }),
                title: "Ancestor commit evidence test task".to_string(),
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
        assert_eq!(
            findings.len(),
            1,
            "expected exactly one finding; got {:?}",
            findings
        );
        let f = &findings[0];
        assert_eq!(f.pattern(), Pattern::P5PhantomDone);
        assert_eq!(
            f.severity(),
            Severity::Low,
            "ancestor commit → must be Low; got {:?}",
            f.severity()
        );
        // The evidence must include an EvidenceRef::Commit citing the ancestor sha.
        let cited_commit = f.evidence().iter().find_map(|e| match e {
            EvidenceRef::Commit { sha, .. } => Some(sha.as_str()),
            _ => None,
        });
        assert_eq!(
            cited_commit,
            Some("ancestor_sha2"),
            "Low finding must include EvidenceRef::Commit {{ sha: 'ancestor_sha2' }}; got {:?}",
            f.evidence()
        );
    }

    /// End-to-end regression pin for the task 1638/1904/2199 phantom-done class.
    ///
    /// Combines all three incident traits in one fixture:
    /// - Clean file-level corroboration (check_one returns None — the incident
    ///   slipped through WITH clean corroboration).
    /// - H1: a placeholder-named test fn asserting is_empty().
    /// - H2: a cross-crate changed capability symbol with no non-test caller.
    ///
    /// Asserts:
    /// - `check(&ctx)` returns >=1 finding with Pattern::P5TestsAssertEmpty or
    ///   Pattern::P5LivePathStranded (the two new heuristics must fire).
    /// - `check_pre_done(&ctx, id)` returns the same findings (D-1 hook parity).
    ///
    /// Also includes a fully-clean cross-crate control task (non-empty test +
    /// live non-test caller) and asserts it yields zero new-pattern findings
    /// (the "no new false-positives" criterion).
    #[test]
    fn regression_1638_1904_2199_phantom_done_flagged() {
        let conn = seed_db();
        // Both tasks have clean runs.db events.
        insert_task_completed_event(&conn, "REGR1");
        insert_task_completed_event(&conn, "REGR2");

        let mut git = MockGitOps::new();
        // REGR1 (incident shape): clean file-level corroboration.
        git.set_diff_changed_paths(
            "main",
            "regr1_commit",
            vec![
                "crates/reify-compiler/src/compile.rs".to_string(),
                "crates/reify-eval/tests/expand_tests.rs".to_string(),
            ],
        );
        git.set_log_grep("main", "REGR1", vec![]);
        // H1: placeholder fn + empty assertion in the test file.
        git.set_diff_added_lines_in_commit(
            "regr1_commit",
            "crates/reify-eval/tests/expand_tests.rs",
            vec![
                (5,  "    #[test]".to_string()),
                (6,  "    fn activate_expands_geometric_params_placeholder_to_empty_list() {".to_string()),
                (7,  "        let result = activate_geometric_params();".to_string()),
                (8,  "        assert!(result.is_empty());".to_string()),
                (9,  "    }".to_string()),
            ],
        );

        // REGR2 (clean control): same cross-crate shape but everything is legit.
        git.set_diff_changed_paths(
            "main",
            "regr2_commit",
            vec![
                "crates/reify-compiler/src/compile.rs".to_string(),
                "crates/reify-eval/tests/clean_tests.rs".to_string(),
            ],
        );
        git.set_log_grep("main", "REGR2", vec![]);
        // Non-placeholder fn name, non-empty assertion.
        git.set_diff_added_lines_in_commit(
            "regr2_commit",
            "crates/reify-eval/tests/clean_tests.rs",
            vec![
                (1, "    #[test]".to_string()),
                (2, "    fn compiles_geometric_params_correctly() {".to_string()),
                (3, "        let result = compile_geometric_params();".to_string()),
                (4, "        assert_eq!(result.len(), 3);".to_string()),
                (5, "    }".to_string()),
            ],
        );

        let mut task_metadata = std::collections::HashMap::new();
        task_metadata.insert(
            "REGR1".to_string(),
            TaskMetadata {
                task_id: "REGR1".to_string(),
                status: "done".to_string(),
                files: vec![
                    "crates/reify-compiler/src/compile.rs".to_string(),
                    "crates/reify-eval/tests/expand_tests.rs".to_string(),
                ],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("regr1_commit".to_string()),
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
        task_metadata.insert(
            "REGR2".to_string(),
            TaskMetadata {
                task_id: "REGR2".to_string(),
                status: "done".to_string(),
                files: vec![
                    "crates/reify-compiler/src/compile.rs".to_string(),
                    "crates/reify-eval/tests/clean_tests.rs".to_string(),
                ],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("regr2_commit".to_string()),
                    note: None,
                }),
                title: "Compile geometric params".to_string(),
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
        // H2 for REGR1: stranded symbol with no callers.
        jc.set_changed_symbols(
            "regr1_commit^1",
            "regr1_commit",
            vec![reify_audit::ChangedSymbol {
                name: "expand_purpose_reflective_placeholders".to_string(),
                file: "crates/reify-compiler/src/compile.rs".to_string(),
                line: 58,
                suppression: Some(reify_audit::DeclSuppression::default()),
            }],
        );
        // No callers → stranded.

        // H2 for REGR2: live non-test caller → not stranded (clean control).
        jc.set_changed_symbols(
            "regr2_commit^1",
            "regr2_commit",
            vec![reify_audit::ChangedSymbol {
                name: "compile_purpose".to_string(),
                file: "crates/reify-compiler/src/compile.rs".to_string(),
                line: 20,
                suppression: Some(reify_audit::DeclSuppression::default()),
            }],
        );
        jc.set_find_references(
            "crates/reify-compiler/src/compile.rs",
            "compile_purpose",
            vec![reify_audit::SymbolReference {
                file: "crates/reify-eval/src/lib.rs".to_string(),
                line: 33,
            }],
        );

        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        // REGR1: must produce at least one new-pattern finding.
        let all_findings = p5_phantom_done::check(&ctx).0;
        let regr1_new: Vec<_> = all_findings
            .iter()
            .filter(|f| f.subject_key() == "REGR1")
            .filter(|f| {
                f.pattern() == Pattern::P5TestsAssertEmpty
                    || f.pattern() == Pattern::P5LivePathStranded
            })
            .collect();
        assert!(
            !regr1_new.is_empty(),
            "incident shape (REGR1) must trigger at least one new-pattern finding; \
             got {:?}",
            all_findings
        );

        // check_pre_done must agree with check for REGR1.
        let pre_done_regr1 = p5_phantom_done::check_pre_done(&ctx, "REGR1").0;
        let pre_done_new: Vec<_> = pre_done_regr1
            .iter()
            .filter(|f| {
                f.pattern() == Pattern::P5TestsAssertEmpty
                    || f.pattern() == Pattern::P5LivePathStranded
            })
            .collect();
        assert_eq!(
            regr1_new.len(),
            pre_done_new.len(),
            "check and check_pre_done must agree on new-pattern finding count for REGR1; \
             check={:?}, pre_done={:?}",
            regr1_new,
            pre_done_new
        );

        // REGR2 (clean control): must produce ZERO new-pattern findings.
        let regr2_new: Vec<_> = all_findings
            .iter()
            .filter(|f| f.subject_key() == "REGR2")
            .filter(|f| {
                f.pattern() == Pattern::P5TestsAssertEmpty
                    || f.pattern() == Pattern::P5LivePathStranded
            })
            .collect();
        assert!(
            regr2_new.is_empty(),
            "clean control task (REGR2) must yield zero new-pattern findings; \
             got {:?}",
            regr2_new
        );
    }

    /// Step-5 RED — P5 git-diff-leg: task-id commit reachable on main (siblings
    /// non-empty) but coverage check fails and deliverable-presence also fails.
    /// Pure-reachability fallback in the siblings block should fire.
    ///
    /// Fixture (models task 4242 in the git-diff leg):
    /// - task_completed event IS present for "4242" (bypasses merged-arm entirely)
    /// - kind="found_on_main"; commit="stale_sha_4242"
    /// - diff_changed_paths("main","stale_sha_4242") → [] (all files missing)
    /// - log_grep("main","4242") → [sibling_sha] (siblings non-empty → block entered)
    /// - diff_changed_paths("main","sibling_sha") → [] (coverage FAILS — none of
    ///   the missing files covered by sibling)
    /// - path_tracked_on("main","crates/x/deliver.rs") defaults false → (b) doesn't rescue
    ///
    /// Expected: exactly one P5PhantomDone at Severity::Low citing the sibling commit.
    ///
    /// Fails on current code (coverage fails + files absent → High).
    #[test]
    fn git_diff_leg_task_id_commit_reachable_downgrades_to_low() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "4242");

        let mut git = MockGitOps::new();
        // Primary diff: claimed commit covers nothing → all files missing.
        git.set_diff_changed_paths("main", "stale_sha_4242", vec![]);
        // Sibling rescue: siblings non-empty but their diff covers NONE of the
        // missing files → coverage check fails (still_missing non-empty).
        let sibling = GitCommit {
            sha: "sibling_sha_4242".to_string(),
            subject: "feat(task-4242) step-2 GREEN".to_string(),
        };
        git.set_log_grep("main", "4242", vec![sibling]);
        // Sibling diff covers an unrelated file — NOT crates/x/deliver.rs.
        git.set_diff_changed_paths("main", "sibling_sha_4242", vec!["docs/unrelated.md".to_string()]);
        // path_tracked_on defaults false → deliverable-presence does NOT rescue.

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "4242".to_string(),
            TaskMetadata {
                task_id: "4242".to_string(),
                status: "done".to_string(),
                files: vec!["crates/x/deliver.rs".to_string()],
                done_provenance: Some(DoneProvenance {
                    kind: Some("found_on_main".to_string()),
                    commit: Some("stale_sha_4242".to_string()),
                    note: None,
                }),
                title: "Git-diff-leg pure-reachability test task".to_string(),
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
        assert_eq!(
            findings.len(),
            1,
            "expected exactly one finding; got {:?}",
            findings
        );
        let f = &findings[0];
        assert_eq!(f.pattern(), Pattern::P5PhantomDone);
        assert_eq!(
            f.severity(),
            Severity::Low,
            "task-id commit reachable (siblings non-empty) → must downgrade to Low; got {:?}",
            f.severity()
        );
        assert_eq!(f.subject_key(), "4242");
        // Evidence must cite the sibling commit.
        let cited_sibling = f.evidence().iter().any(|e| match e {
            EvidenceRef::Commit { sha, .. } => sha == "sibling_sha_4242",
            _ => false,
        });
        assert!(
            cited_sibling,
            "expected EvidenceRef::Commit citing sibling_sha_4242; got {:?}",
            f.evidence()
        );
    }

    /// Step-3 RED — P5 merged-arm: all deliverable files present on main despite
    /// no task_completed event and no reachable task-id commit. (b) rescue.
    ///
    /// Fixture:
    /// - NO task_completed event for "4285"
    /// - kind="merged"; commit="reaped_sha_4285" (not an ancestor)
    /// - log_grep("main","4285") → [] so (a) rescue does NOT fire
    /// - Every metadata.files entry set_path_tracked_on true → (b) fires
    ///
    /// Expected: exactly one P5PhantomDone at Severity::Low whose summary
    /// mentions "deliverable" and "present".
    ///
    /// Fails after step-2 impl (still High because (a) is empty and merged
    /// arm has no (b) rescue yet).
    #[test]
    fn merged_no_event_deliverable_present_downgrades_to_low() {
        let conn = seed_db();
        // No task_completed event.

        let mut git = MockGitOps::new();
        // Claimed commit not an ancestor.
        git.set_is_ancestor("reaped_sha_4285", "main", false);
        // log_grep returns empty → (a) rescue does NOT fire.
        git.set_log_grep("main", "4285", vec![]);
        // Empty diff for the claimed commit.
        git.set_diff_changed_paths("main", "reaped_sha_4285", vec![]);
        // ALL metadata.files entries are tracked on main → (b) should fire.
        git.set_path_tracked_on("main", "crates/x/foo.rs", true);
        git.set_path_tracked_on("main", "crates/x/bar.rs", true);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "4285".to_string(),
            TaskMetadata {
                task_id: "4285".to_string(),
                status: "done".to_string(),
                files: vec![
                    "crates/x/foo.rs".to_string(),
                    "crates/x/bar.rs".to_string(),
                ],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("reaped_sha_4285".to_string()),
                    note: None,
                }),
                title: "Wire foo and bar".to_string(),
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
        assert_eq!(
            findings.len(),
            1,
            "expected exactly one finding; got {:?}",
            findings
        );
        let f = &findings[0];
        assert_eq!(f.pattern(), Pattern::P5PhantomDone);
        assert_eq!(
            f.severity(),
            Severity::Low,
            "all deliverables present on main → must downgrade to Low; got {:?}",
            f.severity()
        );
        assert_eq!(f.subject_key(), "4285");
        let s = f.summary().to_lowercase();
        assert!(
            s.contains("deliverable") && s.contains("present"),
            "summary should mention 'deliverable' and 'present'; got {:?}",
            f.summary()
        );
    }

    /// Step-1 RED — P5 merged-arm: task-id-referencing commit reachable from
    /// main despite no task_completed event in runs.db. Models the task-4284
    /// false-positive: the merge commit `4f7b633f` is reachable on main but
    /// the branch ref was reaped, so the claimed commit SHA is unresolvable
    /// and is_ancestor returns false.
    ///
    /// Fixture:
    /// - NO task_completed event in runs.db for "4284"
    /// - kind="merged"; commit="reaped_sha_4284" (not an ancestor of main)
    /// - log_grep("main","4284") → [GitCommit{sha:"4f7b633f", ...}]  ← (a) fires
    /// - metadata.files non-empty; path_tracked_on defaults false         ← (b) does not fire
    ///
    /// Expected: exactly one P5PhantomDone at Severity::Low whose summary
    /// mentions the work landed/is reachable on main and whose evidence
    /// includes an EvidenceRef::Commit citing "4f7b633f".
    ///
    /// Fails on current code (merged Ok(false) + non-ancestor → High
    /// "no task_completed event").
    #[test]
    fn merged_no_event_task_id_commit_reachable_downgrades_to_low() {
        let conn = seed_db();
        // Deliberately do NOT insert a task_completed event for "4284".

        let mut git = MockGitOps::new();
        // The claimed commit is NOT an ancestor of main (branch was reaped).
        git.set_is_ancestor("reaped_sha_4284", "main", false);
        // log_grep finds the real merge commit on main — (a) rescue should fire.
        let merge_commit = GitCommit {
            sha: "4f7b633f".to_string(),
            subject: "Merge task/4284 into main".to_string(),
        };
        git.set_log_grep("main", "4284", vec![merge_commit]);
        // Provide empty diff so the git-diff leg produces nothing useful.
        git.set_diff_changed_paths("main", "reaped_sha_4284", vec![]);
        // metadata.files has a real entry but path_tracked_on defaults false,
        // so (b) does NOT rescue.

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "4284".to_string(),
            TaskMetadata {
                task_id: "4284".to_string(),
                status: "done".to_string(),
                files: vec!["crates/x/deliver.rs".to_string()],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("reaped_sha_4284".to_string()),
                    note: None,
                }),
                title: "Wire deliver into bar".to_string(),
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
        assert_eq!(
            findings.len(),
            1,
            "expected exactly one finding; got {:?}",
            findings
        );
        let f = &findings[0];
        assert_eq!(f.pattern(), Pattern::P5PhantomDone);
        assert_eq!(
            f.severity(),
            Severity::Low,
            "task-id commit reachable on main → must downgrade to Low; got {:?}",
            f.severity()
        );
        assert_eq!(f.subject_key(), "4284");
        // Summary must mention reachability / landed / not phantom-done.
        let s = f.summary().to_lowercase();
        assert!(
            s.contains("reachable") || s.contains("landed") || s.contains("not phantom"),
            "summary should mention reachable/landed/not phantom; got {:?}",
            f.summary()
        );
        // Evidence must include EvidenceRef::Commit citing the merge commit sha.
        let cited_commit = f.evidence().iter().find_map(|e| match e {
            EvidenceRef::Commit { sha, .. } => Some(sha.as_str()),
            _ => None,
        });
        assert_eq!(
            cited_commit,
            Some("4f7b633f"),
            "Low finding must include EvidenceRef::Commit {{ sha: '4f7b633f' }}; got {:?}",
            f.evidence()
        );
    }

    // -----------------------------------------------------------------------
    // The sweep's High verdicts rest on rescue-leg answers git actually gave
    // -----------------------------------------------------------------------

    const UNCORROBORATED: &str = "[uncorroborated: git failed — ";
    const DIFF_MISMATCH: &str = "metadata.files mismatch / commit not reachable from main";

    /// The sweep's P5PhantomDone findings over the one task `meta`.
    fn sweep_phantom_done(runs_db: RunsDb, git: &MockGitOps, meta: TaskMetadata) -> Vec<Finding> {
        let jc = MockJCodemunchOps::new();
        let tasks = HashMap::from([(meta.task_id.clone(), meta)]);
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), git, &jc)
            .with_runs_db(runs_db)
            .with_tasks(tasks);
        p5_phantom_done::check(&ctx).0
            .into_iter()
            .filter(|f| f.pattern() == Pattern::P5PhantomDone)
            .collect()
    }

    fn missing_event(task_id: &str) -> EvidenceRef {
        EvidenceRef::RunsDb {
            table: "events".to_string(),
            key: format!("task_id={task_id} AND event_type=task_completed"),
        }
    }

    /// Assert `findings` is one Low whose detail is `detail` behind the
    /// uncorroborated prefix.
    fn assert_one_uncorroborated(findings: &[Finding], detail: &str) -> Finding {
        assert_eq!(findings.len(), 1, "expected one P5PhantomDone; got {findings:?}");
        let f = findings[0].clone();
        assert_eq!(f.severity(), Severity::Low, "a High resting on a failed git question; got {f:?}");
        assert!(
            f.detail().starts_with(UNCORROBORATED) && f.detail().ends_with(&format!("] {detail}")),
            "detail must be the High's text behind the uncorroborated prefix; got {:?}",
            f.detail()
        );
        f
    }

    #[test]
    fn a_genuine_phantom_done_with_healthy_git_stays_high() {
        let conn = seed_db();
        let mut git = MockGitOps::new();
        git.set_is_ancestor("reaped_7000", "main", false);
        git.set_log_grep("main", "7000", vec![]);

        let findings = sweep_phantom_done(
            runs_db(conn),
            &git,
            swept_meta("7000", "merged", "reaped_7000", &["crates/x/a.rs"]),
        );
        assert_eq!(findings.len(), 1, "expected one P5PhantomDone; got {findings:?}");
        assert_eq!(findings[0].severity(), Severity::High);
        assert_eq!(findings[0].detail(), MERGED_NO_EVENT);
        assert_eq!(findings[0].evidence(), &[missing_event("7000")]);
    }

    #[test]
    fn merged_no_event_with_a_failed_log_grep_is_low_uncorroborated() {
        let conn = seed_db();
        let mut git = MockGitOps::new();
        git.set_is_ancestor("reaped_7001", "main", false);
        git.set_log_grep_error("main", "7001", "fatal: unable to read pack");

        let findings = sweep_phantom_done(
            runs_db(conn),
            &git,
            swept_meta("7001", "merged", "reaped_7001", &["crates/x/a.rs"]),
        );
        let f = assert_one_uncorroborated(&findings, MERGED_NO_EVENT);
        assert_eq!(f.evidence(), &[missing_event("7001")]);
    }

    #[test]
    fn merged_no_event_with_a_failed_ls_tree_is_low_uncorroborated() {
        let conn = seed_db();
        let mut git = MockGitOps::new();
        git.set_is_ancestor("reaped_7002", "main", false);
        git.set_log_grep("main", "7002", vec![]);
        git.set_path_tracked_on_error("main", "crates/x/a.rs", "fatal: unable to read tree");

        let findings = sweep_phantom_done(
            runs_db(conn),
            &git,
            swept_meta("7002", "merged", "reaped_7002", &["crates/x/a.rs"]),
        );
        let f = assert_one_uncorroborated(&findings, MERGED_NO_EVENT);
        assert_eq!(f.evidence(), &[missing_event("7002")]);
    }

    #[test]
    fn git_diff_leg_with_a_failed_log_grep_is_low_uncorroborated() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "7003");
        let mut git = MockGitOps::new();
        git.set_diff_changed_paths("main", "stale_7003", vec![]);
        git.set_log_grep_error("main", "7003", "fatal: unable to read pack");

        let findings = sweep_phantom_done(
            runs_db(conn),
            &git,
            swept_meta("7003", "merged", "stale_7003", &["crates/x/a.rs"]),
        );
        let f = assert_one_uncorroborated(&findings, DIFF_MISMATCH);
        assert_eq!(
            f.evidence(),
            &[EvidenceRef::MetadataFiles {
                entries: vec!["crates/x/a.rs".to_string()],
            }],
        );
    }

    /// `a.rs` answers absent, so the all-present rescue is answered "no" before
    /// `b.rs` is asked; `b.rs`'s failure then surfaces while listing what is
    /// absent, and the unanswered entry stays listed.
    #[test]
    fn git_diff_leg_with_a_failed_absent_probe_keeps_the_entry_and_is_low() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "7004");
        let mut git = MockGitOps::new();
        git.set_diff_changed_paths("main", "stale_7004", vec![]);
        git.set_log_grep("main", "7004", vec![]);
        git.set_path_tracked_on("main", "crates/x/a.rs", false);
        git.set_path_tracked_on_error("main", "crates/x/b.rs", "fatal: unable to read tree");

        let findings = sweep_phantom_done(
            runs_db(conn),
            &git,
            swept_meta("7004", "merged", "stale_7004", &["crates/x/a.rs", "crates/x/b.rs"]),
        );
        let f = assert_one_uncorroborated(&findings, DIFF_MISMATCH);
        assert_eq!(
            f.evidence(),
            &[EvidenceRef::MetadataFiles {
                entries: vec!["crates/x/a.rs".to_string(), "crates/x/b.rs".to_string()],
            }],
        );
    }

    #[test]
    fn a_rescue_that_answers_is_not_masked_by_another_legs_failure() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "7005");
        let mut git = MockGitOps::new();
        git.set_diff_changed_paths("main", "stale_7005", vec![]);
        git.set_log_grep_error("main", "7005", "fatal: unable to read pack");
        git.set_path_tracked_on("main", "crates/x/a.rs", true);

        let findings = sweep_phantom_done(
            runs_db(conn),
            &git,
            swept_meta("7005", "merged", "stale_7005", &["crates/x/a.rs"]),
        );
        assert_eq!(findings.len(), 1, "expected one P5PhantomDone; got {findings:?}");
        let f = &findings[0];
        assert_eq!(f.severity(), Severity::Low);
        assert!(
            f.detail().starts_with("deliverable present on main"),
            "the answered rescue's own verdict, unprefixed; got {:?}",
            f.detail()
        );
    }

    /// One sweep verdict as a comparable whole: severity, detail and evidence.
    type Verdict = (Severity, String, Vec<EvidenceRef>);

    fn verdict_of(findings: &[Finding]) -> Verdict {
        assert_eq!(
            findings.len(),
            1,
            "expected one P5PhantomDone; got {findings:?}"
        );
        let f = &findings[0];
        (f.severity(), f.detail().to_string(), f.evidence().to_vec())
    }

    fn landing_commit(task_id: &str, sha: &str) -> GitCommit {
        GitCommit {
            sha: sha.to_string(),
            subject: format!("Merge task/{task_id} into main ({sha})"),
        }
    }

    fn cited(commit: &GitCommit) -> EvidenceRef {
        EvidenceRef::Commit {
            sha: commit.sha.clone(),
            subject: commit.subject.clone(),
        }
    }

    fn files_evidence(entries: &[&str]) -> EvidenceRef {
        EvidenceRef::MetadataFiles {
            entries: entries.iter().map(|e| e.to_string()).collect(),
        }
    }

    /// Without a task_completed event, the sweep asks its rescues in order:
    /// the claimed commit's ancestry, then task-referencing commits on main,
    /// then every declared file tracked on main. Case `first` enables rescue
    /// `first` and every later one, so each row pins which rescue answers
    /// first and exactly what it renders.
    #[test]
    fn the_no_completion_event_rescues_answer_in_order() {
        const FILE: &str = "crates/x/a.rs";
        let no_event_sweep = |task_id: &str, first: usize| -> (Vec<GitCommit>, Vec<Finding>) {
            let claimed = format!("claimed_{task_id}");
            let siblings = vec![
                landing_commit(task_id, &format!("sib1_{task_id}")),
                landing_commit(task_id, &format!("sib2_{task_id}")),
            ];
            let mut git = MockGitOps::new();
            git.set_is_ancestor(&claimed, "main", first == 0);
            git.set_log_grep(
                "main",
                task_id,
                if first <= 1 { siblings.clone() } else { vec![] },
            );
            git.set_path_tracked_on("main", FILE, first <= 2);
            let findings = sweep_phantom_done(
                runs_db(seed_db()),
                &git,
                swept_meta(task_id, "merged", &claimed, &[FILE]),
            );
            (siblings, findings)
        };

        let (_, findings) = no_event_sweep("7100", 0);
        assert_eq!(
            verdict_of(&findings),
            (
                Severity::Low,
                "deliverable present (claimed commit is an ancestor of main); no \
                 task_completed event in runs.db — stale/rebuilt provenance, not phantom-done"
                    .to_string(),
                vec![
                    missing_event("7100"),
                    EvidenceRef::Commit {
                        sha: "claimed_7100".to_string(),
                        subject: String::new(),
                    },
                ],
            ),
            "ancestry answers first"
        );

        let (siblings, findings) = no_event_sweep("7101", 1);
        assert_eq!(
            verdict_of(&findings),
            (
                Severity::Low,
                "task-id-referencing commit reachable on main (landed, not phantom-done); no \
                 task_completed event in runs.db — stale/rebuilt provenance or reaped branch \
                 (task 7101)"
                    .to_string(),
                vec![
                    cited(&siblings[0]),
                    cited(&siblings[1]),
                    missing_event("7101")
                ],
            ),
            "task-referencing commits answer second"
        );

        let (_, findings) = no_event_sweep("7102", 2);
        assert_eq!(
            verdict_of(&findings),
            (
                Severity::Low,
                "deliverable present on main (every metadata.files entry resolves to a tracked \
                 path); no task_completed event in runs.db — stale/rebuilt provenance, not \
                 phantom-done (task 7102)"
                    .to_string(),
                vec![files_evidence(&[FILE]), missing_event("7102")],
            ),
            "deliverables tracked on main answer third"
        );

        let (_, findings) = no_event_sweep("7103", 3);
        assert_eq!(
            verdict_of(&findings),
            (
                Severity::High,
                MERGED_NO_EVENT.to_string(),
                vec![missing_event("7103")]
            ),
            "no rescue answers"
        );
    }

    /// With a task_completed event, a claim whose own delta leaves declared
    /// entries uncovered is asked its rescues in order: Cargo.lock-only
    /// divergence, then task-referencing commits (a convergent fast-forward
    /// when their deltas cover every uncovered entry, the pure-reachability
    /// Low otherwise), then every declared file tracked on main. Each case
    /// enables every later rescue too, so each row pins the order.
    #[test]
    fn the_uncovered_delta_rescues_answer_in_order() {
        struct Case<'a> {
            task_id: &'a str,
            files: &'a [&'a str],
            primary: &'a [&'a str],
            sibling_deltas: &'a [&'a [&'a str]],
            tracked: bool,
        }
        let uncovered_sweep = |case: &Case| -> (Vec<GitCommit>, Vec<Finding>) {
            let claimed = format!("claimed_{}", case.task_id);
            let mut git = MockGitOps::new();
            git.set_diff_changed_paths(
                "main",
                &claimed,
                case.primary.iter().map(|p| p.to_string()).collect(),
            );
            let mut siblings = Vec::new();
            for (n, delta) in case.sibling_deltas.iter().enumerate() {
                let sibling = landing_commit(case.task_id, &format!("sib{n}_{}", case.task_id));
                git.set_diff_changed_paths(
                    "main",
                    &sibling.sha,
                    delta.iter().map(|p| p.to_string()).collect(),
                );
                siblings.push(sibling);
            }
            git.set_log_grep("main", case.task_id, siblings.clone());
            for f in case.files {
                git.set_path_tracked_on("main", f, case.tracked);
            }
            let conn = seed_db();
            insert_task_completed_event(&conn, case.task_id);
            let findings = sweep_phantom_done(
                runs_db(conn),
                &git,
                swept_meta(case.task_id, "merged", &claimed, case.files),
            );
            (siblings, findings)
        };

        let (_, findings) = uncovered_sweep(&Case {
            task_id: "7110",
            files: &["crates/x/a.rs", "Cargo.lock"],
            primary: &["crates/x/a.rs"],
            sibling_deltas: &[&["Cargo.lock"]],
            tracked: true,
        });
        assert_eq!(
            verdict_of(&findings),
            (
                Severity::Low,
                "Cargo.lock-only divergence: every other metadata.files entry corroborates; \
                 main absorbed an unrelated lockfile change after this task merged"
                    .to_string(),
                vec![files_evidence(&["Cargo.lock"])],
            ),
            "Cargo.lock-only answers first"
        );

        let (siblings, findings) = uncovered_sweep(&Case {
            task_id: "7111",
            files: &["crates/x/a.rs", "crates/x/b.rs", "crates/x/c.rs"],
            primary: &["crates/x/a.rs"],
            sibling_deltas: &[
                &["crates/x/b.rs"],
                &["crates/y/unrelated.rs"],
                &["crates/x/c.rs"],
            ],
            tracked: true,
        });
        assert_eq!(
            verdict_of(&findings),
            (
                Severity::Low,
                "convergent fast-forward: claimed commit not reachable but sibling commit(s) \
                 on main cover every missing metadata.files entry"
                    .to_string(),
                vec![
                    cited(&siblings[0]),
                    cited(&siblings[2]),
                    files_evidence(&["crates/x/b.rs", "crates/x/c.rs"]),
                ],
            ),
            "siblings covering every uncovered entry answer second, citing contributors only"
        );

        let (siblings, findings) = uncovered_sweep(&Case {
            task_id: "7112",
            files: &["crates/x/a.rs", "crates/x/b.rs", "crates/x/c.rs"],
            primary: &["crates/x/a.rs"],
            sibling_deltas: &[&["crates/y/unrelated.rs"], &["crates/x/b.rs"]],
            tracked: true,
        });
        assert_eq!(
            verdict_of(&findings),
            (
                Severity::Low,
                "task-id-referencing commit reachable on main (not phantom-done); claimed \
                 commit unresolvable / diff unreliable — 1 metadata.files entries not \
                 confirmed in sibling diffs (task 7112)"
                    .to_string(),
                vec![cited(&siblings[1]), files_evidence(&["crates/x/c.rs"])],
            ),
            "siblings covering part of the uncovered set cite the contributors only"
        );

        let (siblings, findings) = uncovered_sweep(&Case {
            task_id: "7113",
            files: &["crates/x/a.rs", "crates/x/b.rs", "crates/x/c.rs"],
            primary: &["crates/x/a.rs"],
            sibling_deltas: &[&["crates/y/unrelated.rs"], &[]],
            tracked: true,
        });
        assert_eq!(
            verdict_of(&findings),
            (
                Severity::Low,
                "task-id-referencing commit reachable on main (not phantom-done); claimed \
                 commit unresolvable / diff unreliable — 2 metadata.files entries not \
                 confirmed in sibling diffs (task 7113)"
                    .to_string(),
                vec![
                    cited(&siblings[0]),
                    cited(&siblings[1]),
                    files_evidence(&["crates/x/b.rs", "crates/x/c.rs"]),
                ],
            ),
            "siblings covering nothing are all cited"
        );

        let (_, findings) = uncovered_sweep(&Case {
            task_id: "7114",
            files: &["crates/x/a.rs", "crates/x/b.rs", "crates/x/c.rs"],
            primary: &["crates/x/a.rs"],
            sibling_deltas: &[],
            tracked: true,
        });
        assert_eq!(
            verdict_of(&findings),
            (
                Severity::Low,
                "deliverable present on main (every metadata.files entry resolves to a tracked \
                 file or directory) but claimed provenance commit not reachable — \
                 stale-provenance, not phantom-done"
                    .to_string(),
                vec![files_evidence(&["crates/x/b.rs", "crates/x/c.rs"])],
            ),
            "deliverables tracked on main answer third, citing the uncovered entries"
        );

        let (_, findings) = uncovered_sweep(&Case {
            task_id: "7115",
            files: &["crates/x/a.rs", "crates/x/b.rs", "crates/x/c.rs"],
            primary: &["crates/x/a.rs"],
            sibling_deltas: &[],
            tracked: false,
        });
        assert_eq!(
            verdict_of(&findings),
            (
                Severity::High,
                DIFF_MISMATCH.to_string(),
                vec![files_evidence(&[
                    "crates/x/a.rs",
                    "crates/x/b.rs",
                    "crates/x/c.rs"
                ])],
            ),
            "no rescue answers: every declared entry absent from main is listed"
        );
    }

    /// Reproduces the defect PRD D12 names: a declared directory entry, with
    /// or without a trailing slash, that the claimed commit's own delta
    /// changed beneath was a High phantom-done, because the sweep matched
    /// declared entries against the delta by exact string equality.
    #[test]
    fn a_declared_directory_the_claimed_commit_changed_beneath_is_corroborated() {
        for (task_id, directory) in [("7120", "crates/x/feature/"), ("7121", "crates/x/feature")] {
            let claimed = format!("claimed_{task_id}");
            let conn = seed_db();
            insert_task_completed_event(&conn, task_id);
            let mut git = MockGitOps::new();
            git.set_diff_changed_paths(
                "main",
                &claimed,
                vec![
                    "crates/x/feature/a.rs".to_string(),
                    "crates/x/b.rs".to_string(),
                ],
            );

            let findings = sweep_phantom_done(
                runs_db(conn),
                &git,
                swept_meta(task_id, "merged", &claimed, &[directory, "crates/x/b.rs"]),
            );
            assert!(
                findings.is_empty(),
                "declared {directory:?} is covered by the claimed delta; got {findings:?}"
            );
        }
    }

    /// Reproduces the defect PRD D12 names on the sibling rescue: sibling
    /// deltas that changed files beneath a declared directory cover it, so
    /// the claim is a convergent fast-forward rather than the
    /// pure-reachability Low that leaves the directory unconfirmed.
    #[test]
    fn sibling_commits_covering_a_declared_directory_are_a_convergent_fast_forward() {
        let claimed = "claimed_7122";
        let conn = seed_db();
        insert_task_completed_event(&conn, "7122");
        let sibling = landing_commit("7122", "sib_7122");
        let mut git = MockGitOps::new();
        git.set_diff_changed_paths("main", claimed, vec![]);
        git.set_log_grep("main", "7122", vec![sibling.clone()]);
        git.set_diff_changed_paths(
            "main",
            &sibling.sha,
            vec!["crates/x/feature/a.rs".to_string()],
        );

        let findings = sweep_phantom_done(
            runs_db(conn),
            &git,
            swept_meta("7122", "merged", claimed, &["crates/x/feature/"]),
        );
        assert_eq!(
            verdict_of(&findings),
            (
                Severity::Low,
                "convergent fast-forward: claimed commit not reachable but sibling commit(s) \
                 on main cover every missing metadata.files entry"
                    .to_string(),
                vec![cited(&sibling), files_evidence(&["crates/x/feature/"])],
            )
        );
    }

    // -----------------------------------------------------------------------
    // An unanswerable runs.db is one run-level degradation, never per task
    // -----------------------------------------------------------------------

    fn assert_no_runs_db_finding(findings: &[Finding]) {
        for f in findings {
            assert_ne!(f.severity(), Severity::Medium, "no per-task Medium; got {f:?}");
            assert!(
                !f.detail().contains("runs.db unreadable"),
                "no per-task runs.db finding; got {f:?}"
            );
        }
    }

    #[test]
    fn an_unavailable_runs_db_yields_no_per_task_finding_and_one_degradation() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let absent = tmp.path().join("absent.db");
        let mut git = MockGitOps::new();
        let landed_a = landed_merged(&mut git, "8100");
        let landed_b = landed_merged(&mut git, "8101");
        git.set_diff_changed_paths("main", "stale_8102", vec![]);
        git.set_log_grep("main", "8102", vec![]);
        git.set_path_tracked_on("main", "crates/x/8102.rs", false);
        let unlanded = swept_meta("8102", "merged", "stale_8102", &["crates/x/8102.rs"]);

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(RunsDb::open(tmp.path(), Some(&absent)))
            .with_tasks(corpus(vec![landed_a, landed_b, unlanded]));
        let (findings, used) = p5_phantom_done::check(&ctx);

        assert_eq!(findings.len(), 1, "only the unlanded task; got {findings:?}");
        assert_eq!(findings[0].subject_key(), "8102");
        assert_eq!(findings[0].severity(), Severity::High);
        assert_eq!(
            findings[0].detail(),
            DIFF_MISMATCH,
            "the git-diff leg still runs without runs.db"
        );
        assert_no_runs_db_finding(&findings);
        assert!(
            matches!(
                runs_db_degraded(true, ctx.runs_db(), &used),
                Some(Degradation::SourceUnavailable { .. })
            ),
            "{used:?}"
        );
        assert!(!absent.exists(), "the handle must not create runs.db");
    }

    #[test]
    fn a_runs_db_query_that_fails_mid_run_yields_no_per_task_finding_and_one_degradation() {
        let mut git = MockGitOps::new();
        let landed_a = landed_merged(&mut git, "8200");
        let landed_b = landed_merged(&mut git, "8201");

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db_failing_every_query())
            .with_tasks(corpus(vec![landed_a, landed_b]));
        let (findings, used) = p5_phantom_done::check(&ctx);

        assert!(findings.is_empty(), "{findings:?}");
        match &used {
            DbUse::Failed { cause } => assert!(!cause.is_empty(), "the cause is named"),
            other => panic!("a failed query must report Failed; got {other:?}"),
        }
        assert!(
            matches!(
                runs_db_degraded(true, ctx.runs_db(), &used),
                Some(Degradation::QueryFailed { .. })
            ),
            "{used:?}"
        );
    }
}


} // mod p5
