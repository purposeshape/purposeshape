//! PTODO's ζ inverse lane through `ptodo::check_with_stats`.
//!
//! Each test builds a [`RepoFixture`] tree whose listing is the tracked set
//! the lane checks `metadata.files` against (paths are tracked, never
//! created, so no marker lane contributes a finding), injects the canned
//! `MockGitOps` history through `RepoFixture::with_git`, and sweeps it with
//! an open status source plus a corpus whose tasks carry `files`
//! (`common::ptodo_tree::sweep`). Pins PRD §9 scenarios 11/12, the
//! renamed-path refinement, the directory-prefix FP guard and the
//! deprecated-fixture-dir rule.
//!
//! User-observable signal: `cargo test -p reify-audit --test ptodo_inverse`

mod common;

mod ptodo_inverse {
    mod tests {
        use crate::common::ptodo_tree::sweep;
        use crate::common::task_store::{task, task_with_files};
        use reify_audit::kind::{Kind, PtodoKind};
        use reify_audit::test_support::RepoFixture;
        use reify_audit::{
            EvidenceRef, Finding, GitCommit, MockGitOps, Pattern, Severity, Subject, TaskMetadata,
        };

        /// The sweep's findings for the corpus `tasks` under the status census
        /// `statuses`, over a tree that tracks exactly `tracked` (no file is
        /// created, so no marker lane contributes) with `git` as its history seam.
        fn inverse(
            statuses: &[(&str, &str)],
            tasks: impl IntoIterator<Item = TaskMetadata>,
            git: MockGitOps,
            tracked: &[&str],
        ) -> Vec<Finding> {
            let tmp = tempfile::tempdir().expect("tempdir");
            let mut fx = RepoFixture::new(tmp.path()).with_git(git);
            for path in tracked {
                fx.track_only(path);
            }
            sweep(&fx, statuses, tasks).0
        }

        fn mock_commit(sha: &str, subject: &str) -> GitCommit {
            GitCommit {
                sha: sha.to_string(),
                subject: subject.to_string(),
            }
        }

        // Scenario 11 (PRD §9): non-terminal task whose metadata.files names a
        // deleted path → exactly one task-cites-deleted-path finding.
        #[test]
        fn deleted_path_emits_finding() {
            let statuses = &[("42", "pending")];
            let tasks = [task_with_files("42", "pending", &["crates/deleted.rs"])];

            let mut git = MockGitOps::new();
            git.set_last_commit_for_path(
                "crates/deleted.rs",
                mock_commit("abc123", "delete crates/deleted.rs"),
            );

            let tracked = &["crates/alive.rs"];

            let findings = inverse(statuses, tasks, git, tracked);

            assert_eq!(
                findings.len(),
                1,
                "expected exactly one task-cites-deleted-path finding; got {findings:?}"
            );
            let f = &findings[0];
            assert_eq!(f.pattern(), Pattern::PTodo, "pattern: {f:?}");
            assert_eq!(f.severity(), Severity::Medium, "severity: {f:?}");
            assert_eq!(
                f.subject_key(),
                "42",
                "task_id must equal the task id: {f:?}"
            );
            assert_eq!(f.kind(), Kind::PTodo(PtodoKind::TaskCitesDeletedPath));
            assert_eq!(f.subject(), &Subject::Task("42".to_string()));
            assert!(
                f.summary().starts_with("task-cites-deleted-path:"),
                "summary must start with kind prefix: {}",
                f.summary()
            );
            assert!(
                f.summary().contains("crates/deleted.rs"),
                "summary must contain the path: {}",
                f.summary()
            );
            assert!(
                f.summary().contains("abc123"),
                "summary must contain the commit sha: {}",
                f.summary()
            );
            // Evidence: MetadataFiles first, then Commit
            assert!(
                matches!(&f.evidence()[0], EvidenceRef::MetadataFiles { entries } if entries == &["crates/deleted.rs".to_string()]),
                "MetadataFiles must stay the first evidence: {:?}",
                f.evidence(),
            );
            let has_metadata_files = f.evidence().iter().any(|e| {
                matches!(e, EvidenceRef::MetadataFiles { entries } if entries.contains(&"crates/deleted.rs".to_string()))
            });
            assert!(
                has_metadata_files,
                "evidence must contain MetadataFiles ref: {:?}",
                f.evidence()
            );
            let has_commit = f
                .evidence()
                .iter()
                .any(|e| matches!(e, EvidenceRef::Commit { sha, .. } if sha == "abc123"));
            assert!(
                has_commit,
                "evidence must contain Commit ref with sha: {:?}",
                f.evidence()
            );
        }

        // Scenario 20 (PRD §9): non-terminal task whose metadata.files names a path
        // that was RENAMED (not deleted), to a target still tracked at HEAD → one
        // task-cites-renamed-path finding naming BOTH paths.
        //
        // The summary assertions are the point of the whole lane refinement: a
        // consumer must be able to read the finding and repoint metadata.files
        // without re-running any git archaeology.
        #[test]
        fn renamed_path_emits_renamed_finding() {
            let statuses = &[("50", "pending")];
            let tasks = [task_with_files("50", "pending", &["crates/old.rs"])];

            let mut git = MockGitOps::new();
            git.set_last_commit_for_path(
                "crates/old.rs",
                mock_commit("abc123", "absorb old.rs into new/"),
            );
            git.set_rename_target_for_path("crates/old.rs", "abc123", "crates/new/old.rs");

            // The NEW path is tracked at HEAD; the cited (old) one is not.
            let tracked = &["crates/new/old.rs"];

            let findings = inverse(statuses, tasks, git, tracked);

            assert_eq!(
                findings.len(),
                1,
                "expected exactly one task-cites-renamed-path finding; got {findings:?}"
            );
            let f = &findings[0];
            assert_eq!(f.pattern(), Pattern::PTodo, "pattern: {f:?}");
            // Medium keeps the inverse lane exit-neutral (PRD §8.4).
            assert_eq!(f.severity(), Severity::Medium, "severity: {f:?}");
            assert_eq!(
                f.subject_key(),
                "50",
                "task_id must equal the task id: {f:?}"
            );
            assert!(
                f.summary().starts_with("task-cites-renamed-path:"),
                "summary must start with the renamed kind prefix: {}",
                f.summary()
            );
            assert!(
                f.summary().contains("crates/old.rs"),
                "summary must name the cited (old) path: {}",
                f.summary()
            );
            assert!(
                f.summary().contains("crates/new/old.rs"),
                "summary must name the rename target: {}",
                f.summary()
            );
            assert!(
                f.summary().contains("abc123"),
                "summary must carry the commit sha: {}",
                f.summary()
            );
            assert!(
                !findings
                    .iter()
                    .any(|f| f.summary().starts_with("task-cites-deleted-path:")),
                "a renamed path must not also be reported as deleted; got {findings:?}"
            );

            // Evidence: MetadataFiles carries ONLY the cited path (it is the sort
            // key, and the rename target is by definition not a metadata.files
            // entry); the target rides in a File ref; the commit in a Commit ref.
            assert!(
                matches!(&f.evidence()[0], EvidenceRef::MetadataFiles { .. }),
                "MetadataFiles must stay the first evidence: {:?}",
                f.evidence(),
            );
            let metadata_entries = f
                .evidence()
                .iter()
                .find_map(|e| match e {
                    EvidenceRef::MetadataFiles { entries } => Some(entries.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| {
                    panic!(
                        "evidence must contain MetadataFiles ref: {:?}",
                        f.evidence()
                    )
                });
            assert_eq!(
                metadata_entries,
                vec!["crates/old.rs".to_string()],
                "MetadataFiles must carry exactly the CITED path: {:?}",
                f.evidence()
            );
            let has_file = f
                .evidence()
                .iter()
                .any(|e| matches!(e, EvidenceRef::File { path } if path == "crates/new/old.rs"));
            assert!(
                has_file,
                "evidence must contain a File ref at the rename target: {:?}",
                f.evidence()
            );
            let has_commit = f
                .evidence()
                .iter()
                .any(|e| matches!(e, EvidenceRef::Commit { sha, .. } if sha == "abc123"));
            assert!(
                has_commit,
                "evidence must contain a Commit ref with the rename sha: {:?}",
                f.evidence()
            );
        }

        // Scenario 18 (PRD §9): the rename target is itself absent from the tracked
        // set (renamed again, or subsequently deleted) → stays task-cites-deleted-path.
        //
        // The renamed kind's whole promise is "the summary names a path you can go
        // look at". Advertising a target that is itself gone would trade one
        // misleading finding for another, so the reclassification is gated on the
        // target being present at HEAD.
        #[test]
        fn renamed_target_absent_from_tracked_stays_deleted() {
            let statuses = &[("51", "pending")];
            let tasks = [task_with_files("51", "pending", &["crates/old.rs"])];

            let mut git = MockGitOps::new();
            git.set_last_commit_for_path(
                "crates/old.rs",
                mock_commit("def456", "move old.rs again"),
            );
            git.set_rename_target_for_path("crates/old.rs", "def456", "crates/moved_again.rs");

            // NEITHER path is tracked at HEAD.
            let tracked = &["crates/unrelated.rs"];

            let findings = inverse(statuses, tasks, git, tracked);

            assert_eq!(
                findings.len(),
                1,
                "expected exactly one finding; got {findings:?}"
            );
            assert!(
                findings[0]
                    .summary()
                    .starts_with("task-cites-deleted-path:"),
                "a rename target that is itself untracked must stay the deleted kind: {}",
                findings[0].summary()
            );
            assert!(
                !findings
                    .iter()
                    .any(|f| f.summary().starts_with("task-cites-renamed-path:")),
                "must not advertise a rename target that is itself gone; got {findings:?}"
            );
        }

        // Scenario 19 (PRD §9): regression pin beside scenario 11 — a genuine
        // deletion (no rename target resolvable) is NOT silently reclassified by
        // the class fix.
        #[test]
        fn genuine_delete_still_emits_deleted_finding() {
            let statuses = &[("52", "pending")];
            let tasks = [task_with_files("52", "pending", &["crates/gone.rs"])];

            let mut git = MockGitOps::new();
            git.set_last_commit_for_path(
                "crates/gone.rs",
                mock_commit("beef01", "rm crates/gone.rs"),
            );
            // No rename target canned → rename_target_for_path returns None, which
            // is also what the real seam returns for a delete commit, a merge
            // commit, and any git error.

            let tracked = &["crates/alive.rs"];

            let findings = inverse(statuses, tasks, git, tracked);

            assert_eq!(
                findings.len(),
                1,
                "expected exactly one finding; got {findings:?}"
            );
            let f = &findings[0];
            assert!(
                f.summary().starts_with("task-cites-deleted-path:"),
                "a genuine delete must stay the deleted kind: {}",
                f.summary()
            );
            assert_eq!(f.severity(), Severity::Medium, "severity: {f:?}");
            assert_eq!(
                f.subject_key(),
                "52",
                "task_id must equal the task id: {f:?}"
            );
            let has_metadata_files = f.evidence().iter().any(|e| {
                matches!(e, EvidenceRef::MetadataFiles { entries } if entries == &vec!["crates/gone.rs".to_string()])
            });
            assert!(
                has_metadata_files,
                "evidence must contain MetadataFiles ref: {:?}",
                f.evidence()
            );
            let has_commit = f
                .evidence()
                .iter()
                .any(|e| matches!(e, EvidenceRef::Commit { sha, .. } if sha == "beef01"));
            assert!(
                has_commit,
                "evidence must contain Commit ref: {:?}",
                f.evidence()
            );
            assert!(
                !f.evidence()
                    .iter()
                    .any(|e| matches!(e, EvidenceRef::File { .. })),
                "a deleted-path finding must carry NO File ref (there is no target): {:?}",
                f.evidence()
            );
        }

        // Several tasks citing the SAME renamed path all report — the measured
        // real-world shape (one renamed harness file cited by 4 tasks). Pins that
        // the per-run rename memo neither drops the second finding nor perturbs the
        // deterministic (task_id, path) order.
        #[test]
        fn two_tasks_citing_same_renamed_path_both_report() {
            let statuses = &[("53", "pending"), ("54", "in-progress")];
            let tasks = [
                task_with_files("53", "pending", &["crates/old.rs"]),
                task_with_files("54", "in-progress", &["crates/old.rs"]),
            ];

            let mut git = MockGitOps::new();
            git.set_last_commit_for_path("crates/old.rs", mock_commit("abc123", "absorb old.rs"));
            git.set_rename_target_for_path("crates/old.rs", "abc123", "crates/new/old.rs");

            let tracked = &["crates/new/old.rs"];

            let findings = inverse(statuses, tasks, git, tracked);

            assert_eq!(
                findings.len(),
                2,
                "both citing tasks must report; got {findings:?}"
            );
            assert_eq!(
                findings.iter().map(|f| f.subject_key()).collect::<Vec<_>>(),
                vec!["53", "54"],
                "findings must stay ordered by task id; got {findings:?}"
            );
            for f in &findings {
                assert!(
                    f.summary().starts_with("task-cites-renamed-path:"),
                    "both findings must be the renamed kind: {}",
                    f.summary()
                );
                assert!(
                    f.summary().contains("crates/new/old.rs"),
                    "both findings must name the rename target: {}",
                    f.summary()
                );
            }
        }

        // Scenario 12 (PRD §9): path absent from tracked set but never committed
        // (mock returns None) → no finding (presumed to-be-created).
        #[test]
        fn never_existed_path_no_finding() {
            let statuses = &[("43", "in-progress")];
            let tasks = [task_with_files("43", "in-progress", &["crates/new.rs"])];

            // MockGitOps with no entry for "crates/new.rs" → returns None
            let git = MockGitOps::new();
            let tracked = &["crates/existing.rs"];

            let findings = inverse(statuses, tasks, git, tracked);

            assert!(
                findings.is_empty(),
                "never-existed path must not produce a finding; got {findings:?}"
            );
        }

        // A history question git does not answer is not "never existed": the
        // lane reports the task and path it could not examine, as one Low
        // run-level record, and no task-cites-deleted-path finding.
        #[test]
        fn unanswered_history_question_is_an_unexamined_record() {
            let statuses = &[("48", "pending")];
            let tasks = [task_with_files("48", "pending", &["crates/unknown.rs"])];

            let mut git = MockGitOps::new();
            git.fail(reify_audit::GitMethod::LastCommitForPath);
            let tracked = &["crates/existing.rs"];

            let findings = inverse(statuses, tasks, git, tracked);

            assert_eq!(
                findings.len(),
                1,
                "an unanswered history question must leave exactly one record; got {findings:?}"
            );
            let f = &findings[0];
            assert_eq!(
                f.kind(),
                Kind::Unexamined {
                    pattern: Pattern::PTodo
                }
            );
            assert_eq!(f.severity(), Severity::Low);
            assert_eq!(f.subject(), &Subject::Run);
            for needle in ["#48", "crates/unknown.rs", "injected failure"] {
                assert!(
                    f.detail().contains(needle),
                    "the detail must name {needle:?}; got {:?}",
                    f.detail()
                );
            }
        }

        // Path present as an exact match in the tracked set → no finding.
        #[test]
        fn exact_tracked_file_no_finding() {
            let statuses = &[("44", "deferred")];
            let tasks = [task_with_files("44", "deferred", &["crates/alive.rs"])];

            let mut git = MockGitOps::new();
            // Even if git has history, the path is present → should not flag.
            git.set_last_commit_for_path("crates/alive.rs", mock_commit("dead", "rm"));

            let tracked = &["crates/alive.rs"];

            let findings = inverse(statuses, tasks, git, tracked);

            assert!(
                findings.is_empty(),
                "a path present in tracked set must not produce a finding; got {findings:?}"
            );
        }

        // FP guard: path present as a DIRECTORY PREFIX of a tracked file → no finding.
        // Mirrors the live case where task cites "crates/reify-audit/tests" (a dir)
        // while tracked contains "crates/reify-audit/tests/foo.rs".
        #[test]
        fn dir_prefix_of_tracked_file_no_finding() {
            let statuses = &[("45", "pending"), ("46", "pending")];
            let tasks = [
                // Without trailing slash
                task_with_files("45", "pending", &["crates/x/tests"]),
                // Also a task citing a trailing-slash form
                task_with_files("46", "pending", &["crates/x/tests/"]),
            ];

            let mut git = MockGitOps::new();
            // Even with history mocked, dir prefixes must not flag.
            git.set_last_commit_for_path("crates/x/tests", mock_commit("sha1", "rm dir"));
            git.set_last_commit_for_path("crates/x/tests/", mock_commit("sha2", "rm dir slash"));

            // tracked contains a file UNDER the cited directory.
            let tracked = &["crates/x/tests/a.rs"];

            let findings = inverse(statuses, tasks, git, tracked);

            assert!(
                findings.is_empty(),
                "dir-prefix of tracked file must not produce a finding; got {findings:?}"
            );
        }

        // Terminal task (done or cancelled) citing a deleted path → no finding.
        #[test]
        fn terminal_task_no_finding() {
            let statuses = &[("47", "done"), ("48", "cancelled")];
            let tasks = [
                task_with_files("47", "done", &["crates/old.rs"]),
                task_with_files("48", "cancelled", &["crates/old2.rs"]),
            ];

            let mut git = MockGitOps::new();
            git.set_last_commit_for_path("crates/old.rs", mock_commit("sha3", "rm old"));
            git.set_last_commit_for_path("crates/old2.rs", mock_commit("sha4", "rm old2"));

            let tracked = &["crates/something_else.rs"];

            let findings = inverse(statuses, tasks, git, tracked);

            assert!(
                findings.is_empty(),
                "terminal tasks (done/cancelled) must not produce inverse findings; got {findings:?}"
            );
        }

        // A live task that cites no files → gracefully produces no findings.
        #[test]
        fn task_without_files_no_finding() {
            let statuses = &[("49", "pending")];
            let tasks = [task("49", "pending")];

            let git = MockGitOps::new();
            let tracked = &["crates/anything.rs"];

            let findings = inverse(statuses, tasks, git, tracked);

            assert!(
                findings.is_empty(),
                "a task citing no files must produce no findings; got {findings:?}"
            );
        }

        // A corpus task the status census does not hold is skipped, even when it
        // cites a deleted path: only the census says which tasks are live.
        #[test]
        fn task_absent_from_statuses_no_finding() {
            let statuses = &[("41", "pending")];
            let tasks = [task_with_files("42", "pending", &["crates/deleted.rs"])];

            let mut git = MockGitOps::new();
            git.set_last_commit_for_path(
                "crates/deleted.rs",
                mock_commit("abc123", "delete crates/deleted.rs"),
            );

            let tracked = &["crates/alive.rs"];

            let findings = inverse(statuses, tasks, git, tracked);

            assert!(
                findings.is_empty(),
                "a corpus task missing from the statuses must produce no finding; got {findings:?}"
            );
        }

        // ── task-cites-deprecated-dir (task #6933, PRD §22) ──────────────────────

        /// The #5485 shape: a fixture cited under the deprecated PRD-fixtures
        /// directory, whose real home is [`SANCTIONED`]. The basename is a probe no
        /// real fixture has, because a `.rs` line naming a real one couples it to
        /// the Rust suite (`scripts/reify_verify/scope.py`).
        const DEPRECATED: &str = "docs/prds/v0_6/fixtures/deprecated_dir_probe.ri";
        const SANCTIONED: &str = "tests/prd-gate/fixtures/deprecated_dir_probe.ri";

        /// The directory [`SANCTIONED`] lies in, with its trailing `/`.
        fn sanctioned_dir() -> &'static str {
            &SANCTIONED[..=SANCTIONED.rfind('/').expect("SANCTIONED has a directory")]
        }

        /// Each finding's kind and the `metadata.files` entry it cites, in order.
        fn kinds_and_cited_paths(findings: &[Finding]) -> Vec<(Kind, String)> {
            findings
                .iter()
                .map(|f| {
                    let cited = match &f.evidence()[0] {
                        EvidenceRef::MetadataFiles { entries } => entries.join(","),
                        other => panic!("MetadataFiles must be the first evidence; got {other:?}"),
                    };
                    (f.kind(), cited)
                })
                .collect()
        }

        // Scenario 23 (PRD §9): the positive control. The cited path never
        // existed, which is exactly the case the deleted/renamed arms pass as
        // "to be created", so only the deprecated-directory rule can see it.
        #[test]
        fn never_existed_cite_under_a_deprecated_dir_emits_one_finding() {
            let statuses = &[("5485", "pending")];
            let tasks = [task_with_files("5485", "pending", &[DEPRECATED])];
            let git = MockGitOps::new();
            let tracked = &[SANCTIONED];

            let findings = inverse(statuses, tasks, git, tracked);

            assert_eq!(findings.len(), 1, "exactly one finding; got {findings:?}");
            let f = &findings[0];
            assert_eq!(f.kind(), Kind::PTodo(PtodoKind::TaskCitesDeprecatedDir));
            assert_eq!(f.pattern(), Pattern::PTodo, "pattern: {f:?}");
            assert_eq!(f.severity(), Severity::Medium, "severity: {f:?}");
            assert_eq!(f.subject(), &Subject::Task("5485".to_string()));
            let summary = f.summary();
            assert!(
                summary.starts_with("task-cites-deprecated-dir:"),
                "summary must start with the kind prefix: {summary}"
            );
            for needle in [
                DEPRECATED,
                "docs/prds/**/fixtures/",
                "tests/prd-gate/README.md",
            ] {
                assert!(
                    summary.contains(needle),
                    "summary must name {needle:?}: {summary}"
                );
            }
            assert!(
                matches!(&f.evidence()[0], EvidenceRef::MetadataFiles { entries } if entries == &[DEPRECATED.to_string()]),
                "MetadataFiles carrying exactly the cited path must be the first evidence: {:?}",
                f.evidence(),
            );
            assert_eq!(
                f.evidence().get(1),
                Some(&EvidenceRef::File {
                    path: sanctioned_dir().to_string()
                }),
                "the sanctioned home must be the second evidence, as File: {:?}",
                f.evidence(),
            );
        }

        // Scenario 24 (PRD §9): a deprecated cite is reported as deprecated
        // whatever git says about it, never also as renamed or deleted.
        #[test]
        fn deprecated_dir_takes_precedence_over_renamed_and_deleted() {
            const DELETED_DEPRECATED: &str = "docs/prds/v0_7/fixtures/gone.ri";
            let statuses = &[("60", "pending")];
            let tasks = [task_with_files(
                "60",
                "pending",
                &[DEPRECATED, DELETED_DEPRECATED],
            )];

            let mut git = MockGitOps::new();
            git.set_last_commit_for_path(DEPRECATED, mock_commit("abc123", "move fixtures"));
            git.set_rename_target_for_path(DEPRECATED, "abc123", SANCTIONED);
            git.set_last_commit_for_path(DELETED_DEPRECATED, mock_commit("def456", "drop gone.ri"));
            let tracked = &[SANCTIONED];

            let findings = inverse(statuses, tasks, git, tracked);

            let deprecated = Kind::PTodo(PtodoKind::TaskCitesDeprecatedDir);
            assert_eq!(
                kinds_and_cited_paths(&findings),
                vec![
                    (deprecated, DEPRECATED.to_string()),
                    (deprecated, DELETED_DEPRECATED.to_string()),
                ],
                "one deprecated finding per cited path, and no renamed or deleted one"
            );
        }

        // The rule fires whatever the path's existence: a deprecated path still
        // tracked at HEAD is reported too.
        #[test]
        fn tracked_cite_under_a_deprecated_dir_still_emits_finding() {
            let statuses = &[("61", "pending")];
            let tasks = [task_with_files("61", "pending", &[DEPRECATED])];
            let git = MockGitOps::new();
            let tracked = &[DEPRECATED];

            let findings = inverse(statuses, tasks, git, tracked);

            assert_eq!(
                kinds_and_cited_paths(&findings),
                vec![(
                    Kind::PTodo(PtodoKind::TaskCitesDeprecatedDir),
                    DEPRECATED.to_string()
                )],
            );
        }

        // Scenario 25 (PRD §9): the same fixture cited at its sanctioned home is
        // a to-be-created path like any other, so it passes.
        #[test]
        fn sanctioned_fixture_dir_cite_no_finding() {
            let statuses = &[("62", "pending")];
            let tasks = [task_with_files("62", "pending", &[SANCTIONED])];
            let git = MockGitOps::new();
            let tracked = &["crates/alive.rs"];

            let findings = inverse(statuses, tasks, git, tracked);

            assert!(
                findings.is_empty(),
                "a sanctioned cite must pass; got {findings:?}"
            );
        }

        #[test]
        fn terminal_task_citing_a_deprecated_dir_no_finding() {
            let statuses = &[("63", "done"), ("64", "cancelled")];
            let tasks = [
                task_with_files("63", "done", &[DEPRECATED]),
                task_with_files("64", "cancelled", &[DEPRECATED]),
            ];
            let git = MockGitOps::new();
            let tracked = &[SANCTIONED];

            let findings = inverse(statuses, tasks, git, tracked);

            assert!(
                findings.is_empty(),
                "terminal tasks must not be reported; got {findings:?}"
            );
        }

        // One task citing a deprecated path and a deleted one gets one finding of
        // each kind, ordered by cited path.
        #[test]
        fn mixed_task_reports_deprecated_and_deleted_in_cited_path_order() {
            let statuses = &[("65", "pending")];
            let tasks = [task_with_files(
                "65",
                "pending",
                &[DEPRECATED, "crates/deleted.rs"],
            )];

            let mut git = MockGitOps::new();
            git.set_last_commit_for_path(
                "crates/deleted.rs",
                mock_commit("abc123", "rm deleted.rs"),
            );
            let tracked = &[SANCTIONED];

            let findings = inverse(statuses, tasks, git, tracked);

            assert_eq!(
                kinds_and_cited_paths(&findings),
                vec![
                    (
                        Kind::PTodo(PtodoKind::TaskCitesDeletedPath),
                        "crates/deleted.rs".to_string()
                    ),
                    (
                        Kind::PTodo(PtodoKind::TaskCitesDeprecatedDir),
                        DEPRECATED.to_string()
                    ),
                ],
            );
        }
    }
}
