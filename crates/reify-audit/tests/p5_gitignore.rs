//! Integration tests for P5's P5MetadataFilesGitignored hygiene pass
//! (`src/p5_phantom_done/gitignore.rs`).
//!
//! The `mod p5 { mod tests }` wrapper keeps every test path
//! `p5::tests::<name>`, so `cargo test -p reify-audit p5::tests` selects the
//! tests of this binary and of every other binary that keeps the same
//! wrapper.

mod common;

mod p5 {

use crate::common::schema::{runs_db, seed_db, insert_task_completed_event};
use crate::common::p5_fixtures::pre_done_meta;
use reify_audit::kind::Kind;
use reify_audit::{
    AuditContext, DoneProvenance, EvidenceRef, GitMethod, MockGitOps, MockJCodemunchOps, Pattern,
    Severity, Subject, TaskMetadata, p5_phantom_done,
};
use std::collections::HashMap;
use std::path::PathBuf;

mod tests {
    use super::*;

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

        let findings = p5_phantom_done::check(&ctx).0;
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

        let findings = p5_phantom_done::check(&ctx).0;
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
}

} // mod p5
