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

use crate::common::schema::{runs_db, seed_db, insert_event, insert_task_completed_event};
use reify_audit::kind::{Kind, PdiagKind, PtodoKind, UnexaminedScope};
use reify_audit::task_rows::{DbUse, Degradation, RunsDb, runs_db_degraded};
use reify_audit::{
    AuditContext, ChangedSymbol, DeclSuppression, DoneProvenance, EvidenceRef, Finding, GitCommit,
    GitMethod, MockGitOps, MockJCodemunchOps, Pattern, PreDonePosture, Severity, Subject,
    TaskMetadata, p5_phantom_done,
};
use rusqlite::{Connection, OptionalExtension};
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

        let findings = p5_phantom_done::check(&ctx);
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

        let findings = p5_phantom_done::check(&ctx);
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

        let findings = p5_phantom_done::check(&ctx);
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

        let findings = p5_phantom_done::check(&ctx);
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

    /// Models the gitignored-metadata.files false-positive
    /// (`~/.claude/projects/-home-leo-src-reify/memory/project_steward_metadata_files_gitignore_falsepositive.md`):
    /// metadata.files contains a generated/gitignored path that "looks
    /// missing" because it's not committed. Even when corroboration is
    /// otherwise clean, flag a separate Severity::Medium finding so the
    /// user knows to strip the gitignored entry.
    #[test]
    fn gitignored_metadata_files_flagged() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "6000");

        let mut git = MockGitOps::new();
        // Corroboration is otherwise clean: diff covers BOTH files.
        git.set_diff_changed_paths(
            "main",
            "abc123",
            vec![
                "tree-sitter-reify/src/parser.c".to_string(),
                "real/file.rs".to_string(),
            ],
        );
        git.set_log_grep("main", "6000", vec![]);
        // The generated parser.c is gitignored; real source isn't.
        git.set_is_gitignored("tree-sitter-reify/src/parser.c", true);
        git.set_is_gitignored("real/file.rs", false);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "6000".to_string(),
            TaskMetadata {
                task_id: "6000".to_string(),
                status: "done".to_string(),
                files: vec![
                    "tree-sitter-reify/src/parser.c".to_string(),
                    "real/file.rs".to_string(),
                ],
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

        let findings = p5_phantom_done::check(&ctx);
        assert_eq!(
            findings.len(),
            1,
            "expected exactly one (gitignore) finding; got {:?}",
            findings
        );
        let f = &findings[0];
        assert_eq!(f.pattern(), Pattern::P5MetadataFilesGitignored);
        assert_eq!(f.severity(), Severity::Medium);
        assert_eq!(f.subject_key(), "6000");
        assert_eq!(f.kind(), Kind::P5MetadataFilesGitignored);
        assert_eq!(f.subject(), &Subject::Task("6000".to_string()));
        assert!(
            f.summary().to_lowercase().contains("gitignored"),
            "summary should mention gitignored entry; got {:?}",
            f.summary()
        );
        let metadata_files_evidence = f.evidence().iter().find_map(|e| match e {
            EvidenceRef::MetadataFiles { entries } => Some(entries),
            _ => None,
        });
        let entries = metadata_files_evidence.expect("MetadataFiles evidence present");
        assert!(
            entries.iter().any(|p| p == "tree-sitter-reify/src/parser.c"),
            "expected parser.c in MetadataFiles evidence; got {:?}",
            entries
        );
        assert!(
            !entries.iter().any(|p| p == "real/file.rs"),
            "real/file.rs is NOT gitignored — should not appear; got {:?}",
            entries
        );
    }

    /// A sweep's one batched gitignore probe is a prefetch, not the answer:
    /// when git refuses the batch, each declared path is still asked on its
    /// own, so a gitignored entry still earns its Medium.
    #[test]
    fn a_sweep_whose_batched_gitignore_probe_fails_still_answers_each_path() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "6001");

        let mut git = MockGitOps::new();
        git.set_diff_changed_paths(
            "main",
            "abc123",
            vec![
                "tree-sitter-reify/src/parser.c".to_string(),
                "real/file.rs".to_string(),
            ],
        );
        git.set_log_grep("main", "6001", vec![]);
        git.fail(GitMethod::IsGitignoredEach);
        git.set_is_gitignored("tree-sitter-reify/src/parser.c", true);

        let mut meta = pre_done_meta(
            "6001",
            "done",
            &["tree-sitter-reify/src/parser.c", "real/file.rs"],
        );
        meta.done_provenance = Some(DoneProvenance {
            kind: Some("merged".to_string()),
            commit: Some("abc123".to_string()),
            note: None,
        });
        let task_metadata = HashMap::from([("6001".to_string(), meta)]);

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check(&ctx);
        assert_eq!(findings.len(), 1, "expected the gitignore Medium alone; got {findings:?}");
        let f = &findings[0];
        assert_eq!(f.pattern(), Pattern::P5MetadataFilesGitignored);
        assert_eq!(f.severity(), Severity::Medium);
        assert_eq!(
            f.evidence(),
            &[EvidenceRef::MetadataFiles {
                entries: vec!["tree-sitter-reify/src/parser.c".to_string()],
            }],
        );
    }

    /// Pins both clauses of the production query (sourced from
    /// `p5_phantom_done::PRODUCTION_QUERY`) against the seeded `RUNS_DB_SCHEMA`.
    ///
    /// Three assertions together enforce the full contract:
    /// 1. **Positive case** — `('test-task', 'task_completed')` row → `Some(1)`.
    ///    Confirms the query prepares and executes against the seeded schema.
    /// 2. **Negative-case 1** — querying for `'missing-task'` → `None`.
    ///    Pins `task_id = ?`: no row exists with that task_id, so the bind
    ///    parameter must be enforced.
    /// 3. **Negative-case 2** — querying for `'other-task'` (which has a
    ///    `'task_started'` row) → `None`.  Pins `AND event_type = 'task_completed'`:
    ///    if that clause is dropped, the query matches the `task_started` row and
    ///    returns `Some(1)`, failing this assertion.
    ///
    /// Fails if the schema or the query string drift apart (column rename, type
    /// swap, query rewrite). Column additions do not fail this test (they'd be
    /// caught by future detectors' own tests when they add the columns they need).
    #[test]
    fn runs_db_schema_pin() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "test-task");
        // Also seed a row with a different task_id AND a different event_type
        // ('task_started'). This is the control row for the event_type-filter
        // assertion below.
        insert_event(&conn, "other-task", "task_started");

        let mut stmt = conn
            .prepare(p5_phantom_done::PRODUCTION_QUERY)
            .expect("production query must prepare against seeded schema");
        let found: Option<i64> = stmt
            .query_row(["test-task"], |r| r.get(0))
            .optional()
            .expect("query_row");
        assert_eq!(found, Some(1));

        // Negative-case 1 — task_id bind parameter:
        // 'missing-task' has no row at all, so the query returns None regardless
        // of event_type.  Pins `task_id = ?`.
        let not_found: Option<i64> = stmt
            .query_row(["missing-task"], |r| r.get(0))
            .optional()
            .expect("query_row negative case");
        assert_eq!(not_found, None);

        // Negative-case 2 — event_type filter:
        // 'other-task' has a row, but its event_type is 'task_started', not
        // 'task_completed'.  The query must return None, confirming
        // `AND event_type = 'task_completed'` is enforced.  If that clause is
        // dropped from PRODUCTION_QUERY, the unfiltered query matches the
        // 'task_started' row and returns Some(1), failing this assertion.
        let other_event_type: Option<i64> = stmt
            .query_row(["other-task"], |r| r.get(0))
            .optional()
            .expect("query_row event_type filter case");
        assert_eq!(other_event_type, None);
    }

    /// Schema pin for the sweep's batched runs.db query, held to the seeded
    /// schema the way `runs_db_schema_pin` holds `PRODUCTION_QUERY`: it must
    /// list each task with a `task_completed` event exactly once, and nothing
    /// else — not a task with only another event type, and not a NULL id.
    #[test]
    fn runs_db_completed_tasks_query_pin() {
        let conn = seed_db();
        insert_task_completed_event(&conn, "a");
        insert_task_completed_event(&conn, "a");
        insert_task_completed_event(&conn, "b");
        insert_event(&conn, "c", "task_started");
        conn.execute(
            "INSERT INTO events (task_id, event_type) VALUES (NULL, 'task_completed')",
            [],
        )
        .expect("insert a NULL-id event");

        let mut stmt = conn
            .prepare(p5_phantom_done::PRODUCTION_COMPLETED_TASKS_QUERY)
            .expect("the batched query must prepare against the seeded schema");
        let rows: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .expect("query_map")
            .collect::<Result<_, _>>()
            .expect("every row decodes as a task id");
        let completed: std::collections::HashSet<String> = rows.iter().cloned().collect();
        assert_eq!(rows.len(), completed.len(), "each task is listed once; got {rows:?}");
        assert_eq!(
            completed,
            ["a", "b"].map(str::to_string).into_iter().collect(),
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

        let findings = p5_phantom_done::check(&ctx);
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

    /// `check_pre_done` is the entry point for the eventual D-1 dark-factory
    /// hook (see `f-infra-design.md` §11). It must scope to a single task_id
    /// even when other phantom-done tasks coexist in `task_metadata`.
    #[test]
    fn check_pre_done_filters_to_single_task() {
        let conn = seed_db();
        // Phantom-done task 5000 (task-3242 shape).
        insert_task_completed_event(&conn, "5000");
        // Clean done task 5001 (happy-path shape).
        insert_task_completed_event(&conn, "5001");

        let mut git = MockGitOps::new();
        // Task 5000: claimed commit's diff doesn't cover the metadata file.
        git.set_diff_changed_paths(
            "main",
            "phantom_sha",
            vec!["docs/unrelated.md".to_string()],
        );
        git.set_log_grep("main", "5000", vec![]);
        // Task 5001: claimed commit's diff covers the metadata file cleanly.
        git.set_diff_changed_paths(
            "main",
            "clean_sha",
            vec!["crates/x/clean.rs".to_string()],
        );
        git.set_log_grep("main", "5001", vec![]);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "5000".to_string(),
            TaskMetadata {
                task_id: "5000".to_string(),
                status: "done".to_string(),
                files: vec!["crates/reify-shell-extract/src/pruning.rs".to_string()],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("phantom_sha".to_string()),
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
        task_metadata.insert(
            "5001".to_string(),
            TaskMetadata {
                task_id: "5001".to_string(),
                status: "done".to_string(),
                files: vec!["crates/x/clean.rs".to_string()],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("clean_sha".to_string()),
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

        // Sanity: full check returns the single phantom finding.
        let all = p5_phantom_done::check(&ctx);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].subject_key(), "5000");

        // Scoped to "5000" → returns the phantom finding.
        let phantom_only = p5_phantom_done::check_pre_done(&ctx, "5000");
        assert_eq!(
            phantom_only.len(),
            1,
            "check_pre_done(5000) should return only 5000's finding; got {:?}",
            phantom_only
        );
        assert_eq!(phantom_only[0].subject_key(), "5000");
        assert_eq!(phantom_only[0].severity(), Severity::High);

        // Scoped to "5001" (clean) → returns empty.
        let clean_only = p5_phantom_done::check_pre_done(&ctx, "5001");
        assert!(
            clean_only.is_empty(),
            "check_pre_done(5001) should be empty; got {:?}",
            clean_only
        );
    }

    /// Pins the structural-equivalence contract that `check_pre_done(ctx, id)`
    /// and `check(ctx)` with `target_task_id = Some(id)` must produce identical
    /// findings for the same single-task scenario — the property the `check_task`
    /// helper extraction enforces by construction. Without this pin, a future
    /// per-task pass added to only one of the two call sites could silently drift.
    ///
    /// Task 5001 is deliberately set up as a *second* phantom-done case so that
    /// the `target_task_id` filter is genuinely load-bearing: without the filter,
    /// `scoped_findings` would contain both 5000 and 5001. The assertion that
    /// `scoped_findings.len() == 1` therefore validates both equivalence *and*
    /// that the target filter actually excludes 5001.
    ///
    /// This test passes today (before/after the refactor) because both call sites
    /// already implement equivalent logic; it future-proofs against drift if one
    /// site grows a new pass that the other forgets. It also fills a real coverage
    /// gap: no existing test exercises a context built with `.targeting(..)`.
    #[test]
    fn check_pre_done_equivalent_to_scoped_check() {
        // One seeded runs.db per context, each holding the same events.
        let seeded = || {
            let conn = seed_db();
            // Phantom-done task 5000 — same shape as check_pre_done_filters_to_single_task.
            insert_task_completed_event(&conn, "5000");
            // Phantom-done task 5001 — deliberately a second phantom so the target filter
            // is load-bearing (without it scoped_findings would contain both 5000 and 5001).
            insert_task_completed_event(&conn, "5001");
            runs_db(conn)
        };

        let mut git = MockGitOps::new();
        // Task 5000: claimed commit's diff doesn't cover the metadata file.
        git.set_diff_changed_paths(
            "main",
            "phantom_sha",
            vec!["docs/unrelated.md".to_string()],
        );
        git.set_log_grep("main", "5000", vec![]);
        // Task 5001: second phantom-done case — diff does NOT cover its metadata
        // file. This makes the target_task_id filter load-bearing: without it,
        // scoped_findings would contain both 5000 and 5001.
        git.set_diff_changed_paths(
            "main",
            "clean_sha",
            vec!["docs/unrelated2.md".to_string()],
        );
        git.set_log_grep("main", "5001", vec![]);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "5000".to_string(),
            TaskMetadata {
                task_id: "5000".to_string(),
                status: "done".to_string(),
                files: vec!["crates/reify-shell-extract/src/pruning.rs".to_string()],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("phantom_sha".to_string()),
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
        task_metadata.insert(
            "5001".to_string(),
            TaskMetadata {
                task_id: "5001".to_string(),
                status: "done".to_string(),
                files: vec!["crates/x/clean.rs".to_string()],
                done_provenance: Some(DoneProvenance {
                    kind: Some("merged".to_string()),
                    commit: Some("clean_sha".to_string()),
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

        // ctx_a: no target filter — passed to check_pre_done with explicit task_id.
        let ctx_a = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(seeded())
            .with_tasks(task_metadata.clone());

        // ctx_b: scoped to task 5000 — passed to check (the periodic-sweep entry point).
        let ctx_b = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(seeded())
            .with_tasks(task_metadata)
            .targeting("5000");

        let pre_done_findings = p5_phantom_done::check_pre_done(&ctx_a, "5000");
        let scoped_findings = p5_phantom_done::check(&ctx_b);

        // Both paths must agree on finding count for task 5000.
        assert_eq!(
            pre_done_findings.len(),
            scoped_findings.len(),
            "check_pre_done and scoped check must return the same number of findings; \
             pre_done={:?}, scoped={:?}",
            pre_done_findings,
            scoped_findings
        );
        assert_eq!(
            pre_done_findings.len(),
            1,
            "expected exactly one phantom-done finding; got {:?}",
            pre_done_findings
        );

        // Full Finding equality — `Finding` derives `PartialEq`, so all fields
        // (task_id, severity, pattern, summary, evidence) are covered. Any
        // future field added to `Finding` is automatically included in this pin;
        // field-by-field comparisons would silently miss newly added fields.
        assert_eq!(pre_done_findings, scoped_findings);
    }

    /// A `TaskMetadata` in the exact state the D-1 pre-done hook observes:
    /// pre-transition `status`, and `done_provenance: None` because the
    /// interceptor has not written it yet.
    fn pre_done_meta(task_id: &str, status: &str, files: &[&str]) -> TaskMetadata {
        TaskMetadata {
            task_id: task_id.to_string(),
            status: status.to_string(),
            files: files.iter().map(|s| s.to_string()).collect(),
            done_provenance: None,
            title: format!("Task {}", task_id),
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

    /// A gitignored `metadata.files` entry must never refuse a done-flip.
    ///
    /// A gitignored path can never resolve on main *by construction*, so
    /// letting it block a fail-closed state transition is a guaranteed false
    /// positive (memory:
    /// `project_steward_metadata_files_gitignore_falsepositive.md`). The
    /// gitignored aspect already has its own dedicated breadcrumb — the
    /// `P5MetadataFilesGitignored` Medium from `check_gitignored` — which is
    /// the correct channel for it.
    ///
    /// Note the deliberate divergence from the SWEEP, which does NOT exclude
    /// gitignored entries from `genuinely_absent` (see the comment above the
    /// deliverable-presence rescue in `p5_phantom_done.rs`). The gate diverges
    /// on purpose: refusing a state transition is a far costlier error than a
    /// Low sweep finding.
    #[test]
    fn pre_done_gate_does_not_refuse_on_gitignored_entry() {
        let conn = seed_db();

        let mut git = MockGitOps::new();
        git.set_path_tracked_on("main", "crates/reify-audit/src/lib.rs", true);
        git.set_is_gitignored("target/debug/generated.rs", true);
        // `path_tracked_on` for the gitignored path stays at its `false`
        // default — a build artefact is never tracked on main.

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "6345G".to_string(),
            pre_done_meta(
                "6345G",
                "in-progress",
                &["crates/reify-audit/src/lib.rs", "target/debug/generated.rs"],
            ),
        );

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345G");

        let highs: Vec<&Finding> =
            findings.iter().filter(|f| f.severity() == Severity::High).collect();
        assert!(
            highs.is_empty(),
            "a gitignored metadata.files entry must not refuse the done-flip; got {:?}",
            highs
        );
        assert_eq!(
            findings.len(),
            1,
            "expected exactly the gitignored breadcrumb; got {:?}",
            findings
        );
        assert_eq!(findings[0].pattern(), Pattern::P5MetadataFilesGitignored);
        assert_eq!(findings[0].severity(), Severity::Medium);
    }

    /// The ALL-gitignored declared set must reach `check_pre_done_landing`'s
    /// `declared.is_empty()` early return, not the `absent.is_empty()` one.
    ///
    /// `cli-invocation.md` promises the gate "never refuses" on "a list
    /// consisting solely of gitignored entries", and the code implements that
    /// by `retain`-ing the gitignored subset away FIRST and returning on the
    /// resulting empty set. The sibling test
    /// `pre_done_gate_does_not_refuse_on_gitignored_entry` mixes one gitignored
    /// entry with one tracked-on-main entry, so it exits through the LATER
    /// `absent.is_empty()` leg and leaves the promised branch unexecuted — a
    /// refactor that moved the gitignored filter after the tracked-on-main
    /// filter would keep it green while refusing every all-gitignored flip.
    ///
    /// Here the single declared entry is gitignored AND not tracked on main
    /// (the `path_tracked_on` default), so only the first return can produce
    /// the empty result.
    #[test]
    fn pre_done_gate_does_not_refuse_when_every_entry_is_gitignored() {
        let conn = seed_db();

        let mut git = MockGitOps::new();
        git.set_is_gitignored("target/debug/generated.rs", true);
        // `path_tracked_on` stays false and `is_ancestor("main", "main")` stays
        // false: if control ever reached the refusal road, the MAIN_BASE probe
        // would fire and this test would see an advisory Low — so a green run
        // proves the gitignored filter ran FIRST.

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "6345GALL".to_string(),
            pre_done_meta("6345GALL", "in-progress", &["target/debug/generated.rs"]),
        );

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345GALL");

        assert!(
            findings.iter().all(|f| f.pattern() != Pattern::P5PhantomDone),
            "a declared set consisting solely of gitignored entries must never \
             produce a pre-done refusal at ANY severity; got {:?}",
            findings
        );
        assert_eq!(
            findings.len(),
            1,
            "expected exactly the gitignored breadcrumb; got {:?}",
            findings
        );
        assert_eq!(findings[0].pattern(), Pattern::P5MetadataFilesGitignored);
        assert_eq!(findings[0].severity(), Severity::Medium);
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

        let findings = p5_phantom_done::check(&ctx);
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
            p5_phantom_done::check(&ctx)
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

        let findings = p5_phantom_done::check(&ctx);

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

    /// The pre-done gate must accept a task whose deliverable was DELETED (or
    /// renamed away) by its landing commit.
    ///
    /// This is why defects 1 and 2 had to land together. A removed file has
    /// `path_tracked_on(main, p) == false`, so the tracked-on-main leg alone
    /// would refuse every removal/refactor task. Only the landing commit's own
    /// delta (`<merge>^1..<merge>`) shows a deletion — `main..<merge>` can
    /// never show it, because a path absent from both trees is not in a
    /// two-point diff at all.
    ///
    /// Case (b) pins that the rescue NARROWS the gate rather than defeating
    /// it: a landing commit that touched something else entirely is not
    /// evidence that this task's deliverable landed.
    #[test]
    fn pre_done_gate_accepts_deletion_task_via_landing_commit() {
        let conn = seed_db();

        let mut git = MockGitOps::new();

        // The repo-health probe: `is_ancestor(main, main)` is exit-0 iff `main`
        // resolves. A pre-done refusal is only allowed to fire on a healthy
        // repo — without this the gate reports an advisory Low ("git degraded")
        // instead, which is exactly the fail-safe that keeps an infra hiccup
        // from blocking a legitimate done-flip.
        git.set_is_ancestor("main", "main", true);

        // (a) the deletion task — its landing commit removed the declared file.
        git.set_log_grep(
            "main",
            "6345D",
            vec![GitCommit {
                sha: "mergesha".to_string(),
                subject: "Merge task/6345D into main".to_string(),
            }],
        );
        git.set_is_ancestor("mergesha", "main", true);
        git.set_changed_paths_in_commit(
            "mergesha",
            vec!["crates/reify-x/src/removed.rs".to_string()],
        );

        // (b) same shape, but the landing commit's delta covers an unrelated
        // path only — no evidence this task's deliverable landed.
        git.set_log_grep(
            "main",
            "6345E",
            vec![GitCommit {
                sha: "mergeshaE".to_string(),
                subject: "Merge task/6345E into main".to_string(),
            }],
        );
        git.set_is_ancestor("mergeshaE", "main", true);
        git.set_changed_paths_in_commit(
            "mergeshaE",
            vec!["crates/reify-other/src/something_else.rs".to_string()],
        );

        // `path_tracked_on` stays at its `false` default for both declared
        // files — that is the whole point: the file is gone from main.

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "6345D".to_string(),
            pre_done_meta("6345D", "review", &["crates/reify-x/src/removed.rs"]),
        );
        task_metadata.insert(
            "6345E".to_string(),
            pre_done_meta("6345E", "review", &["crates/reify-x/src/never_landed.rs"]),
        );

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        // (a) must PASS the gate.
        let findings = p5_phantom_done::check_pre_done(&ctx, "6345D");
        assert!(
            findings.is_empty(),
            "a task whose landing commit DELETED its declared file must pass the \
             pre-done gate — path_tracked_on is false by construction for a removal; \
             got {:?}",
            findings
        );

        // (b) must still be REFUSED.
        let findings = p5_phantom_done::check_pre_done(&ctx, "6345E");
        assert_eq!(
            findings.len(),
            1,
            "expected exactly one refusal for 6345E; got {:?}",
            findings
        );
        assert_eq!(findings[0].pattern(), Pattern::P5PhantomDone);
        assert_eq!(
            findings[0].severity(),
            Severity::High,
            "a landing commit that touched something else entirely must not rescue \
             an absent deliverable; got {:?}",
            findings[0]
        );
        assert!(
            findings[0].evidence().iter().any(|e| matches!(
                e,
                EvidenceRef::MetadataFiles { entries }
                    if entries == &vec!["crates/reify-x/src/never_landed.rs".to_string()]
            )),
            "the refusal must cite the still-absent entry; got {:?}",
            findings[0].evidence()
        );
    }

    /// The deletion rescue must be DIRECTORY-aware, mirroring `path_tracked_on`.
    ///
    /// `git ls-tree main -- <dir>` resolves a directory entry, so a
    /// `metadata.files` entry may legitimately name a directory. A
    /// `--name-only` delta, by contrast, lists the individual files beneath it
    /// and never the directory itself — so matching the delta by exact string
    /// equality refuses a task whose declared DIRECTORY was removed or renamed
    /// away by its own landing commit, even though the removal is right there
    /// in the delta.
    ///
    /// Case (b) pins that the prefix match is anchored: a sibling directory
    /// with a shared textual prefix (`crates/reify-x/src/gone_too/`) must not
    /// satisfy a declared `crates/reify-x/src/gone` entry.
    ///
    /// Case (c) is the same directory written WITH a trailing slash —
    /// `metadata.files` is hand-authored and nothing normalises it. Without
    /// trimming, the anchor check indexes the byte after the slash and can
    /// never see a `/`, so the entry stays absent and the flip is refused for
    /// work that did land. The healthy `path_tracked_on` leg cannot mask it:
    /// `git ls-tree main -- <dir>/` is equally empty once the directory is
    /// gone from main.
    #[test]
    fn pre_done_gate_accepts_deleted_directory_entry_via_landing_commit() {
        let conn = seed_db();

        let mut git = MockGitOps::new();
        git.set_is_ancestor("main", "main", true);

        // (a) the declared entry is a DIRECTORY the landing commit removed;
        // the delta lists the files that were under it.
        git.set_log_grep(
            "main",
            "6345DIR",
            vec![GitCommit {
                sha: "dirmerge".to_string(),
                subject: "Merge task/6345DIR into main".to_string(),
            }],
        );
        git.set_is_ancestor("dirmerge", "main", true);
        git.set_changed_paths_in_commit(
            "dirmerge",
            vec![
                "crates/reify-x/src/gone/mod.rs".to_string(),
                "crates/reify-x/src/gone/inner/impl.rs".to_string(),
            ],
        );

        // (b) the delta only touches a DIFFERENT directory that happens to
        // share a textual prefix with the declared one.
        git.set_log_grep(
            "main",
            "6345PFX",
            vec![GitCommit {
                sha: "pfxmerge".to_string(),
                subject: "Merge task/6345PFX into main".to_string(),
            }],
        );
        git.set_is_ancestor("pfxmerge", "main", true);
        git.set_changed_paths_in_commit(
            "pfxmerge",
            vec!["crates/reify-x/src/gone_too/mod.rs".to_string()],
        );

        // (c) the SAME removed directory as (a), but declared with a trailing
        // slash — the form `metadata.files` may legitimately carry.
        git.set_log_grep(
            "main",
            "6345SLASH",
            vec![GitCommit {
                sha: "slashmerge".to_string(),
                subject: "Merge task/6345SLASH into main".to_string(),
            }],
        );
        git.set_is_ancestor("slashmerge", "main", true);
        git.set_changed_paths_in_commit(
            "slashmerge",
            vec!["crates/reify-x/src/gone/mod.rs".to_string()],
        );

        // `path_tracked_on` stays false for both declared entries — the
        // directory is gone from main, which is the whole premise.

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "6345DIR".to_string(),
            pre_done_meta("6345DIR", "review", &["crates/reify-x/src/gone"]),
        );
        task_metadata.insert(
            "6345PFX".to_string(),
            pre_done_meta("6345PFX", "review", &["crates/reify-x/src/gone"]),
        );
        task_metadata.insert(
            "6345SLASH".to_string(),
            pre_done_meta("6345SLASH", "review", &["crates/reify-x/src/gone/"]),
        );

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345DIR");
        assert!(
            findings.is_empty(),
            "a declared DIRECTORY removed by the task's own landing commit must pass \
             the pre-done gate — the delta lists the files beneath it, never the \
             directory itself; got {:?}",
            findings
        );

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345PFX");
        assert_eq!(
            findings.len(),
            1,
            "a sibling directory sharing a textual prefix must not satisfy the \
             declared entry — the prefix match must be anchored at a `/`; got {:?}",
            findings
        );
        assert_eq!(findings[0].severity(), Severity::High);

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345SLASH");
        assert!(
            findings.is_empty(),
            "a declared directory written WITH a trailing slash must behave exactly \
             like the un-slashed form — the trailing separator is not evidence that \
             the work failed to land; got {:?}",
            findings
        );
    }

    /// A pre-done refusal must rest on evidence actually gathered.
    ///
    /// Every git leg in this crate fail-safes to `false`/empty on error. In the
    /// SWEEP that converges on "no finding"; on the pre-done path it converges
    /// on a High that BLOCKS a state transition, so an infra hiccup would be
    /// indistinguishable from a genuine phantom-done. The `MAIN_BASE` probe
    /// inverts that: with git degraded the finding is still emitted (visible)
    /// but as an advisory Low, which cannot block the flip.
    #[test]
    fn pre_done_gate_degraded_git_downgrades_to_advisory_low() {
        let conn = seed_db();

        // Nothing is set on the mock at all: every git call fail-safes exactly
        // as `RealGitOps` does when the repo/ref/binary is unavailable, and
        // `is_ancestor("main", "main")` is false — the probe's failure signal.
        let git = MockGitOps::new();

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "6345INFRA".to_string(),
            pre_done_meta("6345INFRA", "review", &["crates/reify-x/src/thing.rs"]),
        );

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345INFRA");
        assert_eq!(
            findings.len(),
            1,
            "the degraded-git case must still be VISIBLE, not silent; got {:?}",
            findings
        );
        assert_eq!(findings[0].pattern(), Pattern::P5PhantomDone);
        assert_eq!(
            findings[0].severity(),
            Severity::Low,
            "a refusal built on a git failure must not block a done-flip; got {:?}",
            findings[0]
        );
        assert!(
            findings[0].summary().contains("[advisory"),
            "the downgrade reason must be legible in the summary; got {:?}",
            findings[0].summary()
        );
    }

    /// A PER-CALL `git ls-tree` failure must not manufacture a refusal.
    ///
    /// The whole-repo `MAIN_BASE` probe is not sufficient on its own: it
    /// cannot distinguish a per-call git failure from a genuine observation.
    /// `path_tracked_on` fail-safes to `false` on ANY `ls-tree` error
    /// (unreadable pack, fd exhaustion under orchestrator load, index
    /// contention), so with `main` still resolving, one transient failure plus
    /// an empty `log_grep` yielded a BLOCKING High against a legitimate
    /// done-flip — the exact fail-safe inversion the guards exist to close.
    ///
    /// The control task in the same fixture is byte-identical except that git
    /// ANSWERS "not tracked" instead of failing, and must still be refused at
    /// High — so this test cannot pass by simply muting the gate.
    #[test]
    fn pre_done_gate_ls_tree_failure_downgrades_to_advisory_low() {
        let conn = seed_db();

        let mut git = MockGitOps::new();
        // The repo is HEALTHY: `main` resolves, so the MAIN_BASE probe passes
        // and cannot be what downgrades the finding.
        git.set_is_ancestor("main", "main", true);

        // (a) git FAILED for the declared entry — the question is unanswered.
        git.set_path_tracked_on_error(
            "main",
            "crates/reify-x/src/flaky.rs",
            "git exited Some(128): fatal: unable to read tree",
        );
        git.set_log_grep("main", "6345LSERR", vec![]);

        // (b) control: git ANSWERED "not tracked" for an identical-shaped task.
        git.set_path_tracked_on("main", "crates/reify-x/src/absent.rs", false);
        git.set_log_grep("main", "6345LSOK", vec![]);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "6345LSERR".to_string(),
            pre_done_meta("6345LSERR", "review", &["crates/reify-x/src/flaky.rs"]),
        );
        task_metadata.insert(
            "6345LSOK".to_string(),
            pre_done_meta("6345LSOK", "review", &["crates/reify-x/src/absent.rs"]),
        );

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345LSERR");
        assert_eq!(
            findings.len(),
            1,
            "a degraded ls-tree must stay VISIBLE, not silent; got {:?}",
            findings
        );
        assert_eq!(
            findings[0].severity(),
            Severity::Low,
            "a refusal resting on an ls-tree that FAILED must not block a done-flip \
             — `false` from a failed `git ls-tree` is not evidence of absence; \
             got {:?}",
            findings[0]
        );
        assert!(
            findings[0].summary().contains("[advisory")
                && findings[0].summary().contains("ls-tree"),
            "the failing seam must be named in the summary so an operator can \
             re-check it by hand; got {:?}",
            findings[0].summary()
        );

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345LSOK");
        assert_eq!(findings.len(), 1, "expected one refusal; got {:?}", findings);
        assert_eq!(
            findings[0].severity(),
            Severity::High,
            "git ANSWERING \"not tracked\" is evidence and must still refuse — \
             otherwise the fix above has merely muted the gate; got {:?}",
            findings[0]
        );
    }

    /// The refusal's severity is the posture the context carries: the default
    /// and `Refuse` block at High, `WarnOnly` labels the same refusal and
    /// downgrades it to Low.
    #[test]
    fn pre_done_gate_posture_sets_the_refusal_severity() {
        let mut git = MockGitOps::new();
        git.set_is_ancestor("main", "main", true);
        git.set_path_tracked_on("main", "crates/reify-x/src/absent.rs", false);
        git.set_log_grep("main", "6345POSTURE", vec![]);
        let jc = MockJCodemunchOps::new();
        let context = || {
            let task_metadata = HashMap::from([(
                "6345POSTURE".to_string(),
                pre_done_meta("6345POSTURE", "review", &["crates/reify-x/src/absent.rs"]),
            )]);
            AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
                .with_runs_db(runs_db(seed_db()))
                .with_tasks(task_metadata)
        };

        let cases = [
            ("default", context(), Severity::High, "pre-done gate:"),
            (
                "Refuse",
                context().with_pre_done_posture(PreDonePosture::Refuse),
                Severity::High,
                "pre-done gate:",
            ),
            (
                "WarnOnly",
                context().with_pre_done_posture(PreDonePosture::WarnOnly),
                Severity::Low,
                "[warn-only] pre-done gate:",
            ),
        ];
        for (label, ctx, severity, summary_prefix) in cases {
            let findings = p5_phantom_done::check_pre_done(&ctx, "6345POSTURE");
            assert_eq!(findings.len(), 1, "{label}: expected one refusal; got {findings:?}");
            assert_eq!(findings[0].pattern(), Pattern::P5PhantomDone, "{label}");
            assert_eq!(findings[0].severity(), severity, "{label}: got {:?}", findings[0]);
            assert!(
                findings[0].summary().starts_with(summary_prefix),
                "{label}: summary must start with {summary_prefix:?}; got {:?}",
                findings[0].summary()
            );
        }
    }

    /// An advisory reason outranks the posture: a refusal resting on degraded
    /// git is labelled with the advisory, never with `[warn-only]`.
    #[test]
    fn pre_done_gate_advisory_reason_outranks_warn_only_posture() {
        let git = MockGitOps::new();
        let task_metadata = HashMap::from([(
            "6345ADVWO".to_string(),
            pre_done_meta("6345ADVWO", "review", &["crates/reify-x/src/thing.rs"]),
        )]);
        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(seed_db()))
            .with_tasks(task_metadata)
            .with_pre_done_posture(PreDonePosture::WarnOnly);

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345ADVWO");
        assert_eq!(findings.len(), 1, "expected one refusal; got {findings:?}");
        assert_eq!(findings[0].severity(), Severity::Low, "got {:?}", findings[0]);
        assert!(
            findings[0].summary().contains("[advisory")
                && !findings[0].summary().contains("[warn-only]"),
            "the advisory label must win over the posture's; got {:?}",
            findings[0].summary()
        );
    }

    /// The posture governs the pre-done refusal only: a sweep High stays High
    /// under `WarnOnly`.
    #[test]
    fn warn_only_posture_does_not_mute_a_sweep_high() {
        let mut git = MockGitOps::new();
        git.set_is_ancestor("reaped_7001", "main", false);
        git.set_log_grep("main", "7001", vec![]);
        let meta = swept_meta("7001", "merged", "reaped_7001", &["crates/x/a.rs"]);
        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(seed_db()))
            .with_tasks(HashMap::from([(meta.task_id.clone(), meta)]))
            .with_pre_done_posture(PreDonePosture::WarnOnly);

        let findings: Vec<Finding> = p5_phantom_done::check(&ctx)
            .into_iter()
            .filter(|f| f.pattern() == Pattern::P5PhantomDone)
            .collect();
        assert_eq!(findings.len(), 1, "expected one P5PhantomDone; got {findings:?}");
        assert_eq!(findings[0].severity(), Severity::High, "got {:?}", findings[0]);
        assert_eq!(findings[0].detail(), MERGED_NO_EVENT);
    }

    /// A `git log --grep` failure must not manufacture a refusal either.
    ///
    /// `log_grep` fail-safes to an empty vec, which empties the rescue
    /// candidate list — so a genuinely-absent declared entry that a landing
    /// commit WOULD have accounted for is refused because the search never
    /// ran. The control task differs only in that git answers "no matching
    /// commits" rather than failing, and must still be refused at High.
    #[test]
    fn pre_done_gate_log_grep_failure_downgrades_to_advisory_low() {
        let conn = seed_db();

        let mut git = MockGitOps::new();
        git.set_is_ancestor("main", "main", true);

        // Both tasks: git ANSWERS "not tracked on main" — genuine absence.
        git.set_path_tracked_on("main", "crates/reify-x/src/gone.rs", false);

        // (a) the rescue search itself failed.
        git.set_log_grep_error(
            "main",
            "6345LGERR",
            "git exited Some(128): fatal: bad revision 'main'",
        );
        // (b) control: the rescue search ran and matched nothing.
        git.set_log_grep("main", "6345LGOK", vec![]);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "6345LGERR".to_string(),
            pre_done_meta("6345LGERR", "review", &["crates/reify-x/src/gone.rs"]),
        );
        task_metadata.insert(
            "6345LGOK".to_string(),
            pre_done_meta("6345LGOK", "review", &["crates/reify-x/src/gone.rs"]),
        );

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345LGERR");
        assert_eq!(findings.len(), 1, "expected one finding; got {:?}", findings);
        assert_eq!(
            findings[0].severity(),
            Severity::Low,
            "an empty rescue candidate list produced by a FAILED `git log --grep` \
             is not evidence that no commit references the task; got {:?}",
            findings[0]
        );
        assert!(
            findings[0].summary().contains("[advisory")
                && findings[0].summary().contains("log --grep"),
            "the failing seam must be named in the summary; got {:?}",
            findings[0].summary()
        );

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345LGOK");
        assert_eq!(findings.len(), 1, "expected one refusal; got {:?}", findings);
        assert_eq!(
            findings[0].severity(),
            Severity::High,
            "a rescue search that RAN and matched nothing is evidence and must \
             still refuse; got {:?}",
            findings[0]
        );
    }

    /// A `git check-ignore` failure must not manufacture a blocking refusal
    /// either — the gitignore filter CONSTRUCTS the declared set.
    ///
    /// `check_task` subtracts the gitignored subset from `metadata.files` to
    /// build `declared`, so a `false` from a FAILED probe keeps the entry in
    /// the very set the refusal rests on. None of the other guards catch it:
    /// `main` still resolves, and `ls-tree` healthily answers "untracked" for a
    /// build artefact that genuinely is one, so a legitimate done-flip was
    /// refused at High on evidence this leg never gathered.
    ///
    /// The control task is byte-identical except that git ANSWERS "not
    /// ignored" rather than failing, and must still be refused at High — so
    /// this cannot pass by muting the gate.
    #[test]
    fn pre_done_gate_gitignore_probe_failure_downgrades_to_advisory_low() {
        let conn = seed_db();

        let mut git = MockGitOps::new();
        // The repo is HEALTHY: `main` resolves, so the MAIN_BASE probe passes
        // and cannot be what downgrades the finding.
        git.set_is_ancestor("main", "main", true);

        // (a) git FAILED the ignore probe — the question is unanswered.
        git.set_is_gitignored_error(
            "target/debug/flaky-generated.rs",
            "git check-ignore exited Some(129)",
        );
        git.set_path_tracked_on("main", "target/debug/flaky-generated.rs", false);
        git.set_log_grep("main", "6345GIERR", vec![]);

        // (b) control: git ANSWERED "not ignored" for an identical-shaped task.
        git.set_is_gitignored("target/debug/answered-generated.rs", false);
        git.set_path_tracked_on("main", "target/debug/answered-generated.rs", false);
        git.set_log_grep("main", "6345GIOK", vec![]);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "6345GIERR".to_string(),
            pre_done_meta("6345GIERR", "review", &["target/debug/flaky-generated.rs"]),
        );
        task_metadata.insert(
            "6345GIOK".to_string(),
            pre_done_meta(
                "6345GIOK",
                "review",
                &["target/debug/answered-generated.rs"],
            ),
        );

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345GIERR");
        assert_eq!(
            findings.len(),
            1,
            "a degraded ignore probe must stay VISIBLE, not silent, and must not \
             add a P5MetadataFilesGitignored Medium for a path never proved \
             ignored; got {:?}",
            findings
        );
        assert_eq!(
            findings[0].severity(),
            Severity::Low,
            "a refusal resting on a declared set built by a FAILED \
             `git check-ignore` must not block a done-flip; got {:?}",
            findings[0]
        );
        assert!(
            findings[0].summary().contains("[advisory")
                && findings[0].summary().contains("check-ignore"),
            "the failing seam must be named in the summary so an operator can \
             re-check it by hand; got {:?}",
            findings[0].summary()
        );

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345GIOK");
        assert_eq!(findings.len(), 1, "expected one refusal; got {:?}", findings);
        assert_eq!(
            findings[0].severity(),
            Severity::High,
            "git ANSWERING \"not ignored\" is evidence and must still refuse — \
             otherwise the fix above has merely muted the gate; got {:?}",
            findings[0]
        );
    }

    /// The other direction of the same seam: a degraded ignore probe must not
    /// MANUFACTURE a finding where a healthy run had none.
    ///
    /// Arming `degraded` only ever downgrades a refusal that already exists.
    /// A task whose declared entries are all accounted for on main never
    /// reaches a refusal at all, so a failed probe on it must stay invisible.
    #[test]
    fn pre_done_gate_gitignore_probe_failure_alone_emits_nothing() {
        let conn = seed_db();

        let mut git = MockGitOps::new();
        git.set_is_ancestor("main", "main", true);
        git.set_is_gitignored_error(
            "crates/reify-x/src/landed.rs",
            "git check-ignore exited Some(129)",
        );
        // git healthily answers: the deliverable IS on main.
        git.set_path_tracked_on("main", "crates/reify-x/src/landed.rs", true);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "6345GINONE".to_string(),
            pre_done_meta("6345GINONE", "review", &["crates/reify-x/src/landed.rs"]),
        );

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345GINONE");
        assert!(
            findings.is_empty(),
            "a failed ignore probe must not manufacture a finding for a task \
             whose deliverables are all tracked on main; got {:?}",
            findings
        );
    }

    /// The precision boundary of the downgrade: an unanswered entry disarms
    /// the gate only for a refusal that RESTS on it.
    ///
    /// `metadata.files` is task-wide, but a refusal rests on the entries that
    /// survive to `still_absent`. Here the unprobeable entry is the vendored
    /// generated file the ignore filter exists for — and `ls-tree` answers
    /// that it IS on main, so it clears before any refusal is built. The
    /// SECOND entry was answered on both legs (git says "not ignored", "not on
    /// main") and was never written at all: a genuine phantom-done whose
    /// evidence was fully gathered.
    ///
    /// Seeding the advisory channel task-globally emits that refusal as a
    /// non-blocking `Low`, so one unrelated probe failure would let the
    /// phantom-done flip through. The intended semantics — pinned here — is
    /// that entries git answered for keep their full blocking strength.
    ///
    /// The converse (the unanswered entry IS the one still absent, so the
    /// refusal downgrades) is pinned by
    /// `pre_done_gate_gitignore_probe_failure_downgrades_to_advisory_low`;
    /// together the two straddle the boundary.
    #[test]
    fn pre_done_gate_answered_absent_entry_still_blocks_despite_a_sibling_probe_failure() {
        let conn = seed_db();

        let mut git = MockGitOps::new();
        git.set_is_ancestor("main", "main", true);

        // Entry 1: git never answered whether it is ignored — but it is
        // demonstrably on main, so its ignore-status was never load-bearing.
        git.set_is_gitignored_error(
            "crates/reify-x/src/generated/parser.c",
            "git check-ignore failed: Resource temporarily unavailable",
        );
        git.set_path_tracked_on("main", "crates/reify-x/src/generated/parser.c", true);
        // Entry 2: git ANSWERED both questions about it. This is the entry the
        // refusal rests on.
        git.set_is_gitignored("crates/reify-x/src/never-landed.rs", false);
        git.set_path_tracked_on("main", "crates/reify-x/src/never-landed.rs", false);
        git.set_log_grep("main", "6345GIMIX", vec![]);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "6345GIMIX".to_string(),
            pre_done_meta(
                "6345GIMIX",
                "review",
                &[
                    "crates/reify-x/src/generated/parser.c",
                    "crates/reify-x/src/never-landed.rs",
                ],
            ),
        );

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345GIMIX");
        assert_eq!(findings.len(), 1, "expected one refusal; got {:?}", findings);
        assert_eq!(
            findings[0].severity(),
            Severity::High,
            "the refusal rests ONLY on an entry git answered for, so an              unanswered probe on a DIFFERENT entry must not disarm it; got {:?}",
            findings[0]
        );
    }

    /// A `log_grep`-derived sibling is an ancestor of `MAIN_BASE` by
    /// construction, so the pre-done scan must not fork to ask.
    ///
    /// `git log <MAIN_BASE> --grep=…` lists only commits REACHABLE FROM
    /// `MAIN_BASE` — the same relation `git merge-base --is-ancestor` tests,
    /// against the same ref in the same repo in the same process. Asking
    /// anyway doubled the per-sibling fork count on the one path that runs
    /// inside fused-memory's per-project write lock under a 30 s hard timeout:
    /// 2 × `PRE_DONE_SIBLING_SCAN_CAP` ≈ 5.7 s at the measured ~57 ms/fork.
    ///
    /// The fixture pins the priming directly rather than counting forks:
    /// `is_ancestor` for the sibling is LEFT at MockGitOps' `false` default,
    /// so only a primed cache can send `changed_paths_for_claim` down the
    /// `<commit>^1..<commit>` arm where the rescue evidence lives. Unprimed,
    /// it takes the degenerate `main..<sha>` arm, finds nothing, and refuses.
    ///
    /// The invariant is provable at THIS call site only, which is why the
    /// sweep's rescue leg still asks git.
    #[test]
    fn pre_done_gate_primes_ancestry_for_log_grep_siblings() {
        let conn = seed_db();

        let mut git = MockGitOps::new();
        // The repo-health probe keys on ("main", "main") — a different entry
        // from the sibling's, which stays deliberately unset.
        git.set_is_ancestor("main", "main", true);

        git.set_log_grep(
            "main",
            "6345PRIME",
            vec![GitCommit {
                sha: "primemerge".to_string(),
                subject: "Merge task/6345PRIME into main".to_string(),
            }],
        );
        // NOT set: `git.set_is_ancestor("primemerge", "main", true)`.
        git.set_changed_paths_in_commit(
            "primemerge",
            vec!["crates/reify-x/src/landed.rs".to_string()],
        );
        // The degenerate arm carries nothing, exactly as post-merge reality.
        git.set_diff_changed_paths("main", "primemerge", vec![]);

        // The declared file was removed by its own landing commit, so
        // `path_tracked_on` stays false and the rescue leg must decide.
        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "6345PRIME".to_string(),
            pre_done_meta("6345PRIME", "review", &["crates/reify-x/src/landed.rs"]),
        );

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345PRIME");
        assert!(
            findings.is_empty(),
            "a `log_grep`-derived sibling must be treated as an ancestor without \
             a `merge-base` fork — the reachability invariant makes the answer \
             `true` by construction; got {:?}",
            findings
        );
    }

    /// A sibling diff git did not give must not manufacture a blocking
    /// refusal: that sibling may be the very landing commit the rescue leg
    /// looks for. The control differs only in that git ANSWERS the sibling's
    /// diff, with a delta that does not cover the declared entry, and must
    /// still refuse at High.
    #[test]
    fn pre_done_gate_sibling_diff_failure_downgrades_to_advisory_low() {
        let gate = |fail_diff: bool| {
            let conn = seed_db();
            let mut git = MockGitOps::new();
            git.set_is_ancestor("main", "main", true);
            git.set_path_tracked_on("main", "crates/reify-x/src/gone.rs", false);
            git.set_log_grep(
                "main",
                "6345SDIFF",
                vec![GitCommit {
                    sha: "sdiffmerge".to_string(),
                    subject: "Merge task/6345SDIFF into main".to_string(),
                }],
            );
            git.set_changed_paths_in_commit(
                "sdiffmerge",
                vec!["crates/reify-x/src/unrelated.rs".to_string()],
            );
            if fail_diff {
                git.fail(GitMethod::ChangedPathsInCommit);
            }
            let mut task_metadata = HashMap::new();
            task_metadata.insert(
                "6345SDIFF".to_string(),
                pre_done_meta("6345SDIFF", "review", &["crates/reify-x/src/gone.rs"]),
            );
            let jc = MockJCodemunchOps::new();
            let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
                .with_runs_db(runs_db(conn))
                .with_tasks(task_metadata);
            p5_phantom_done::check_pre_done(&ctx, "6345SDIFF")
        };

        let findings = gate(true);
        assert_eq!(findings.len(), 1, "expected one finding; got {:?}", findings);
        assert_eq!(
            findings[0].severity(),
            Severity::Low,
            "a sibling whose diff git did not give was never inspected, so the \
             refusal rests on evidence this leg did not gather; got {:?}",
            findings[0]
        );
        assert!(
            findings[0].summary().contains("[advisory")
                && findings[0].summary().contains("diff errored for sibling sdiffmerge"),
            "the failing sibling must be named in the summary; got {:?}",
            findings[0].summary()
        );

        let findings = gate(false);
        assert_eq!(findings.len(), 1, "expected one refusal; got {:?}", findings);
        assert_eq!(
            findings[0].severity(),
            Severity::High,
            "a sibling diff git answered without the declared entry is evidence \
             and must still refuse; got {:?}",
            findings[0]
        );
    }

    /// A truncated sibling scan must not refuse: the corroborating commit may
    /// simply have been the one past the cap.
    ///
    /// `PRE_DONE_SIBLING_SCAN_CAP` bounds the scan so the hook cannot
    /// head-of-line block fused-memory's per-project write lock. Emitting a
    /// blocking High off a knowingly incomplete search inverts the crate's
    /// fail-safe direction, so truncation downgrades to an advisory Low.
    #[test]
    fn pre_done_gate_truncated_sibling_scan_downgrades_to_advisory_low() {
        let conn = seed_db();

        let mut git = MockGitOps::new();
        git.set_is_ancestor("main", "main", true);

        // More candidates than the cap, none of which cover the declared file.
        let siblings: Vec<GitCommit> = (0..80)
            .map(|i| GitCommit {
                sha: format!("sib{i}"),
                subject: format!("Merge task/6345CAP into main ({i})"),
            })
            .collect();
        for c in &siblings {
            git.set_is_ancestor(&c.sha, "main", true);
            git.set_changed_paths_in_commit(
                &c.sha,
                vec!["crates/reify-other/src/unrelated.rs".to_string()],
            );
        }
        git.set_log_grep("main", "6345CAP", siblings);

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "6345CAP".to_string(),
            pre_done_meta("6345CAP", "review", &["crates/reify-x/src/thing.rs"]),
        );

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345CAP");
        assert_eq!(findings.len(), 1, "expected one finding; got {:?}", findings);
        assert_eq!(
            findings[0].severity(),
            Severity::Low,
            "a refusal built on a scan truncated at the cap must be advisory, not \
             blocking — the corroborating commit may be the one never inspected; \
             got {:?}",
            findings[0]
        );
        assert!(
            findings[0].summary().contains("[advisory"),
            "the truncation must be legible in the summary; got {:?}",
            findings[0].summary()
        );
    }

    /// The digit-boundary filter must drop only DEMONSTRATED collisions, never
    /// a commit that references the task somewhere `log_grep` cannot show us.
    ///
    /// `git log --grep=<id>` matches the WHOLE commit message, but
    /// `LOG_GREP_FORMAT` (`%H%x09%s`) carries only the subject. So a commit
    /// citing the task only in its body arrives with a subject that does not
    /// mention the id at all — MEASURED on the live repo: `git log main
    /// --grep=6200` returns `1881ede9ac docs(6211): …` and `09de21ab8e Merge
    /// main into task/6211`. Dropping those would silently widen the collision
    /// filter into "reject every body-only reference", producing a false High
    /// in the sweep and a wrongful refusal at the gate.
    #[test]
    fn log_grep_rescue_keeps_body_only_reference() {
        let conn = seed_db();

        let mut git = MockGitOps::new();
        git.set_is_ancestor("main", "main", true);

        // The subject does not contain "6200" anywhere: git matched the body.
        git.set_log_grep(
            "main",
            "6200",
            vec![GitCommit {
                sha: "bodyonly".to_string(),
                subject: "docs(6211): record the pre-done hook contract".to_string(),
            }],
        );
        git.set_is_ancestor("bodyonly", "main", true);
        git.set_changed_paths_in_commit(
            "bodyonly",
            vec!["crates/reify-x/src/landed_then_removed.rs".to_string()],
        );

        let mut task_metadata = HashMap::new();
        task_metadata.insert(
            "6200".to_string(),
            pre_done_meta(
                "6200",
                "review",
                &["crates/reify-x/src/landed_then_removed.rs"],
            ),
        );

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db(conn))
            .with_tasks(task_metadata);

        let findings = p5_phantom_done::check_pre_done(&ctx, "6200");
        assert!(
            findings.is_empty(),
            "a log_grep hit whose subject does not mention the id at all matched on \
             the BODY, which LOG_GREP_FORMAT never returns — it must still count as \
             task-referencing; got {:?}",
            findings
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

        let findings = p5_phantom_done::check(&ctx);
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

        let findings = p5_phantom_done::check(&ctx);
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

        let findings = p5_phantom_done::check(&ctx);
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

        let findings = p5_phantom_done::check(&ctx);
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

        p5_phantom_done::check(&ctx)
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
            ("check", p5_phantom_done::check(&ctx)),
            ("check_pre_done", p5_phantom_done::check_pre_done(&ctx, "9355")),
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

        let findings = p5_phantom_done::check(&ctx);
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
        let pre_done = p5_phantom_done::check_pre_done(&ctx, "H1T1");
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

        let findings = p5_phantom_done::check(&ctx);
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

        let findings = p5_phantom_done::check(&ctx);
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
        let pre_done = p5_phantom_done::check_pre_done(&ctx, "H2T1");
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

        let findings = p5_phantom_done::check(&ctx);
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

        let findings = p5_phantom_done::check(&ctx);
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

        let findings = p5_phantom_done::check(&ctx);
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

        let findings = p5_phantom_done::check(&ctx);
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

        let findings = p5_phantom_done::check(&ctx);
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

        let findings = p5_phantom_done::check(&ctx);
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

        let findings = p5_phantom_done::check(&ctx);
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
        let all_findings = p5_phantom_done::check(&ctx);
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
        let pre_done_regr1 = p5_phantom_done::check_pre_done(&ctx, "REGR1");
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

        let findings = p5_phantom_done::check(&ctx);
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

        let findings = p5_phantom_done::check(&ctx);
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

        let findings = p5_phantom_done::check(&ctx);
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

    // -----------------------------------------------------------------------
    // The sweep's High verdicts rest on rescue-leg answers git actually gave
    // -----------------------------------------------------------------------

    const UNCORROBORATED: &str = "[uncorroborated: git failed — ";
    const MERGED_NO_EVENT: &str = "metadata.status=done but no task_completed event in runs.db";
    const DIFF_MISMATCH: &str = "metadata.files mismatch / commit not reachable from main";

    /// A done task with `kind` provenance claiming `commit`, as the sweep sees it.
    fn swept_meta(task_id: &str, kind: &str, commit: &str, files: &[&str]) -> TaskMetadata {
        let mut meta = pre_done_meta(task_id, "done", files);
        meta.done_provenance = Some(DoneProvenance {
            kind: Some(kind.to_string()),
            commit: Some(commit.to_string()),
            note: None,
        });
        meta
    }

    /// The sweep's P5PhantomDone findings over the one task `meta`.
    fn sweep_phantom_done(runs_db: RunsDb, git: &MockGitOps, meta: TaskMetadata) -> Vec<Finding> {
        let jc = MockJCodemunchOps::new();
        let tasks = HashMap::from([(meta.task_id.clone(), meta)]);
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), git, &jc)
            .with_runs_db(runs_db)
            .with_tasks(tasks);
        p5_phantom_done::check(&ctx)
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

    /// A done `merged` task claiming `commit`, whose diff against main covers
    /// its one file, so only a runs.db verdict could flag it.
    fn landed_merged(git: &mut MockGitOps, task_id: &str) -> TaskMetadata {
        let commit = format!("landed_{task_id}");
        let file = format!("crates/x/{task_id}.rs");
        git.set_diff_changed_paths("main", &commit, vec![file.clone()]);
        swept_meta(task_id, "merged", &commit, &[&file])
    }

    fn corpus(metas: Vec<TaskMetadata>) -> HashMap<String, TaskMetadata> {
        metas
            .into_iter()
            .map(|meta| (meta.task_id.clone(), meta))
            .collect()
    }

    /// A runs.db that passes the handle's table probe but whose `events`
    /// table lacks the columns P5's queries read, so every query fails.
    fn runs_db_failing_every_query() -> RunsDb {
        let conn = Connection::open_in_memory().expect("open in-memory sqlite");
        conn.execute_batch("CREATE TABLE events (id INTEGER);")
            .expect("create drifted events table");
        let runs_db = RunsDb::from_connection(":memory:", conn);
        assert_eq!(runs_db.unavailable_cause(), None, "the table probe passes");
        runs_db
    }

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
        let (findings, used) = p5_phantom_done::check_with_runs_db_use(&ctx);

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
        let (findings, used) = p5_phantom_done::check_with_runs_db_use(&ctx);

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

    #[test]
    fn pre_done_with_an_unanswerable_runs_db_yields_no_runs_db_finding() {
        let mut git = MockGitOps::new();
        let landed = landed_merged(&mut git, "8300");

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db_failing_every_query())
            .with_tasks(corpus(vec![landed]));
        let (findings, used) = p5_phantom_done::check_pre_done_with_runs_db_use(&ctx, "8300");

        assert!(findings.is_empty(), "{findings:?}");
        assert!(matches!(used, DbUse::Failed { .. }), "{used:?}");
    }

    /// The pre-done runs.db use of `meta` against a runs.db failing every
    /// query, so `DbUse::Read` proves no query ran.
    fn pre_done_runs_db_use(git: &MockGitOps, meta: TaskMetadata) -> DbUse {
        let task_id = meta.task_id.clone();
        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), git, &jc)
            .with_runs_db(runs_db_failing_every_query())
            .with_tasks(corpus(vec![meta]));
        p5_phantom_done::check_pre_done_with_runs_db_use(&ctx, &task_id).1
    }

    #[test]
    fn pre_done_without_provenance_never_queries_runs_db() {
        let mut git = MockGitOps::new();
        git.set_path_tracked_on("main", "crates/x/8400.rs", true);

        let used = pre_done_runs_db_use(
            &git,
            pre_done_meta("8400", "in-progress", &["crates/x/8400.rs"]),
        );

        assert_eq!(used, DbUse::Read, "a provenance-less hook call asks runs.db nothing");
    }

    #[test]
    fn pre_done_with_non_merged_provenance_never_queries_runs_db() {
        let mut git = MockGitOps::new();
        let mut meta = landed_merged(&mut git, "8401");
        meta.done_provenance
            .as_mut()
            .expect("landed_merged writes provenance")
            .kind = Some("found_on_main".to_string());

        let used = pre_done_runs_db_use(&git, meta);

        assert_eq!(used, DbUse::Read, "only merged provenance is corroborated against runs.db");
    }
}


} // mod p5
