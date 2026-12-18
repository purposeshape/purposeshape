//! Integration tests for P5's D-1 pre-done landing gate (`check_pre_done`,
//! src child `src/p5_phantom_done/pre_done.rs`) and its posture.
//!
//! The `mod p5 { mod tests }` wrapper keeps every test path
//! `p5::tests::<name>`, so `cargo test -p reify-audit p5::tests` selects the
//! tests of this binary and of every other binary that keeps the same
//! wrapper.

mod common;

mod p5 {

use crate::common::schema::{runs_db, seed_db, insert_task_completed_event};
use crate::common::p5_fixtures::{
    MERGED_NO_EVENT, corpus, landed_merged, pre_done_meta, runs_db_failing_every_query, swept_meta,
};
use reify_audit::task_rows::DbUse;
use reify_audit::{
    AuditContext, DoneProvenance, EvidenceRef, Finding, GitCommit, GitMethod, MockGitOps,
    MockJCodemunchOps, Pattern, PreDonePosture, Severity, TaskMetadata, p5_phantom_done,
};
use std::collections::HashMap;
use std::path::PathBuf;

mod tests {
    use super::*;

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
        let all = p5_phantom_done::check(&ctx).0;
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].subject_key(), "5000");

        // Scoped to "5000" → returns the phantom finding.
        let phantom_only = p5_phantom_done::check_pre_done(&ctx, "5000").0;
        assert_eq!(
            phantom_only.len(),
            1,
            "check_pre_done(5000) should return only 5000's finding; got {:?}",
            phantom_only
        );
        assert_eq!(phantom_only[0].subject_key(), "5000");
        assert_eq!(phantom_only[0].severity(), Severity::High);

        // Scoped to "5001" (clean) → returns empty.
        let clean_only = p5_phantom_done::check_pre_done(&ctx, "5001").0;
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

        let pre_done_findings = p5_phantom_done::check_pre_done(&ctx_a, "5000").0;
        let scoped_findings = p5_phantom_done::check(&ctx_b).0;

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

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345G").0;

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

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345GALL").0;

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
        let findings = p5_phantom_done::check_pre_done(&ctx, "6345D").0;
        assert!(
            findings.is_empty(),
            "a task whose landing commit DELETED its declared file must pass the \
             pre-done gate — path_tracked_on is false by construction for a removal; \
             got {:?}",
            findings
        );

        // (b) must still be REFUSED.
        let findings = p5_phantom_done::check_pre_done(&ctx, "6345E").0;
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

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345DIR").0;
        assert!(
            findings.is_empty(),
            "a declared DIRECTORY removed by the task's own landing commit must pass \
             the pre-done gate — the delta lists the files beneath it, never the \
             directory itself; got {:?}",
            findings
        );

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345PFX").0;
        assert_eq!(
            findings.len(),
            1,
            "a sibling directory sharing a textual prefix must not satisfy the \
             declared entry — the prefix match must be anchored at a `/`; got {:?}",
            findings
        );
        assert_eq!(findings[0].severity(), Severity::High);

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345SLASH").0;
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

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345INFRA").0;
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

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345LSERR").0;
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

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345LSOK").0;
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
            let findings = p5_phantom_done::check_pre_done(&ctx, "6345POSTURE").0;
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

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345ADVWO").0;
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

        let findings: Vec<Finding> = p5_phantom_done::check(&ctx).0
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

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345LGERR").0;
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

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345LGOK").0;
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

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345GIERR").0;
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

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345GIOK").0;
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

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345GINONE").0;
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

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345GIMIX").0;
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

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345PRIME").0;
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
            p5_phantom_done::check_pre_done(&ctx, "6345SDIFF").0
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

        let findings = p5_phantom_done::check_pre_done(&ctx, "6345CAP").0;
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

        let findings = p5_phantom_done::check_pre_done(&ctx, "6200").0;
        assert!(
            findings.is_empty(),
            "a log_grep hit whose subject does not mention the id at all matched on \
             the BODY, which LOG_GREP_FORMAT never returns — it must still count as \
             task-referencing; got {:?}",
            findings
        );
    }

    // -----------------------------------------------------------------------
    // An unanswerable runs.db is one run-level degradation, never per task
    // -----------------------------------------------------------------------

    #[test]
    fn pre_done_with_an_unanswerable_runs_db_yields_no_runs_db_finding() {
        let mut git = MockGitOps::new();
        let landed = landed_merged(&mut git, "8300");

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(PathBuf::from("/tmp/fake-project"), &git, &jc)
            .with_runs_db(runs_db_failing_every_query())
            .with_tasks(corpus(vec![landed]));
        let (findings, used) = p5_phantom_done::check_pre_done(&ctx, "8300");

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
        p5_phantom_done::check_pre_done(&ctx, &task_id).1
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
