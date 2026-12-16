//! Integration tests for the PTODO structural-lane detector (`ptodo::check`).
//!
//! User-observable signal:
//!   `cargo test -p reify-audit ptodo::tests`
//!
//! These tests drive `check()` against a real on-disk working tree (a
//! `tempfile` tempdir as `project_root`) plus the [`TrackedFiles`] it is
//! handed, which supplies the tracked-path enumeration. The structural lane
//! reads working-tree content via `std::fs::read_to_string(project_root.join(
//! path))`, so the files must exist on disk; only the file *list* is fixed.
//! In-memory rusqlite + MockJCodemunchOps satisfy `AuditContext` (the
//! structural lane issues no SQL and no jcodemunch queries).

mod common;

mod ptodo {

use crate::common::task_store::{self, parked_task, task_with_files};
use reify_audit::kind::{Kind, PtodoKind};
use reify_audit::ptodo::ScanStats;
use reify_audit::task_rows::{DbUse, StatusSource};
use reify_audit::{
    AuditContext, EvidenceRef, Finding, GitMethod, MockGitOps, MockJCodemunchOps, Pattern,
    Severity, Subject, TrackedFiles,
};
use std::path::Path;

/// The tracked-file listing a test hands the detector.
fn listing(paths: Vec<String>) -> TrackedFiles {
    TrackedFiles::new(paths).expect("a fixture tracks at least one file")
}

/// Write `content` to relative `path` inside `root`, creating parent dirs.
fn write_file(root: &Path, path: &str, content: &str) {
    let full = root.join(path);
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent).expect("create_dir_all");
    }
    std::fs::write(&full, content).expect("write file");
}

mod tests {
    use super::*;

    /// The detector scans the listing it is handed and never enumerates the
    /// tree itself: with the context's `git ls-files` failing, the handed
    /// listing's untracked marker is still reported.
    #[test]
    fn ptodo_reads_the_enumeration_it_is_handed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        write_file(root, "untracked.rs", "// TODO: wire this\n");

        let mut git = MockGitOps::new();
        git.fail(GitMethod::LsFiles);
        let tracked = listing(vec!["untracked.rs".to_string()]);

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(root.to_path_buf(), &git, &jc);

        let findings = reify_audit::ptodo::check(&ctx, &tracked);

        assert_eq!(
            findings
                .iter()
                .map(|f| (f.subject_key(), f.kind()))
                .collect::<Vec<_>>(),
            vec![("untracked.rs", Kind::PTodo(PtodoKind::Untracked))],
            "the handed listing's untracked marker must be reported; got {findings:?}"
        );
        assert_eq!(
            git.ls_files_calls(),
            0,
            "the detector must not enumerate the tree itself"
        );
    }

    /// The structural lane emits exactly the three content-marker kinds
    /// (untracked / malformed-cite / phantom-tracking), one per offending
    /// swept file, and suppresses each of: an allowlisted-prefix path, an
    /// inline-escaped line, a non-swept extension, and a canonically-cited
    /// marker.
    #[test]
    fn check_emits_three_kinds_and_suppresses_the_rest() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();

        // Three offending swept files → one finding each.
        write_file(root, "untracked.rs", "// TODO: wire this\n");
        write_file(root, "malformed.rs", "// TODO(task δ): migrate\n");
        write_file(root, "phantom.rs", "// tracked as a follow-up task\n");
        // Suppressed paths: allowlisted prefix, inline escape, non-swept ext,
        // and a canonically-cited marker (tracked → deferred to β).
        write_file(root, "crates/reify-audit/x.rs", "// TODO: allowlisted self\n");
        write_file(root, "escaped.rs", "// TODO: leave me  // ptodo:allow\n");
        write_file(root, "notes.md", "// TODO: in a non-swept doc\n");
        write_file(root, "cited.rs", "// TODO(#4553): cited\n");

        let all_paths: Vec<String> = [
            "untracked.rs",
            "malformed.rs",
            "phantom.rs",
            "crates/reify-audit/x.rs",
            "escaped.rs",
            "notes.md",
            "cited.rs",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();

        let git = MockGitOps::new();
        let tracked = listing(all_paths);

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(root.to_path_buf(), &git, &jc);

        let findings = reify_audit::ptodo::check(&ctx, &tracked);

        // Exactly three findings, all PTodo.
        assert_eq!(
            findings.len(),
            3,
            "expected exactly 3 PTODO findings; got {findings:?}"
        );
        for f in &findings {
            assert_eq!(f.pattern(), Pattern::PTodo, "wrong pattern: {f:?}");
        }

        // Locate the finding about `path`.
        let finding_for = |path: &str| -> &Finding {
            findings
                .iter()
                .find(|f| f.subject_key() == path)
                .unwrap_or_else(|| panic!("no finding referencing {path}; findings={findings:?}"))
        };

        // The marker's line is the primary evidence.
        assert_eq!(
            finding_for("untracked.rs").evidence()[0],
            EvidenceRef::FileLine { path: "untracked.rs".to_string(), line: 1, symbol: None },
        );
        assert_eq!(finding_for("untracked.rs").kind(), Kind::PTodo(PtodoKind::Untracked));
        assert_eq!(
            finding_for("untracked.rs").subject(),
            &Subject::Path("untracked.rs".to_string()),
        );

        // Per-kind severity: untracked→High; malformed-cite→Medium; phantom-tracking→Medium.
        assert_eq!(
            finding_for("untracked.rs").severity(),
            Severity::High,
            "untracked must be High: {:?}",
            finding_for("untracked.rs")
        );
        assert_eq!(
            finding_for("malformed.rs").severity(),
            Severity::Medium,
            "malformed-cite must stay Medium: {:?}",
            finding_for("malformed.rs")
        );
        assert_eq!(
            finding_for("phantom.rs").severity(),
            Severity::Medium,
            "phantom-tracking must stay Medium: {:?}",
            finding_for("phantom.rs")
        );

        // §8.3 kind carried as a stable summary prefix `"<kind>: …"`.
        assert!(
            finding_for("untracked.rs").summary().starts_with("untracked:"),
            "untracked.rs summary must start with the kind token: {:?}",
            finding_for("untracked.rs").summary()
        );
        assert!(
            finding_for("malformed.rs")
                .summary()
                .starts_with("malformed-cite:"),
            "malformed.rs summary must start with the kind token: {:?}",
            finding_for("malformed.rs").summary()
        );
        assert!(
            finding_for("phantom.rs")
                .summary()
                .starts_with("phantom-tracking:"),
            "phantom.rs summary must start with the kind token: {:?}",
            finding_for("phantom.rs").summary()
        );

        // The four suppressed files must yield NO finding.
        for suppressed in [
            "crates/reify-audit/x.rs",
            "escaped.rs",
            "notes.md",
            "cited.rs",
        ] {
            let any = findings.iter().any(|f| f.subject_key() == suppressed);
            assert!(
                !any,
                "{suppressed} must not produce a finding; findings={findings:?}"
            );
        }
    }

    /// End-to-end `check` with an open status source: a canonically-cited file
    /// (`#4444`, `done` in the statuses) and an untracked file coexist — the liveness lane emits an `orphaned` finding for the cited
    /// file (carrying `#4444` + `done`) while the structural lane emits the
    /// `untracked` finding for the other. (RED until step-10 wires the lane.)
    #[test]
    fn check_runs_liveness_lane_alongside_structural() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();

        write_file(root, "cited.rs", "// TODO(#4444): x\n");
        write_file(root, "untracked.rs", "// TODO: wire\n");

        let git = MockGitOps::new();
        let tracked = listing(vec!["cited.rs".to_string(), "untracked.rs".to_string()]);

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(root.to_path_buf(), &git, &jc)
            .with_status_source(task_store::open(&[("4444", "done")]));

        let findings = reify_audit::ptodo::check(&ctx, &tracked);

        let find_for = |path: &str| -> Option<&Finding> {
            findings.iter().find(|f| f.subject_key() == path)
        };

        // The structural lane still flags the untracked marker.
        let untracked = find_for("untracked.rs")
            .unwrap_or_else(|| panic!("expected untracked finding; findings={findings:?}"));
        assert!(
            untracked.summary().starts_with("untracked:"),
            "summary: {}",
            untracked.summary()
        );

        // The liveness lane flags the orphaned cite (terminal `done` status).
        let orphaned = find_for("cited.rs")
            .unwrap_or_else(|| panic!("expected orphaned finding; findings={findings:?}"));
        assert_eq!(orphaned.pattern(), Pattern::PTodo);
        assert_eq!(orphaned.severity(), Severity::High); // task η: orphaned → High
        assert!(
            orphaned.summary().starts_with("orphaned:"),
            "summary: {}",
            orphaned.summary()
        );
        assert!(orphaned.summary().contains("#4444"), "summary: {}", orphaned.summary());
        assert!(orphaned.summary().contains("done"), "summary: {}", orphaned.summary());
    }

    /// The spec-conformance divergence baseline, a registered cite ledger.
    const DIVERGENCE_LEDGER: &str = "crates/reify-spec-conformance/divergence-baseline.txt";

    /// A ledger whose header comment names #4444 (line 1) and whose two data
    /// rows are owned by #4444 (line 3) and #4445 (line 4).
    fn seed_divergence_ledger(root: &Path) {
        write_file(
            root,
            DIVERGENCE_LEDGER,
            "# Divergence baseline; this comment naming #4444 is prose.\n\
             #\n\
             crates/reify-spec-conformance/fixtures/9.2/a.ri@silent-accept:check :: sc-f3d1cd :: #4444 :: undef comparison accepted silently\n\
             crates/reify-spec-conformance/fixtures/9.2/b.ri@silent-accept:check :: sc-f3d1cd :: #4445 :: another divergence\n",
        );
    }

    /// Lane (c) of the spec-conformance divergence baseline (spec-conformance
    /// PRD §8.4): a row whose owner task is terminal is PTODO's `orphaned`
    /// finding, at the ROW's line. A `.txt` is no swept extension, so the
    /// ledger reaches the liveness lane only as a registered cite ledger; a
    /// live owner (#4445) and the header comment that merely names #4444 stay
    /// silent.
    #[test]
    fn divergence_ledger_terminal_owner_is_orphaned_at_its_row() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        seed_divergence_ledger(root);

        let git = MockGitOps::new();
        let tracked = listing(vec![DIVERGENCE_LEDGER.to_string()]);
        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(root.to_path_buf(), &git, &jc)
            .with_status_source(task_store::open(&[("4444", "done"), ("4445", "pending")]));

        let (findings, stats) = reify_audit::ptodo::check_with_stats(&ctx, &tracked);

        let ledger: Vec<&Finding> = findings
            .iter()
            .filter(|f| f.subject_key() == DIVERGENCE_LEDGER)
            .collect();
        assert_eq!(
            ledger.len(),
            1,
            "exactly the #4444 row is orphaned; nothing for #4445 or the comment; findings={findings:?}"
        );
        let orphaned = ledger[0];
        assert_eq!(orphaned.pattern(), Pattern::PTodo);
        assert_eq!(orphaned.kind(), Kind::PTodo(PtodoKind::Orphaned), "{orphaned:?}");
        assert_eq!(orphaned.severity(), Severity::High, "{orphaned:?}");
        assert_eq!(
            orphaned.evidence()[0],
            EvidenceRef::FileLine { path: DIVERGENCE_LEDGER.to_string(), line: 3, symbol: None },
            "the finding sits on the #4444 ROW, not the header comment"
        );
        assert!(orphaned.summary().contains("#4444"), "summary: {}", orphaned.summary());
        assert!(orphaned.summary().contains("done"), "summary: {}", orphaned.summary());

        // The ledger is read and its two owner cites examined.
        assert_eq!(stats.files_scanned, 1, "{stats:?}");
        assert_eq!(stats.markers_examined, 2, "{stats:?}");
        assert_eq!(stats.tasks_db, DbUse::Read, "{stats:?}");
    }

    /// DB-absent (the merge gate's mode, PTODO PRD §19): liveness never reds a
    /// commit gate, so the ledger yields no finding even with a terminal owner.
    #[test]
    fn divergence_ledger_is_silent_without_a_status_source() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        seed_divergence_ledger(root);

        let git = MockGitOps::new();
        let tracked = listing(vec![DIVERGENCE_LEDGER.to_string()]);
        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(root.to_path_buf(), &git, &jc);

        let (findings, stats) = reify_audit::ptodo::check_with_stats(&ctx, &tracked);

        assert!(
            findings.iter().all(|f| f.subject_key() != DIVERGENCE_LEDGER),
            "no ledger finding without a status source; findings={findings:?}"
        );
        assert_eq!(stats.tasks_db, DbUse::NotRead, "{stats:?}");
        // Still read: the ledger is part of the sweep's RUN evidence.
        assert_eq!(stats.files_scanned, 1, "{stats:?}");
        assert_eq!(stats.markers_examined, 2, "{stats:?}");
    }

    /// End-to-end `check()` with a parked anchor: a file citing #42 (deferred
    /// in the statuses, do_not_complete:true in the corpus) must yield a `parked-on-anchor` Medium
    /// finding; an untracked file must still yield the structural `untracked` High
    /// finding.
    #[test]
    fn check_parked_on_anchor_emits_finding() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();

        write_file(root, "parked.rs", "// TODO(#42): perf, see anchor\n");
        write_file(root, "untracked.rs", "// TODO: wire\n");

        let git = MockGitOps::new();
        let tracked = listing(vec!["parked.rs".to_string(), "untracked.rs".to_string()]);

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(root.to_path_buf(), &git, &jc)
            .with_tasks(task_store::corpus([parked_task("42", "deferred")]))
            .with_status_source(task_store::open(&[("42", "deferred")]));

        let findings = reify_audit::ptodo::check(&ctx, &tracked);

        let find_for = |path: &str| -> Option<&Finding> {
            findings.iter().find(|f| f.subject_key() == path)
        };

        // The liveness lane emits a parked-on-anchor finding for the anchor cite.
        let parked = find_for("parked.rs")
            .unwrap_or_else(|| panic!("expected parked-on-anchor finding; findings={findings:?}"));
        assert_eq!(parked.pattern(), Pattern::PTodo);
        assert_eq!(parked.severity(), Severity::Medium, "parked-on-anchor must be Medium: {:?}", parked);
        assert!(
            parked.summary().starts_with("parked-on-anchor:"),
            "summary: {}",
            parked.summary()
        );
        assert!(parked.summary().contains("#42"), "summary must carry id: {}", parked.summary());

        // The structural lane still flags the untracked marker.
        let untracked = find_for("untracked.rs")
            .unwrap_or_else(|| panic!("expected untracked finding; findings={findings:?}"));
        assert!(
            untracked.summary().starts_with("untracked:"),
            "summary: {}",
            untracked.summary()
        );
        assert_eq!(untracked.severity(), Severity::High);
    }

    /// §8.3 γ structural lane: a `#[ignore = "pending X"]` (blocker-prose, no
    /// cite) → `untracked:` PTodo/Medium finding; `#[ignore = "requires OCCT"]`
    /// (operational) → no finding.
    #[test]
    fn check_ignore_blocker_prose_emits_untracked_operational_passes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();

        write_file(root, "ignore_blocker.rs", "#[ignore = \"pending X\"]\nfn f() {}\n");
        write_file(root, "ignore_op.rs", "#[ignore = \"requires OCCT\"]\nfn g() {}\n");

        let git = MockGitOps::new();
        let tracked = listing(vec![
            "ignore_blocker.rs".to_string(),
            "ignore_op.rs".to_string(),
        ]);

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(root.to_path_buf(), &git, &jc);

        let findings = reify_audit::ptodo::check(&ctx, &tracked);

        // Blocker-prose → exactly one untracked finding at ignore_blocker.rs.
        let blocker_finding = findings.iter().find(|f| f.subject_key() == "ignore_blocker.rs");
        let bf = blocker_finding.unwrap_or_else(|| {
            panic!("expected untracked finding for ignore_blocker.rs; findings={findings:?}")
        });
        assert_eq!(bf.pattern(), Pattern::PTodo, "pattern: {bf:?}");
        assert_eq!(bf.severity(), Severity::High, "severity: {bf:?}");
        assert!(
            bf.summary().starts_with("untracked:"),
            "summary must start with 'untracked:': {}",
            bf.summary()
        );

        // Operational → no finding for ignore_op.rs.
        let op_finding = findings.iter().any(|f| f.subject_key() == "ignore_op.rs");
        assert!(
            !op_finding,
            "operational reason must yield no finding; findings={findings:?}"
        );
    }

    /// §8.3 γ cite-first: `#[ignore = "blocked on #4444"]` routes through β
    /// (cite wins over blocker-prose). With #4444 `done` → `orphaned:` finding.
    /// With #4444 `pending` → no finding (one live cite tracks).
    #[test]
    fn check_ignore_reason_with_cite_runs_liveness_lane() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();

        write_file(root, "ignore_cite.rs", "#[ignore = \"blocked on #4444\"]\nfn f() {}\n");

        let git = MockGitOps::new();
        let tracked = listing(vec!["ignore_cite.rs".to_string()]);

        let jc = MockJCodemunchOps::new();
        // #4444 is 'done' (terminal).
        let ctx = AuditContext::new(root.to_path_buf(), &git, &jc)
            .with_status_source(task_store::open(&[("4444", "done")]));

        let findings = reify_audit::ptodo::check(&ctx, &tracked);

        // Terminal cite → orphaned finding.
        assert_eq!(
            findings.len(),
            1,
            "expected exactly one orphaned finding; got {findings:?}"
        );
        let f = &findings[0];
        assert_eq!(f.pattern(), Pattern::PTodo);
        assert_eq!(f.severity(), Severity::High); // task η: orphaned → High
        assert!(f.summary().starts_with("orphaned:"), "summary: {}", f.summary());
        assert!(f.summary().contains("#4444"), "summary must carry id: {}", f.summary());
        assert!(f.summary().contains("done"), "summary must carry status: {}", f.summary());

        // Now with #4444 'pending' (live), re-run → no finding.
        let dir2 = tempfile::tempdir().expect("tempdir");
        let root2 = dir2.path();
        write_file(root2, "ignore_cite.rs", "#[ignore = \"blocked on #4444\"]\nfn f() {}\n");
        let git2 = MockGitOps::new();
        let tracked2 = listing(vec!["ignore_cite.rs".to_string()]);
        let ctx2 = AuditContext::new(root2.to_path_buf(), &git2, &jc)
            .with_status_source(task_store::open(&[("4444", "pending")]));
        let findings2 = reify_audit::ptodo::check(&ctx2, &tracked2);
        assert!(
            findings2.is_empty(),
            "live cite (#4444 pending) must yield no finding; got {findings2:?}"
        );
    }

    /// §8.1 lane δ-A end-to-end through `check()` — the user-observable signal
    /// this task exists to deliver, shaped after
    /// `crates/reify-eval/src/engine_build.rs:12891`.
    ///
    /// A cited deferral rationale on an `#[allow(dead_code)]` attribute routes
    /// through the UNCHANGED β liveness lane: with the cite `done` it is
    /// a High `orphaned:` finding. An uncited deferral rationale is High
    /// `untracked:` (SCOPE-1). A benign rationale — the dominant class among
    /// the 68 measured candidates — yields nothing.
    #[test]
    fn check_allow_dead_code_deferral_lane() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();

        write_file(
            root,
            "cited.rs",
            "#[allow(dead_code)] // production wiring pending task #4744 (volume-mesh)\nfn f() {}\n",
        );
        write_file(
            root,
            "uncited.rs",
            "#[allow(dead_code)] // wiring pending the morph rewrite\nfn g() {}\n",
        );
        write_file(
            root,
            "benign.rs",
            "#[allow(dead_code)] // used by some, but not all, test binaries\nfn h() {}\n",
        );

        let git = MockGitOps::new();
        let tracked = listing(vec![
            "cited.rs".to_string(),
            "uncited.rs".to_string(),
            "benign.rs".to_string(),
        ]);

        let jc = MockJCodemunchOps::new();
        // #4744 is `done` (terminal) → the cited line resolves to `orphaned`.
        let ctx = AuditContext::new(root.to_path_buf(), &git, &jc)
            .with_status_source(task_store::open(&[("4744", "done")]));

        let findings = reify_audit::ptodo::check(&ctx, &tracked);

        let for_path = |p: &str| -> Option<&Finding> {
            findings.iter().find(|f| f.subject_key() == p)
        };

        let cited = for_path("cited.rs")
            .unwrap_or_else(|| panic!("expected orphaned finding for cited.rs; got {findings:?}"));
        assert_eq!(cited.pattern(), Pattern::PTodo);
        assert_eq!(cited.severity(), Severity::High);
        assert!(
            cited.summary().starts_with("orphaned:"),
            "summary must start with 'orphaned:': {}",
            cited.summary()
        );
        assert!(
            cited.summary().contains("#4744"),
            "summary must carry the cite id: {}",
            cited.summary()
        );

        let uncited = for_path("uncited.rs")
            .unwrap_or_else(|| panic!("expected untracked finding for uncited.rs; got {findings:?}"));
        assert_eq!(uncited.pattern(), Pattern::PTodo);
        assert_eq!(uncited.severity(), Severity::High);
        assert!(
            uncited.summary().starts_with("untracked:"),
            "summary must start with 'untracked:': {}",
            uncited.summary()
        );

        assert!(
            for_path("benign.rs").is_none(),
            "a non-deferral allow-rationale must yield NO finding; got {findings:?}"
        );
        assert_eq!(
            findings.len(),
            2,
            "exactly two δ-A findings expected (cited + uncited); got {findings:?}"
        );
    }

    /// Sweep the committed `tests/fixtures/ptodo/<name>` fixture through
    /// `check()` from a temp root, where its path is NOT allowlisted, so it is
    /// genuinely swept. `statuses` rows are the run's open status source;
    /// `None` opens none, so the status lanes degrade.
    fn check_committed_fixture(name: &str, statuses: Option<&[(&str, &str)]>) -> Vec<Finding> {
        let fixture = reify_test_support::test_package::manifest_dir()
            .join("tests/fixtures/ptodo")
            .join(name);
        let content = std::fs::read_to_string(&fixture)
            .unwrap_or_else(|e| panic!("read committed fixture {}: {e}", fixture.display()));

        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        write_file(root, name, &content);

        let (git, jc, tracked) = mock_ops(&[name]);
        let mut ctx = AuditContext::new(root.to_path_buf(), &git, &jc);
        if let Some(rows) = statuses {
            ctx = ctx.with_status_source(task_store::open(rows));
        }

        reify_audit::ptodo::check(&ctx, &tracked)
    }

    /// FP guard at the fixture level, per the esc-6087-1 ruling: the committed
    /// `scenario14_allow_dead_code_deferral.rs` fixture is entirely NEGATIVE —
    /// every line is an `#[allow(dead_code)]` whose rationale must NOT classify.
    ///
    /// The real class-(a) identifier sites (`mark_pending_with_cause`) are not
    /// δ-A candidates in-tree — they carry no allow-attribute — so guard 3
    /// cannot be pinned against live code at this level. This SYNTHETIC fixture
    /// supplies that pin. It lives under the already-allowlisted
    /// `crates/reify-audit/` prefix, so it is invisible to the live sweep and
    /// cannot pollute the §6.6 baseline; copied here into a temp root, its path
    /// is NOT allowlisted, so it is genuinely swept.
    ///
    /// `tests/cli.rs`'s whole-fixture-tree sweep gives this a second,
    /// independent enforcement point: because the fixture contributes zero
    /// findings, that test's exact `4 findings / exit 2` assertions stay true
    /// and go red if δ-A ever over-fires.
    #[test]
    fn committed_allow_dead_code_fixture_contributes_zero_findings() {
        let findings = check_committed_fixture("scenario14_allow_dead_code_deferral.rs", None);
        assert!(
            findings.is_empty(),
            "the δ-A negative fixture must contribute ZERO findings; got {findings:?}"
        );
    }

    /// §8.1 lane δ-B end-to-end through `check()` — the user-observable signal
    /// this task exists to deliver, shaped after
    /// `crates/reify-core/src/diagnostics.rs`'s `HexWedgeMeshOutcome` rustdoc
    /// ("blocked on VolumeMesh realization (task #2947)", cite `cancelled`).
    ///
    /// An ordinary comment that both defers work and names the task routes
    /// through the UNCHANGED β liveness lane: terminal, it is a High
    /// `orphaned:` finding. Non-terminal, it is silent. A benign
    /// explanatory comment — the dominant class in any real corpus — is silent
    /// regardless. δ-B emits no structural kind, so unlike δ-A there is no
    /// `untracked:` case to assert: an uncited deferral comment simply is not a
    /// candidate.
    #[test]
    fn check_delta_b_cited_deferral_lane() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();

        write_file(
            root,
            "cited.rs",
            "/// — that wiring is blocked on VolumeMesh realization (task #2947), mirroring\nfn f() {}\n",
        );
        write_file(
            root,
            "live.rs",
            "/// hydration is deferred to task #5235 landing first\nfn g() {}\n",
        );
        write_file(
            root,
            "benign.rs",
            "/// Maps each wedge outcome onto its diagnostic code (task #2947).\nfn h() {}\n",
        );

        let git = MockGitOps::new();
        let tracked = listing(vec![
            "cited.rs".to_string(),
            "live.rs".to_string(),
            "benign.rs".to_string(),
        ]);

        let jc = MockJCodemunchOps::new();
        // #2947 terminal (cancelled) → orphaned; #5235 non-terminal → silent.
        let ctx = AuditContext::new(root.to_path_buf(), &git, &jc)
            .with_status_source(task_store::open(&[("2947", "cancelled"), ("5235", "pending")]));

        let findings = reify_audit::ptodo::check(&ctx, &tracked);

        let for_path = |p: &str| -> Option<&Finding> {
            findings.iter().find(|f| f.subject_key() == p)
        };

        let cited = for_path("cited.rs")
            .unwrap_or_else(|| panic!("expected orphaned finding for cited.rs; got {findings:?}"));
        assert_eq!(cited.pattern(), Pattern::PTodo);
        assert_eq!(cited.severity(), Severity::High); // task η: orphaned → High
        assert!(
            cited.summary().starts_with("orphaned:"),
            "summary must start with 'orphaned:': {}",
            cited.summary()
        );
        assert!(
            cited.summary().contains("#2947"),
            "summary must carry the cite id: {}",
            cited.summary()
        );
        assert!(
            cited.summary().contains("cancelled"),
            "summary must carry the terminal status: {}",
            cited.summary()
        );

        assert!(
            for_path("live.rs").is_none(),
            "a deferral citing a NON-terminal task must yield NO finding; got {findings:?}"
        );
        assert!(
            for_path("benign.rs").is_none(),
            "an explanatory comment with a cite but no deferral prose must yield NO finding; got {findings:?}"
        );
        assert_eq!(
            findings.len(),
            1,
            "exactly one δ-B finding expected (cited.rs only); got {findings:?}"
        );
    }

    /// FP guard at the fixture level for δ-B, mirroring
    /// `committed_allow_dead_code_fixture_contributes_zero_findings`: the
    /// committed `scenario20_delta_b_cited_deferral.rs` fixture is entirely
    /// NEGATIVE — every line must fail at least one of the lane's guards.
    ///
    /// This is the enforcement point that matters most for δ-B, because the
    /// lane was rejected once already (task #6087) at a 48% false-positive
    /// rate. The real class-(a) identifier sites and class-(b) PRD-relative
    /// sites ARE live in-tree, and are pinned verbatim at unit level in
    /// src/ptodo.rs; this fixture pins the same shapes through the whole
    /// `check()` pipeline, where an over-fire would actually reach the merge
    /// gate.
    ///
    /// It lives under the already-allowlisted `crates/reify-audit/` prefix, so
    /// the live sweep never sees it and it cannot pollute the §6.6 baseline;
    /// copied here into a temp root, its path is NOT allowlisted, so it IS
    /// genuinely swept.
    ///
    /// `tests/cli.rs`'s whole-fixture-tree sweep gives this a second,
    /// independent enforcement point: because the fixture contributes zero
    /// findings, that test's exact finding-count and exit-code assertions stay
    /// true and go red if δ-B ever over-fires.
    #[test]
    fn committed_delta_b_fixture_contributes_zero_findings() {
        // Give every id the fixture cites a TERMINAL status wherever one is
        // safe. `done`/`cancelled` is the worst case for this lane — it is what
        // turns a `Cited` entry into a High `orphaned` finding — so the
        // fixture's silence is proof the GUARDS held, not an artefact of a
        // missing or still-live task row.
        //
        // #7777 is the discriminating class-(d) cite: the G-allow lane exempts
        // it under its own rule (c) (`PRD ` immediately left), so seeding it
        // terminal isolates δ-B's `g_allow_marker_body` guard as the ONLY thing
        // preventing a finding on that line.
        //
        // #4092 / #3429 are the OWNER-LESS class-(d) seam: the G-allow lane
        // exempts both as provenance (rule (a) "(done)", rule (b) "re-homed
        // from cancelled"), so it has no owner to resolve; seeding them
        // terminal isolates δ-B's guard as the only thing keeping that line
        // silent.
        //
        // #5235 is the exception, and deliberately non-terminal. It is the
        // owner cite of the VERBATIM live G-allow shape, which rule (c) does NOT
        // exempt — so a terminal #5235 would make the independent G-allow lane
        // fire `g-allow-orphaned` on that line, breaking this fixture's
        // zero-findings contract for a reason that has nothing to do with δ-B.
        // Live today it is `pending`, and the fixture mirrors that.
        let findings = check_committed_fixture(
            "scenario20_delta_b_cited_deferral.rs",
            Some(&[
                ("2326", "done"),
                ("2330", "done"),
                ("2335", "done"),
                ("4739", "done"),
                ("7777", "done"),
                ("4092", "done"),
                ("3429", "cancelled"),
                ("5235", "pending"),
            ]),
        );
        assert!(
            findings.is_empty(),
            "the δ-B negative fixture must contribute ZERO findings; got {findings:?}"
        );
    }

    /// The committed δ-C positive fixture, and the four owner-position lines
    /// in it that name the promised owner #4578 — one per rule (L, legacy L,
    /// R, S), each identified by a fragment of its text.
    const PROMISE_FIXTURE: &str = "scenario21_prose_promise.rs";
    const PROMISE_OWNER_LINES: [&str; 4] = [
        "is owned by #4578.",
        "deferred to task 4578 and",
        "Task 4578 will grow",
        "until #4578 lands the",
    ];

    /// §8.1 lane δ-C end-to-end through `check()`: with the promised owner
    /// terminal, each owner-position line is one High `orphaned` finding. The
    /// three provenance mentions of the SAME id and the live-owner line are
    /// silent, so the lane reads a cite's role, not the bare id.
    #[test]
    fn committed_prose_promise_fixture_orphans_each_owner_line() {
        let findings = check_committed_fixture(
            PROMISE_FIXTURE,
            Some(&[("4578", "done"), ("7097", "pending")]),
        );

        for f in &findings {
            assert_eq!(f.pattern(), Pattern::PTodo);
            assert_eq!(f.severity(), Severity::High, "orphaned → High: {}", f.summary());
            for needle in ["orphaned:", "#4578", "status=done"] {
                assert!(f.summary().contains(needle), "summary must carry {needle:?}: {}", f.summary());
            }
        }
        for line in PROMISE_OWNER_LINES {
            let hits = findings.iter().filter(|f| f.summary().contains(line)).count();
            assert_eq!(hits, 1, "exactly one finding for the owner line {line:?}; got {findings:?}");
        }
        assert_eq!(
            findings.len(),
            PROMISE_OWNER_LINES.len(),
            "one finding per owner line, none for provenance or the live owner; got {findings:?}"
        );
    }

    /// A promise whose owner is still open is honest: no finding.
    #[test]
    fn committed_prose_promise_fixture_is_silent_when_owner_live() {
        let findings = check_committed_fixture(
            PROMISE_FIXTURE,
            Some(&[("4578", "pending"), ("7097", "pending")]),
        );
        assert!(findings.is_empty(), "a live owner keeps every promise silent; got {findings:?}");
    }

    /// PRD §19: with no status source, δ-C contributes nothing — it adds no entry to
    /// the DB-absent structural ratchet.
    #[test]
    fn committed_prose_promise_fixture_is_silent_when_db_absent() {
        let findings = check_committed_fixture(PROMISE_FIXTURE, None);
        assert!(findings.is_empty(), "δ-C is invisible DB-absent; got {findings:?}");
    }

    /// FP guard at the fixture level for δ-C: the committed
    /// `scenario22_prose_promise_negatives.rs` is entirely NEGATIVE, one block
    /// per measured false-positive class. Every cited id is TERMINAL,
    /// the worst case, so silence proves the grammar held. #7778 is the
    /// discriminating G-allow cite: that lane exempts it as provenance, so
    /// δ-C's `g_allow_marker_body` guard is the only thing keeping it silent.
    #[test]
    fn committed_prose_promise_negatives_fixture_contributes_zero_findings() {
        let findings = check_committed_fixture(
            "scenario22_prose_promise_negatives.rs",
            Some(&[
                ("10", "done"),
                ("3441", "done"),
                ("4168", "done"),
                ("4578", "done"),
                ("5907", "cancelled"),
                ("5951", "done"),
                ("6082", "done"),
                ("6890", "done"),
                ("7778", "done"),
            ]),
        );
        assert!(
            findings.is_empty(),
            "the δ-C negative fixture must contribute ZERO findings; got {findings:?}"
        );
    }

    /// The `SweptLang` axis end to end: δ-C reads `//` comments in every
    /// `//`-comment language and in no `#`-comment one.
    #[test]
    fn check_delta_c_applies_to_slash_comment_languages_only() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        let slash = ["a.ri", "a.ts", "a.tsx", "a.js", "a.rs"];
        let hash = ["a.sh", "a.py"];
        for path in slash.iter().chain(&hash) {
            write_file(root, path, "// growth is owned by #4578\n");
        }

        let paths: Vec<&str> = slash.iter().chain(&hash).copied().collect();
        let (git, jc, tracked) = mock_ops(&paths);
        let ctx = AuditContext::new(root.to_path_buf(), &git, &jc)
            .with_status_source(task_store::open(&[("4578", "cancelled")]));
        let findings = reify_audit::ptodo::check(&ctx, &tracked);

        let mut flagged: Vec<&str> = findings
            .iter()
            .filter(|f| f.summary().starts_with("orphaned:") && f.summary().contains("#4578"))
            .map(|f| f.subject_key())
            .collect();
        flagged.sort_unstable();
        let mut expected = slash.to_vec();
        expected.sort_unstable();
        assert_eq!(flagged, expected, "one orphaned finding per `//`-comment file; got {findings:?}");
        assert_eq!(findings.len(), slash.len(), "nothing for `#`-comment files; got {findings:?}");
    }

    /// The committed fixture carrying two tracking claims: one names no task,
    /// the other is discharged by a canonical cite.
    const PHANTOM_FIXTURE: &str = "scenario05_phantom_tracking.rs";
    const UNCITED_PHANTOM_CLAIM: &str = "// tracked as a follow-up task";
    const DISCHARGED_PHANTOM_CLAIM: &str = "// tracked separately as #5555";

    /// Assert `findings` holds exactly one `phantom-tracking` finding, on the
    /// UNCITED claim, at Medium.
    fn assert_single_uncited_phantom_finding(findings: &[Finding]) {
        let phantoms: Vec<&Finding> = findings
            .iter()
            .filter(|f| f.summary().starts_with("phantom-tracking:"))
            .collect();
        assert_eq!(
            phantoms.len(),
            1,
            "exactly one phantom-tracking finding; got {findings:?}"
        );
        let phantom = phantoms[0];
        assert!(
            phantom.summary().contains(UNCITED_PHANTOM_CLAIM),
            "the phantom-tracking finding must be the uncited claim: {}",
            phantom.summary()
        );
        assert_eq!(phantom.pattern(), Pattern::PTodo);
        assert_eq!(phantom.severity(), Severity::Medium);
    }

    /// PRD §19(d): a phantom-tracking phrase discharged by a canonical cite is
    /// liveness-checked like any other tracked marker. Terminal, the
    /// discharged claim is a High `orphaned` finding beside the uncited claim's
    /// structural `phantom-tracking` one.
    #[test]
    fn committed_phantom_fixture_discharged_cite_is_orphaned_when_terminal() {
        let findings = check_committed_fixture(PHANTOM_FIXTURE, Some(&[("5555", "done")]));

        assert_single_uncited_phantom_finding(&findings);
        let orphaned = findings
            .iter()
            .find(|f| f.summary().starts_with("orphaned:"))
            .unwrap_or_else(|| {
                panic!("expected an orphaned finding for the discharged claim; got {findings:?}")
            });
        assert_eq!(orphaned.pattern(), Pattern::PTodo);
        assert_eq!(orphaned.severity(), Severity::High);
        for needle in ["#5555", "status=done", DISCHARGED_PHANTOM_CLAIM] {
            assert!(
                orphaned.summary().contains(needle),
                "orphaned summary must carry {needle:?}: {}",
                orphaned.summary()
            );
        }
        assert_eq!(
            findings.len(),
            2,
            "phantom-tracking + orphaned only; got {findings:?}"
        );
    }

    /// A discharged claim whose cite is still live reports nothing: the only
    /// finding is the uncited claim's structural one.
    #[test]
    fn committed_phantom_fixture_discharged_cite_is_silent_when_live() {
        let findings = check_committed_fixture(PHANTOM_FIXTURE, Some(&[("5555", "pending")]));

        assert_single_uncited_phantom_finding(&findings);
        assert_eq!(findings.len(), 1, "phantom-tracking only; got {findings:?}");
    }

    /// With no status source the liveness lane degrades, so a discharged claim
    /// reports nothing — the property that keeps the DB-absent §6.6 baseline
    /// unchanged by the discharged population.
    #[test]
    fn committed_phantom_fixture_discharged_cite_is_silent_when_db_absent() {
        let findings = check_committed_fixture(PHANTOM_FIXTURE, None);

        assert_single_uncited_phantom_finding(&findings);
        for f in &findings {
            assert!(
                !f.summary().starts_with("orphaned:")
                    && !f.summary().starts_with("unknown-id:")
                    && !f.summary().starts_with("parked-on-anchor:"),
                "no liveness finding may be emitted when the DB is absent; got {:?}",
                f.summary()
            );
        }
        assert_eq!(findings.len(), 1, "phantom-tracking only; got {findings:?}");
    }

    /// ζ inverse lane: end-to-end `check()` integration. The corpus holds a
    /// task, pending in the statuses, whose metadata.files lists:
    ///   - a DELETED path (mock: absent from tracked, git has history)
    ///   - an EXISTING directory (mock: dir-prefix of a tracked file → FP guard)
    ///   - a TO-BE-CREATED path (mock: absent from tracked, git has no history)
    ///
    /// Asserts exactly one `task-cites-deleted-path` finding for the deleted
    /// path (carrying the task id, path, and commit sha), and NONE for the
    /// directory or to-be-created path. Also asserts that structural findings
    /// from a co-seeded untracked.rs still coexist.
    ///
    #[test]
    fn check_runs_inverse_lane_for_deleted_metadata_paths() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();

        // Structural offender that must coexist with the inverse finding.
        write_file(root, "untracked.rs", "// TODO: wire this\n");

        // tracked set: contains a file under "crates/existing" (dir prefix FP
        // guard), but NOT "crates/deleted/mod.rs" (deleted) or "crates/new_module.rs".
        let mut git = MockGitOps::new();
        let tracked = listing(vec![
            "untracked.rs".to_string(),
            "crates/existing/src/lib.rs".to_string(),
        ]);

        // Git history: deleted path has a commit; new path has none (never existed).
        git.set_last_commit_for_path(
            "crates/deleted/mod.rs",
            reify_audit::GitCommit {
                sha: "deadbeef".to_string(),
                subject: "delete crates/deleted/mod.rs".to_string(),
            },
        );
        // "crates/new_module.rs" is NOT set in the mock → returns None → no finding.

        let jc = MockJCodemunchOps::new();
        // A pending task whose metadata.files names a deleted path, an existing
        // directory, and a new (never) path.
        let ctx = AuditContext::new(root.to_path_buf(), &git, &jc)
            .with_tasks(task_store::corpus([task_with_files(
                "99",
                "pending",
                &["crates/deleted/mod.rs", "crates/existing", "crates/new_module.rs"],
            )]))
            .with_status_source(task_store::open(&[("99", "pending")]));

        let findings = reify_audit::ptodo::check(&ctx, &tracked);

        // Structural finding must still be present.
        assert!(
            findings.iter().any(|f| {
                f.subject_key() == "untracked.rs"
                    && f.summary().starts_with("untracked:")
            }),
            "structural untracked finding must be present; findings={findings:?}"
        );

        // Inverse: exactly one task-cites-deleted-path finding for the deleted path.
        let inverse_findings: Vec<&Finding> = findings
            .iter()
            .filter(|f| f.summary().starts_with("task-cites-deleted-path:"))
            .collect();
        assert_eq!(
            inverse_findings.len(),
            1,
            "expected exactly one task-cites-deleted-path finding; got {findings:?}"
        );
        let inv = inverse_findings[0];
        assert_eq!(inv.pattern(), Pattern::PTodo, "pattern: {inv:?}");
        assert_eq!(inv.severity(), Severity::Medium, "severity: {inv:?}");
        assert_eq!(inv.subject_key(), "99", "task_id must be the task id: {inv:?}");
        assert!(
            inv.summary().contains("crates/deleted/mod.rs"),
            "summary must contain the path: {}",
            inv.summary()
        );
        assert!(
            inv.summary().contains("deadbeef"),
            "summary must contain the commit sha: {}",
            inv.summary()
        );

        // FP guard: no finding for the directory "crates/existing".
        assert!(
            !findings.iter().any(|f| f.summary().contains("crates/existing")),
            "no finding must reference the existing directory; findings={findings:?}"
        );

        // To-be-created: no finding for "crates/new_module.rs".
        assert!(
            !findings.iter().any(|f| f.summary().contains("crates/new_module.rs")),
            "no finding for a never-existed path; findings={findings:?}"
        );
    }

    /// Sweep a marker-free tree whose corpus holds pending task #5485 citing a
    /// never-existed fixture under the deprecated `docs/prds/**/fixtures/`
    /// directory, and return its `task-cites-deprecated-dir` findings.
    /// `source` is the run's status source; `None` leaves none at all.
    fn deprecated_dir_findings(source: Option<StatusSource>) -> Vec<Finding> {
        const SANCTIONED: &str = "tests/prd-gate/fixtures/deprecated_dir_probe.ri";
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        write_file(root, SANCTIONED, "part p {}\n");

        let (git, jc, tracked) = mock_ops(&[SANCTIONED]);
        let mut ctx = AuditContext::new(root.to_path_buf(), &git, &jc).with_tasks(
            task_store::corpus([task_with_files(
                "5485",
                "pending",
                &["docs/prds/v0_6/fixtures/deprecated_dir_probe.ri"],
            )]),
        );
        if let Some(source) = source {
            ctx = ctx.with_status_source(source);
        }
        let (findings, _stats) = reify_audit::ptodo::check_with_stats(&ctx, &tracked);
        findings
            .into_iter()
            .filter(|f| f.kind() == Kind::PTodo(PtodoKind::TaskCitesDeprecatedDir))
            .collect()
    }

    /// End to end: with the task statuses read, the inverse lane reports the
    /// deprecated cite once, keyed to the citing task.
    #[test]
    fn check_reports_a_cite_under_a_deprecated_dir() {
        let findings = deprecated_dir_findings(Some(task_store::open(&[("5485", "pending")])));

        assert_eq!(
            findings.iter().map(Finding::subject_key).collect::<Vec<_>>(),
            vec!["5485"],
            "exactly one task-cites-deprecated-dir finding, for #5485; got {findings:?}"
        );
    }

    /// The kind is DB-dependent (§6.7/§19): with no status source it degrades
    /// with the other status lanes and reports nothing.
    #[test]
    fn check_without_a_status_source_reports_no_deprecated_dir_cite() {
        let findings = deprecated_dir_findings(None);

        assert!(findings.is_empty(), "no status source, no inverse lane; got {findings:?}");
    }

    /// Sweep a tree on which every status lane has a finding to make — an
    /// orphaned cite (β), a G-allow owner cite to a terminal task, and a corpus
    /// task citing a deleted path (ζ) — beside one untracked marker (α).
    /// `source` is the run's status source; `None` leaves the context's
    /// default, which is no source at all.
    fn sweep_status_lane_tree(source: Option<StatusSource>) -> (Vec<Finding>, ScanStats) {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        write_file(root, "cited.rs", "// TODO(#4444): x\n");
        write_file(root, "owner.rs", "// G-allow: task #1234 const-slice registry\n");
        write_file(root, "untracked.rs", "// TODO: wire\n");

        let (mut git, jc, tracked) = mock_ops(&["cited.rs", "owner.rs", "untracked.rs"]);
        git.set_last_commit_for_path(
            "crates/deleted/mod.rs",
            reify_audit::GitCommit {
                sha: "deadbeef".to_string(),
                subject: "delete crates/deleted/mod.rs".to_string(),
            },
        );
        let mut ctx = AuditContext::new(root.to_path_buf(), &git, &jc).with_tasks(
            task_store::corpus([task_with_files("99", "pending", &["crates/deleted/mod.rs"])]),
        );
        if let Some(source) = source {
            ctx = ctx.with_status_source(source);
        }
        reify_audit::ptodo::check_with_stats(&ctx, &tracked)
    }

    /// The `(subject, kind)` of each finding, in emitted order.
    fn subjects_and_kinds(findings: &[Finding]) -> Vec<(&str, Kind)> {
        findings.iter().map(|f| (f.subject_key(), f.kind())).collect()
    }

    /// With an open status source all three status lanes run beside the
    /// structural one, and the scan evidence records that the statuses were
    /// read.
    #[test]
    fn check_with_stats_reads_an_open_status_source() {
        let (findings, stats) = sweep_status_lane_tree(Some(task_store::open(&[
            ("4444", "done"),
            ("1234", "done"),
            ("99", "pending"),
        ])));

        assert_eq!(stats.tasks_db, DbUse::Read, "{stats:?}");
        assert_eq!(
            subjects_and_kinds(&findings),
            vec![
                ("cited.rs", Kind::PTodo(PtodoKind::Orphaned)),
                ("owner.rs", Kind::PTodo(PtodoKind::GAllowOrphaned)),
                ("untracked.rs", Kind::PTodo(PtodoKind::Untracked)),
                ("99", Kind::PTodo(PtodoKind::TaskCitesDeletedPath)),
            ],
            "every status lane must report beside the structural one; got {findings:?}"
        );
    }

    /// §6.7 degradation: a run that opened no status source skips the
    /// liveness, inverse and G-allow lanes together — the corpus alone drives
    /// none of them — while the structural lane still reports, and the scan
    /// evidence records that no statuses were read.
    #[test]
    fn check_with_stats_without_a_status_source_skips_every_status_lane() {
        let (findings, stats) = sweep_status_lane_tree(None);

        assert_eq!(stats.tasks_db, DbUse::NotRead, "{stats:?}");
        assert_eq!(
            subjects_and_kinds(&findings),
            vec![("untracked.rs", Kind::PTodo(PtodoKind::Untracked))],
            "only the structural finding may survive; got {findings:?}"
        );
    }

    /// An explicitly unavailable status source degrades exactly like an
    /// unopened one.
    #[test]
    fn check_with_stats_with_an_unavailable_status_source_skips_every_status_lane() {
        let (findings, stats) = sweep_status_lane_tree(Some(StatusSource::Unavailable {
            cause: "fused-memory unreachable".to_string(),
        }));

        assert_eq!(stats.tasks_db, DbUse::NotRead, "{stats:?}");
        assert_eq!(
            subjects_and_kinds(&findings),
            vec![("untracked.rs", Kind::PTodo(PtodoKind::Untracked))],
            "only the structural finding may survive; got {findings:?}"
        );
    }

    /// Liveness-lane integration: the 6 SWEPT perf-marker files (real content
    /// copied into a tempdir) must produce ZERO orphaned #4590 findings after the
    /// retarget to the live anchor #4592. A synthetic `// TODO(#4590)` positive
    /// control asserts the fixture statuses + orphaned classification are live
    /// (prevents a vacuously-green result if the statuses are lost or markers
    /// graduate).
    ///
    /// RED (step-1): real files still cite the terminal task #4590 → orphaned
    ///   findings fire → assertion (a) fails.
    /// GREEN (step-2): cites retargeted to in-progress #4592 → no orphaned
    ///   finding for the real files; control is still orphaned.
    #[test]
    fn perf_anchor_v3_perf_cites_resolve_live() {
        let ws_root = reify_test_support::workspace_root::workspace_root();

        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();

        // The 6 SWEPT perf-marker files (workspace-relative paths).
        // NOTE: two additional files were also retargeted #4590→#4592 as correctness
        // hygiene (crates/reify-audit/src/p1_producer_orphan.rs:53 and
        // crates/reify-audit/src/p2_consumer_stub.rs:408) but are intentionally
        // excluded from this liveness guard.  The PTODO detector allowlists the
        // entire crates/reify-audit/ subtree (§6.8), so it never emits findings for
        // those files regardless of which task id they cite.  Including them in
        // swept_paths would cause the "no orphaned" assertion to pass trivially
        // (detector skipped them, not that the cite is correct), providing false
        // confidence.  Regressions in the two audit-crate markers are caught instead
        // by a live /audit run.
        let swept_paths = [
            "crates/reify-eval/src/engine_purposes.rs",
            "crates/reify-eval/src/dispatcher.rs",
            "crates/reify-eval/src/engine_eval.rs",
            "crates/reify-kernel-fidget/src/kernel.rs",
            "crates/reify-expr/src/analysis.rs",
            "crates/reify-expr/src/calculus.rs",
        ];

        // Copy real file content into tempdir (skip gracefully if gone).
        let mut tracked_paths: Vec<String> = Vec::new();
        for rel_path in &swept_paths {
            let src = ws_root.join(rel_path);
            if src.exists() {
                let content = std::fs::read_to_string(&src)
                    .unwrap_or_else(|e| panic!("read {}: {}", src.display(), e));
                write_file(root, rel_path, &content);
                tracked_paths.push(rel_path.to_string());
            }
        }

        // Synthetic positive-control: always orphaned (4590 stays done).
        write_file(root, "zzz_ptodo_control.rs", "// TODO(#4590): orphan control\n");
        tracked_paths.push("zzz_ptodo_control.rs".to_string());

        // Guard: assert all 6 real swept files are present + the 1 control file.
        // Renames/moves cause src.exists() to fail → fewer real files → caught here.
        // Graduations (file deleted when improvement lands) require updating this count
        // and swept_paths to reflect the remaining markers.
        assert!(
            tracked_paths.len() >= 7,
            "expected 6 real swept files + 1 control in tracked_paths, got {}; \
             if a swept file was renamed/moved update swept_paths; \
             if all 6 have graduated, delete this test",
            tracked_paths.len()
        );

        let git = MockGitOps::new();
        let tracked = listing(tracked_paths);

        let jc = MockJCodemunchOps::new();
        // Fixture statuses: 4590=done (terminal), 4592=in-progress (live).
        let ctx = AuditContext::new(root.to_path_buf(), &git, &jc)
            .with_status_source(task_store::open(&[("4590", "done"), ("4592", "in-progress")]));

        let findings = reify_audit::ptodo::check(&ctx, &tracked);

        // (a) No real swept perf file may produce an orphaned #4590 finding.
        //     RED: real files cite #4590 (done) → orphaned fires → assertion fails.
        //     GREEN: after retarget to #4592 (in-progress) → no orphaned finding.
        //     Match "#4590 " (with trailing space) not bare "#4590" to avoid false
        //     positives from longer ids such as #45900 (summary format: "… #NNN status=…").
        for path in &swept_paths {
            let has_orphaned_4590 = findings.iter().any(|f| {
                f.summary().starts_with("orphaned:")
                    && f.summary().contains("#4590 ")
                    && f.subject_key() == *path
            });
            assert!(
                !has_orphaned_4590,
                "real perf file {path} must NOT produce an orphaned #4590 finding \
                 after retarget to #4592; findings={findings:?}"
            );
        }

        // (b) The synthetic control file MUST produce an orphaned #4590 finding
        //     (proves the fixture statuses are live and orphaned classification fires).
        //     Match "#4590 " (trailing space) to pin the exact id token, not a prefix.
        let control_orphaned = findings.iter().any(|f| {
            f.summary().starts_with("orphaned:")
                && f.summary().contains("#4590 ")
                && f.summary().contains("done")
                && f.subject_key() == "zzz_ptodo_control.rs"
        });
        assert!(
            control_orphaned,
            "zzz_ptodo_control.rs must produce an orphaned #4590 finding (test has teeth); \
             findings={findings:?}"
        );
    }

    /// A bare `#[ignore]` (no reason string) emits a `bare-ignore:` finding
    /// with Severity::High (task η, #4559).
    #[test]
    fn bare_ignore_is_high() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();

        write_file(root, "bare.rs", "#[ignore]\nfn t() {}\n");

        let git = MockGitOps::new();
        let tracked = listing(vec!["bare.rs".to_string()]);

        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(root.to_path_buf(), &git, &jc);

        let findings = reify_audit::ptodo::check(&ctx, &tracked);

        assert_eq!(
            findings.len(),
            1,
            "expected exactly one bare-ignore finding; got {findings:?}"
        );
        let f = &findings[0];
        assert_eq!(f.pattern(), Pattern::PTodo, "pattern: {f:?}");
        assert_eq!(f.severity(), Severity::High, "bare-ignore must be High: {f:?}");
        assert_eq!(
            f.evidence()[0],
            EvidenceRef::FileLine { path: "bare.rs".to_string(), line: 1, symbol: None },
        );
        assert_eq!(f.line(), Some(1));
        assert!(
            f.summary().starts_with("bare-ignore:"),
            "summary must start with bare-ignore: {}",
            f.summary()
        );
    }

    // ---------------------------------------------------------------
    // §6.6 scan evidence — `check_with_stats` / `ScanStats` (task #6241)
    //
    // These pin the RUN evidence the §6.6 vacuity floor keys on. The
    // rationale lives in docs/prds/reify-audit-ptodo-detector.md §6.6;
    // it is deliberately not restated here.
    // ---------------------------------------------------------------

    /// Build the standard tempdir-backed `AuditContext` fixture pieces, with
    /// `paths` as the tracked-file listing handed to the detector. Returns
    /// owned `(git, conn, jc, tracked)`; the caller assembles the
    /// `AuditContext` so the borrows stay local to it.
    fn mock_ops(paths: &[&str]) -> (MockGitOps, MockJCodemunchOps, TrackedFiles) {
        let tracked = listing(paths.iter().map(|s| s.to_string()).collect());
        (MockGitOps::new(), MockJCodemunchOps::new(), tracked)
    }

    /// Stage the mixed fixture shared by the counting-contract and delegation
    /// tests: two marker-bearing swept files, one allowlisted-prefix path, one
    /// non-swept path, one marker-free swept file, and one tracked path that is
    /// deliberately NOT written to disk (unreadable → skipped fail-safe).
    ///
    /// Ground truth for the assertions below:
    ///   swept & non-allowlisted & readable = { alpha.rs, beta.rs, clean.rs } → 3
    ///   scan_file-classified marker lines   = 2 (alpha) + 1 (beta) + 0 (clean) → 3
    fn write_mixed_fixture(root: &Path) -> Vec<&'static str> {
        // alpha.rs: two classified lines — one Structural(Untracked), one Cited.
        write_file(root, "alpha.rs", "// TODO: wire this up\n// TODO(#4553): already cited\n");
        // beta.rs: one classified line, plus a plain line that classifies to nothing.
        write_file(root, "beta.rs", "fn beta() {}\n// FIXME: broken here\n");
        // Allowlisted prefix (§6.8) → never read, never counted.
        write_file(root, "crates/reify-audit/allowlisted.rs", "// TODO: allowlisted self\n");
        // Non-swept extension → never read, never counted.
        write_file(root, "notes.md", "// TODO: in a non-swept doc\n");
        // Swept and read, but carries zero markers → counted as scanned, 0 markers.
        write_file(root, "clean.rs", "fn clean() -> u32 { 7 }\n");
        // NOTE: "missing.rs" is intentionally absent from disk.
        vec![
            "alpha.rs",
            "beta.rs",
            "crates/reify-audit/allowlisted.rs",
            "notes.md",
            "clean.rs",
            "missing.rs",
        ]
    }

    /// (i) COUNTING CONTRACT — `files_scanned` counts exactly the tracked paths
    /// that survived `is_swept_ext && !is_allowlisted` AND were read
    /// successfully (so it excludes the allowlisted path, the non-swept path
    /// and the missing one, and INCLUDES the marker-free file);
    /// `markers_examined` counts every `scan_file`-classified line (Structural
    /// and Cited alike) across exactly those files.
    #[test]
    fn check_with_stats_counts_scanned_files_and_examined_markers() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        let paths = write_mixed_fixture(root);

        let (git, jc, tracked) = mock_ops(&paths);
        let ctx = AuditContext::new(root.to_path_buf(), &git, &jc);

        let (_findings, stats) = reify_audit::ptodo::check_with_stats(&ctx, &tracked);

        assert_eq!(
            stats.files_scanned, 3,
            "files_scanned must count exactly the swept, non-allowlisted, readable \
             paths (alpha.rs, beta.rs, clean.rs) — excluding the allowlisted prefix, \
             the non-swept .md and the tracked-but-missing path; got {stats:?}"
        );
        assert_eq!(
            stats.markers_examined, 3,
            "markers_examined must count every scan_file-classified line \
             (2 in alpha.rs + 1 in beta.rs + 0 in clean.rs); got {stats:?}"
        );
    }

    /// (ii) DECOUPLING PROPERTY — the load-bearing one for task #6241: a tree
    /// of swept files carrying NO markers yields zero findings yet still proves
    /// the detector RAN (`files_scanned >= 1`, `markers_examined == 0`). This is
    /// the "detector ran, tree is clean" partition that a floor on the live
    /// finding count cannot distinguish from "detector did not run".
    #[test]
    fn check_with_stats_proves_the_run_on_a_clean_tree() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();

        write_file(root, "clean_a.rs", "fn a() -> u32 { 1 }\n");
        write_file(root, "clean_b.rs", "pub fn b() {}\n");

        let (git, jc, tracked) = mock_ops(&["clean_a.rs", "clean_b.rs"]);
        let ctx = AuditContext::new(root.to_path_buf(), &git, &jc);

        let (findings, stats) = reify_audit::ptodo::check_with_stats(&ctx, &tracked);

        assert!(
            findings.is_empty(),
            "a marker-free tree must yield zero findings; got {findings:?}"
        );
        assert_eq!(
            stats.files_scanned, 2,
            "both marker-free swept files must still count as scanned: {stats:?}"
        );
        assert!(
            stats.files_scanned >= 1,
            "scan evidence must be non-vacuous on a clean tree: {stats:?}"
        );
        assert_eq!(
            stats.markers_examined, 0,
            "a marker-free tree examines no markers: {stats:?}"
        );
    }

    /// (iii) DELEGATION — `check` stays a pure projection of `check_with_stats`,
    /// so the four existing call sites see byte-identical behaviour.
    ///
    /// Today `check` is literally `check_with_stats(ctx).0`, so this can only
    /// go RED if someone reimplements it as a SEPARATE sweep — which is exactly
    /// the drift it guards, and the only shape that could diverge silently.  It
    /// therefore compares whole `Finding`s (`Finding: PartialEq`), not just
    /// their summaries: a second sweep could agree on every summary while
    /// diverging on `severity`, `task_id`, `pattern` or `evidence`, and a
    /// summaries-only assert would wave that through.
    #[test]
    fn check_is_the_findings_projection_of_check_with_stats() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        let paths = write_mixed_fixture(root);

        let (git, jc, tracked) = mock_ops(&paths);
        let ctx = AuditContext::new(root.to_path_buf(), &git, &jc);

        let (with_stats, _stats) = reify_audit::ptodo::check_with_stats(&ctx, &tracked);
        let plain = reify_audit::ptodo::check(&ctx, &tracked);

        // Whole-value equality: same order, same count, and every field of
        // every Finding — not just the summaries.
        assert_eq!(
            with_stats, plain,
            "check() must be the exact findings projection of check_with_stats()"
        );
        // Guard against a vacuous comparison: the fixture does produce findings.
        assert!(
            !plain.is_empty(),
            "fixture must yield at least one finding or this assertion is vacuous"
        );
    }
}

/// `check`'s ordering and fingerprints, read from the findings' fields.
mod field_reads {
    use super::*;
    use reify_audit::{GitCommit, TaskMetadata};
    use std::collections::BTreeSet;

    /// Runs `check` over `files` (all tracked) with `statuses` open and
    /// `tasks` as the corpus, plus the git answers `configure` adds.
    fn check_tree(
        files: &[(&str, &str)],
        statuses: &[(&str, &str)],
        tasks: Vec<TaskMetadata>,
        configure: impl FnOnce(&mut MockGitOps),
    ) -> Vec<Finding> {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        for (path, content) in files {
            write_file(root, path, content);
        }
        let mut git = MockGitOps::new();
        let tracked = listing(files.iter().map(|(path, _)| path.to_string()).collect());
        configure(&mut git);
        let jc = MockJCodemunchOps::new();
        let ctx = AuditContext::new(root.to_path_buf(), &git, &jc)
            .with_tasks(task_store::corpus(tasks))
            .with_status_source(task_store::open(statuses));
        reify_audit::ptodo::check(&ctx, &tracked)
    }

    /// One tree whose sweep yields every PTODO kind.
    fn every_kind_findings() -> Vec<Finding> {
        check_tree(
            &[
                ("untracked.rs", "// TODO: wire   this\n"),
                ("malformed.rs", "// TODO(task δ): migrate\n"),
                ("phantom.rs", "// tracked as a follow-up task\n"),
                ("bare_ignore.rs", "#[ignore]\nfn f() {}\n"),
                ("orphaned.rs", "// TODO(#4444): x\n"),
                ("parked.rs", "// TODO(#42): perf, see anchor\n"),
                ("unknown.rs", "// TODO(#9999): placeholder\n"),
                ("g_allow_orphaned.rs", "// G-allow: task #1234 const-slice registry\n"),
                ("g_allow_unknown.rs", "// G-allow: task #9998 unknown owner\n"),
                ("crates/new/old.rs", "fn moved() {}\n"),
            ],
            &[
                ("4444", "done"),
                ("42", "deferred"),
                ("1234", "done"),
                ("50", "pending"),
                ("51", "pending"),
                ("52", "pending"),
            ],
            vec![
                parked_task("42", "deferred"),
                task_with_files("50", "pending", &["crates/deleted.rs"]),
                task_with_files("51", "pending", &["crates/old.rs"]),
                task_with_files("52", "pending", &["docs/prds/v0_6/fixtures/x.ri"]),
            ],
            |git| {
                git.set_last_commit_for_path(
                    "crates/deleted.rs",
                    GitCommit { sha: "beef01".to_string(), subject: "rm crates/deleted.rs".to_string() },
                );
                git.set_last_commit_for_path(
                    "crates/old.rs",
                    GitCommit { sha: "abc123".to_string(), subject: "absorb old.rs".to_string() },
                );
                git.set_rename_target_for_path("crates/old.rs", "abc123", "crates/new/old.rs");
            },
        )
    }

    /// What the summary-parsing `ptodo::fingerprint` returned for
    /// [`every_kind_findings`], recorded before task 8808 deleted it. The
    /// `task-cites-deprecated-dir` row postdates that parser: task 6933 added
    /// the kind and recorded its `Finding::fingerprint`.
    const RECORDED_FINGERPRINTS: [&str; 12] = [
        "bare_ignore.rs :: bare-ignore :: #[ignore]",
        "g_allow_orphaned.rs :: g-allow-orphaned :: #1234 status=done: // G-allow: task #1234 const-slice registry",
        "g_allow_unknown.rs :: g-allow-unknown-id :: #9998: // G-allow: task #9998 unknown owner",
        "malformed.rs :: malformed-cite :: // TODO(task δ): migrate",
        "orphaned.rs :: orphaned :: #4444 status=done: // TODO(#4444): x",
        "parked.rs :: parked-on-anchor :: #42 status=deferred (do_not_complete): // TODO(#42): perf, see anchor",
        "phantom.rs :: phantom-tracking :: // tracked as a follow-up task",
        "unknown.rs :: unknown-id :: #9999: // TODO(#9999): placeholder",
        "untracked.rs :: untracked :: // TODO: wire this",
        "50 :: task-cites-deleted-path :: task #50 cites deleted path 'crates/deleted.rs' (last touched beef01)",
        "51 :: task-cites-renamed-path :: task #51 cites renamed path 'crates/old.rs' (renamed to 'crates/new/old.rs' in abc123)",
        "52 :: task-cites-deprecated-dir :: task #52 cites 'docs/prds/v0_6/fixtures/x.ri' under deprecated directory 'docs/prds/**/fixtures/' (standard: tests/prd-gate/README.md → \"Where fixtures live\")",
    ];

    #[test]
    fn every_ptodo_kind_keeps_its_recorded_fingerprint() {
        let findings = every_kind_findings();
        for kind in PtodoKind::ALL {
            assert!(
                findings.iter().any(|f| f.kind() == Kind::PTodo(*kind)),
                "the tree must yield a {kind:?} finding; got {findings:?}"
            );
        }

        let fingerprints: BTreeSet<String> = findings.iter().map(Finding::fingerprint).collect();
        let recorded: BTreeSet<String> =
            RECORDED_FINGERPRINTS.iter().map(|fp| fp.to_string()).collect();
        assert_eq!(fingerprints, recorded);
    }

    /// G-allow findings take their place in the path-keyed order by the line
    /// they carry, among the structural findings of the same file.
    #[test]
    fn g_allow_findings_sort_by_their_line_among_the_structural_ones() {
        let source = [
            "fn a() {}",
            "// TODO: early",
            "fn b() {}",
            "fn c() {}",
            "fn d() {}",
            "fn e() {}",
            "fn f() {}",
            "fn g() {}",
            "// G-allow: task #1234 first owner",
            "// G-allow: task #5678 second owner",
            "// TODO: late",
        ]
        .join("\n");
        let findings = check_tree(
            &[("ordered.rs", &source)],
            &[("1234", "done"), ("5678", "done")],
            vec![],
            |_| {},
        );

        let order: Vec<(Kind, Option<usize>)> = findings.iter().map(|f| (f.kind(), f.line())).collect();
        assert_eq!(
            order,
            [
                (Kind::PTodo(PtodoKind::Untracked), Some(2)),
                (Kind::PTodo(PtodoKind::GAllowOrphaned), Some(9)),
                (Kind::PTodo(PtodoKind::GAllowOrphaned), Some(10)),
                (Kind::PTodo(PtodoKind::Untracked), Some(11)),
            ],
        );
        for f in findings.iter().filter(|f| f.kind() == Kind::PTodo(PtodoKind::GAllowOrphaned)) {
            assert!(!f.detail().contains("line "), "detail carries no line: {:?}", f.detail());
        }
    }
}

}

// -----------------------------------------------------------------------
// §8.2/§8.3 liveness lane — resolve_liveness against a status census + corpus
// -----------------------------------------------------------------------
//
// These tests drive `ptodo::liveness::resolve_liveness` directly against an in-memory
// status census and task corpus (common::task_store), with NO filesystem.
// They pin the §8.2 multi-cite rule and the §8.3 orphaned / unknown-id /
// parked-on-anchor taxonomy.

// -----------------------------------------------------------------------
// ζ inverse lane — resolve_inverse against a status census + corpus + MockGitOps
// -----------------------------------------------------------------------
//
// These tests drive `ptodo::inverse::resolve_inverse` directly against an in-memory
// status census and a corpus whose tasks carry `files`
// (common::task_store), plus a `MockGitOps` with `set_last_commit_for_path`
// canned answers. No filesystem, no on-disk repo. Pins PRD §9 scenarios
// 11/12 and the directory-prefix FP guard.

mod inverse {
    use crate::common::task_store::{corpus, statuses, task, task_with_files};
    use reify_audit::kind::{Kind, PtodoKind};
    use reify_audit::{EvidenceRef, GitCommit, MockGitOps, Pattern, Severity, Subject};
    use std::collections::HashSet;

    fn tracked(paths: &[&str]) -> HashSet<String> {
        paths.iter().map(|s| s.to_string()).collect()
    }

    fn mock_commit(sha: &str, subject: &str) -> GitCommit {
        GitCommit { sha: sha.to_string(), subject: subject.to_string() }
    }

    // Scenario 11 (PRD §9): non-terminal task whose metadata.files names a
    // deleted path → exactly one task-cites-deleted-path finding.
    #[test]
    fn deleted_path_emits_finding() {
        let statuses = statuses(&[("42", "pending")]);
        let corpus = corpus([task_with_files("42", "pending", &["crates/deleted.rs"])]);

        let mut git = MockGitOps::new();
        git.set_last_commit_for_path(
            "crates/deleted.rs",
            mock_commit("abc123", "delete crates/deleted.rs"),
        );

        let tracked = tracked(&["crates/alive.rs"]);

        let findings = reify_audit::ptodo::inverse::resolve_inverse(&statuses, &corpus, &git, &tracked);

        assert_eq!(
            findings.len(),
            1,
            "expected exactly one task-cites-deleted-path finding; got {findings:?}"
        );
        let f = &findings[0];
        assert_eq!(f.pattern(), Pattern::PTodo, "pattern: {f:?}");
        assert_eq!(f.severity(), Severity::Medium, "severity: {f:?}");
        assert_eq!(f.subject_key(), "42", "task_id must equal the task id: {f:?}");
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
        assert!(has_metadata_files, "evidence must contain MetadataFiles ref: {:?}", f.evidence());
        let has_commit = f.evidence().iter().any(|e| {
            matches!(e, EvidenceRef::Commit { sha, .. } if sha == "abc123")
        });
        assert!(has_commit, "evidence must contain Commit ref with sha: {:?}", f.evidence());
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
        let statuses = statuses(&[("50", "pending")]);
        let corpus = corpus([task_with_files("50", "pending", &["crates/old.rs"])]);

        let mut git = MockGitOps::new();
        git.set_last_commit_for_path(
            "crates/old.rs",
            mock_commit("abc123", "absorb old.rs into new/"),
        );
        git.set_rename_target_for_path("crates/old.rs", "abc123", "crates/new/old.rs");

        // The NEW path is tracked at HEAD; the cited (old) one is not.
        let tracked = tracked(&["crates/new/old.rs"]);

        let findings = reify_audit::ptodo::inverse::resolve_inverse(&statuses, &corpus, &git, &tracked);

        assert_eq!(
            findings.len(),
            1,
            "expected exactly one task-cites-renamed-path finding; got {findings:?}"
        );
        let f = &findings[0];
        assert_eq!(f.pattern(), Pattern::PTodo, "pattern: {f:?}");
        // Medium keeps the inverse lane exit-neutral (PRD §8.4).
        assert_eq!(f.severity(), Severity::Medium, "severity: {f:?}");
        assert_eq!(f.subject_key(), "50", "task_id must equal the task id: {f:?}");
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
            .unwrap_or_else(|| panic!("evidence must contain MetadataFiles ref: {:?}", f.evidence()));
        assert_eq!(
            metadata_entries,
            vec!["crates/old.rs".to_string()],
            "MetadataFiles must carry exactly the CITED path: {:?}",
            f.evidence()
        );
        let has_file = f.evidence().iter().any(|e| {
            matches!(e, EvidenceRef::File { path } if path == "crates/new/old.rs")
        });
        assert!(
            has_file,
            "evidence must contain a File ref at the rename target: {:?}",
            f.evidence()
        );
        let has_commit = f.evidence().iter().any(|e| {
            matches!(e, EvidenceRef::Commit { sha, .. } if sha == "abc123")
        });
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
        let statuses = statuses(&[("51", "pending")]);
        let corpus = corpus([task_with_files("51", "pending", &["crates/old.rs"])]);

        let mut git = MockGitOps::new();
        git.set_last_commit_for_path(
            "crates/old.rs",
            mock_commit("def456", "move old.rs again"),
        );
        git.set_rename_target_for_path("crates/old.rs", "def456", "crates/moved_again.rs");

        // NEITHER path is tracked at HEAD.
        let tracked = tracked(&["crates/unrelated.rs"]);

        let findings = reify_audit::ptodo::inverse::resolve_inverse(&statuses, &corpus, &git, &tracked);

        assert_eq!(
            findings.len(),
            1,
            "expected exactly one finding; got {findings:?}"
        );
        assert!(
            findings[0].summary().starts_with("task-cites-deleted-path:"),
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
        let statuses = statuses(&[("52", "pending")]);
        let corpus = corpus([task_with_files("52", "pending", &["crates/gone.rs"])]);

        let mut git = MockGitOps::new();
        git.set_last_commit_for_path("crates/gone.rs", mock_commit("beef01", "rm crates/gone.rs"));
        // No rename target canned → rename_target_for_path returns None, which
        // is also what the real seam returns for a delete commit, a merge
        // commit, and any git error.

        let tracked = tracked(&["crates/alive.rs"]);

        let findings = reify_audit::ptodo::inverse::resolve_inverse(&statuses, &corpus, &git, &tracked);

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
        assert_eq!(f.subject_key(), "52", "task_id must equal the task id: {f:?}");
        let has_metadata_files = f.evidence().iter().any(|e| {
            matches!(e, EvidenceRef::MetadataFiles { entries } if entries == &vec!["crates/gone.rs".to_string()])
        });
        assert!(has_metadata_files, "evidence must contain MetadataFiles ref: {:?}", f.evidence());
        let has_commit = f
            .evidence()
            .iter()
            .any(|e| matches!(e, EvidenceRef::Commit { sha, .. } if sha == "beef01"));
        assert!(has_commit, "evidence must contain Commit ref: {:?}", f.evidence());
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
        let statuses = statuses(&[("53", "pending"), ("54", "in-progress")]);
        let corpus = corpus([
            task_with_files("53", "pending", &["crates/old.rs"]),
            task_with_files("54", "in-progress", &["crates/old.rs"]),
        ]);

        let mut git = MockGitOps::new();
        git.set_last_commit_for_path("crates/old.rs", mock_commit("abc123", "absorb old.rs"));
        git.set_rename_target_for_path("crates/old.rs", "abc123", "crates/new/old.rs");

        let tracked = tracked(&["crates/new/old.rs"]);

        let findings = reify_audit::ptodo::inverse::resolve_inverse(&statuses, &corpus, &git, &tracked);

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
        let statuses = statuses(&[("43", "in-progress")]);
        let corpus = corpus([task_with_files("43", "in-progress", &["crates/new.rs"])]);

        // MockGitOps with no entry for "crates/new.rs" → returns None
        let git = MockGitOps::new();
        let tracked = tracked(&["crates/existing.rs"]);

        let findings = reify_audit::ptodo::inverse::resolve_inverse(&statuses, &corpus, &git, &tracked);

        assert!(
            findings.is_empty(),
            "never-existed path must not produce a finding; got {findings:?}"
        );
    }

    // Path present as an exact match in the tracked set → no finding.
    #[test]
    fn exact_tracked_file_no_finding() {
        let statuses = statuses(&[("44", "deferred")]);
        let corpus = corpus([task_with_files("44", "deferred", &["crates/alive.rs"])]);

        let mut git = MockGitOps::new();
        // Even if git has history, the path is present → should not flag.
        git.set_last_commit_for_path("crates/alive.rs", mock_commit("dead", "rm"));

        let tracked = tracked(&["crates/alive.rs"]);

        let findings = reify_audit::ptodo::inverse::resolve_inverse(&statuses, &corpus, &git, &tracked);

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
        let statuses = statuses(&[("45", "pending"), ("46", "pending")]);
        let corpus = corpus([
            // Without trailing slash
            task_with_files("45", "pending", &["crates/x/tests"]),
            // Also a task citing a trailing-slash form
            task_with_files("46", "pending", &["crates/x/tests/"]),
        ]);

        let mut git = MockGitOps::new();
        // Even with history mocked, dir prefixes must not flag.
        git.set_last_commit_for_path("crates/x/tests", mock_commit("sha1", "rm dir"));
        git.set_last_commit_for_path("crates/x/tests/", mock_commit("sha2", "rm dir slash"));

        // tracked contains a file UNDER the cited directory.
        let tracked = tracked(&["crates/x/tests/a.rs"]);

        let findings = reify_audit::ptodo::inverse::resolve_inverse(&statuses, &corpus, &git, &tracked);

        assert!(
            findings.is_empty(),
            "dir-prefix of tracked file must not produce a finding; got {findings:?}"
        );
    }

    // Terminal task (done or cancelled) citing a deleted path → no finding.
    #[test]
    fn terminal_task_no_finding() {
        let statuses = statuses(&[("47", "done"), ("48", "cancelled")]);
        let corpus = corpus([
            task_with_files("47", "done", &["crates/old.rs"]),
            task_with_files("48", "cancelled", &["crates/old2.rs"]),
        ]);

        let mut git = MockGitOps::new();
        git.set_last_commit_for_path("crates/old.rs", mock_commit("sha3", "rm old"));
        git.set_last_commit_for_path("crates/old2.rs", mock_commit("sha4", "rm old2"));

        let tracked = tracked(&["crates/something_else.rs"]);

        let findings = reify_audit::ptodo::inverse::resolve_inverse(&statuses, &corpus, &git, &tracked);

        assert!(
            findings.is_empty(),
            "terminal tasks (done/cancelled) must not produce inverse findings; got {findings:?}"
        );
    }

    // A live task that cites no files → gracefully produces no findings.
    #[test]
    fn task_without_files_no_finding() {
        let statuses = statuses(&[("49", "pending")]);
        let corpus = corpus([task("49", "pending")]);

        let git = MockGitOps::new();
        let tracked = tracked(&["crates/anything.rs"]);

        let findings = reify_audit::ptodo::inverse::resolve_inverse(&statuses, &corpus, &git, &tracked);

        assert!(
            findings.is_empty(),
            "a task citing no files must produce no findings; got {findings:?}"
        );
    }

    // A corpus task the status census does not hold is skipped, even when it
    // cites a deleted path: only the census says which tasks are live.
    #[test]
    fn task_absent_from_statuses_no_finding() {
        let statuses = statuses(&[("41", "pending")]);
        let corpus = corpus([task_with_files("42", "pending", &["crates/deleted.rs"])]);

        let mut git = MockGitOps::new();
        git.set_last_commit_for_path(
            "crates/deleted.rs",
            mock_commit("abc123", "delete crates/deleted.rs"),
        );

        let tracked = tracked(&["crates/alive.rs"]);

        let findings = reify_audit::ptodo::inverse::resolve_inverse(&statuses, &corpus, &git, &tracked);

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
    fn kinds_and_cited_paths(findings: &[reify_audit::Finding]) -> Vec<(Kind, String)> {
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
        let statuses = statuses(&[("5485", "pending")]);
        let corpus = corpus([task_with_files("5485", "pending", &[DEPRECATED])]);
        let git = MockGitOps::new();
        let tracked = tracked(&[SANCTIONED]);

        let findings = reify_audit::ptodo::inverse::resolve_inverse(&statuses, &corpus, &git, &tracked);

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
        for needle in [DEPRECATED, "docs/prds/**/fixtures/", "tests/prd-gate/README.md"] {
            assert!(summary.contains(needle), "summary must name {needle:?}: {summary}");
        }
        assert!(
            matches!(&f.evidence()[0], EvidenceRef::MetadataFiles { entries } if entries == &[DEPRECATED.to_string()]),
            "MetadataFiles carrying exactly the cited path must be the first evidence: {:?}",
            f.evidence(),
        );
        assert_eq!(
            f.evidence().get(1),
            Some(&EvidenceRef::File { path: sanctioned_dir().to_string() }),
            "the sanctioned home must be the second evidence, as File: {:?}",
            f.evidence(),
        );
    }

    // Scenario 24 (PRD §9): a deprecated cite is reported as deprecated
    // whatever git says about it, never also as renamed or deleted.
    #[test]
    fn deprecated_dir_takes_precedence_over_renamed_and_deleted() {
        const DELETED_DEPRECATED: &str = "docs/prds/v0_7/fixtures/gone.ri";
        let statuses = statuses(&[("60", "pending")]);
        let corpus = corpus([task_with_files("60", "pending", &[DEPRECATED, DELETED_DEPRECATED])]);

        let mut git = MockGitOps::new();
        git.set_last_commit_for_path(DEPRECATED, mock_commit("abc123", "move fixtures"));
        git.set_rename_target_for_path(DEPRECATED, "abc123", SANCTIONED);
        git.set_last_commit_for_path(DELETED_DEPRECATED, mock_commit("def456", "drop gone.ri"));
        let tracked = tracked(&[SANCTIONED]);

        let findings = reify_audit::ptodo::inverse::resolve_inverse(&statuses, &corpus, &git, &tracked);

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
        let statuses = statuses(&[("61", "pending")]);
        let corpus = corpus([task_with_files("61", "pending", &[DEPRECATED])]);
        let git = MockGitOps::new();
        let tracked = tracked(&[DEPRECATED]);

        let findings = reify_audit::ptodo::inverse::resolve_inverse(&statuses, &corpus, &git, &tracked);

        assert_eq!(
            kinds_and_cited_paths(&findings),
            vec![(Kind::PTodo(PtodoKind::TaskCitesDeprecatedDir), DEPRECATED.to_string())],
        );
    }

    // Scenario 25 (PRD §9): the same fixture cited at its sanctioned home is
    // a to-be-created path like any other, so it passes.
    #[test]
    fn sanctioned_fixture_dir_cite_no_finding() {
        let statuses = statuses(&[("62", "pending")]);
        let corpus = corpus([task_with_files("62", "pending", &[SANCTIONED])]);
        let git = MockGitOps::new();
        let tracked = tracked(&["crates/alive.rs"]);

        let findings = reify_audit::ptodo::inverse::resolve_inverse(&statuses, &corpus, &git, &tracked);

        assert!(findings.is_empty(), "a sanctioned cite must pass; got {findings:?}");
    }

    #[test]
    fn terminal_task_citing_a_deprecated_dir_no_finding() {
        let statuses = statuses(&[("63", "done"), ("64", "cancelled")]);
        let corpus = corpus([
            task_with_files("63", "done", &[DEPRECATED]),
            task_with_files("64", "cancelled", &[DEPRECATED]),
        ]);
        let git = MockGitOps::new();
        let tracked = tracked(&[SANCTIONED]);

        let findings = reify_audit::ptodo::inverse::resolve_inverse(&statuses, &corpus, &git, &tracked);

        assert!(findings.is_empty(), "terminal tasks must not be reported; got {findings:?}");
    }

    // One task citing a deprecated path and a deleted one gets one finding of
    // each kind, ordered by cited path.
    #[test]
    fn mixed_task_reports_deprecated_and_deleted_in_cited_path_order() {
        let statuses = statuses(&[("65", "pending")]);
        let corpus = corpus([task_with_files("65", "pending", &[DEPRECATED, "crates/deleted.rs"])]);

        let mut git = MockGitOps::new();
        git.set_last_commit_for_path("crates/deleted.rs", mock_commit("abc123", "rm deleted.rs"));
        let tracked = tracked(&[SANCTIONED]);

        let findings = reify_audit::ptodo::inverse::resolve_inverse(&statuses, &corpus, &git, &tracked);

        assert_eq!(
            kinds_and_cited_paths(&findings),
            vec![
                (Kind::PTodo(PtodoKind::TaskCitesDeletedPath), "crates/deleted.rs".to_string()),
                (Kind::PTodo(PtodoKind::TaskCitesDeprecatedDir), DEPRECATED.to_string()),
            ],
        );
    }
}

mod liveness {
    use crate::common::task_store::{corpus, parked_task, statuses, task};
    use reify_audit::kind::{Kind, PtodoKind};
    use reify_audit::{EvidenceRef, Pattern, Severity, Subject};

    /// Build a single cited-marker tuple `(path, line, ids, text)` — the shape
    /// `check` collects from `scan_file`'s `Cited` entries.
    fn marker(path: &str, line: usize, ids: &[u32], text: &str) -> (String, usize, Vec<u32>, String) {
        (path.to_string(), line, ids.to_vec(), text.to_string())
    }

    #[test]
    fn orphaned_done_carries_id_and_status() {
        let statuses = statuses(&[("4444", "done")]);
        let corpus = corpus([]);

        let cited = vec![marker("a.rs", 2, &[4444], "// TODO(#4444): x")];
        let findings = reify_audit::ptodo::liveness::resolve_liveness(&statuses, &corpus, &cited);

        assert_eq!(findings.len(), 1, "one orphaned finding; got {findings:?}");
        let f = &findings[0];
        assert_eq!(f.pattern(), Pattern::PTodo);
        assert_eq!(f.severity(), Severity::High); // task η: orphaned → High
        assert!(f.summary().starts_with("orphaned:"), "summary: {}", f.summary());
        assert!(f.summary().contains("#4444"), "summary must carry id: {}", f.summary());
        assert!(f.summary().contains("done"), "summary must carry status: {}", f.summary());
        assert_eq!(f.subject_key(), "a.rs");
        assert_eq!(f.kind(), Kind::PTodo(PtodoKind::Orphaned));
        assert_eq!(f.subject(), &Subject::Path("a.rs".to_string()));
        assert_eq!(
            f.evidence(),
            [EvidenceRef::FileLine { path: "a.rs".to_string(), line: 2, symbol: None }],
            "evidence must be a single FileLine ref at the marker's line",
        );
    }

    #[test]
    fn orphaned_cancelled_is_terminal() {
        let statuses = statuses(&[("10", "cancelled")]);
        let corpus = corpus([]);

        let cited = vec![marker("b.rs", 1, &[10], "// TODO(#10): y")];
        let findings = reify_audit::ptodo::liveness::resolve_liveness(&statuses, &corpus, &cited);

        assert_eq!(findings.len(), 1, "got {findings:?}");
        assert_eq!(findings[0].severity(), Severity::High); // task η: orphaned → High
        assert!(findings[0].summary().starts_with("orphaned:"), "{}", findings[0].summary());
        assert!(findings[0].summary().contains("cancelled"), "{}", findings[0].summary());
        assert!(findings[0].summary().contains("#10"), "{}", findings[0].summary());
    }

    #[test]
    fn live_statuses_emit_no_finding() {
        let statuses = statuses(&[("1", "pending"), ("2", "in-progress")]);
        let corpus = corpus([]);

        let cited = vec![
            marker("p.rs", 1, &[1], "// TODO(#1): a"),
            marker("p.rs", 2, &[2], "// TODO(#2): b"),
        ];
        let findings = reify_audit::ptodo::liveness::resolve_liveness(&statuses, &corpus, &cited);

        assert!(findings.is_empty(), "live cites must not orphan; got {findings:?}");
    }

    #[test]
    fn absent_id_is_unknown_id() {
        // id 999 is in neither the statuses nor the corpus.
        let statuses = statuses(&[]);
        let corpus = corpus([]);
        let cited = vec![marker("c.rs", 5, &[999], "// TODO(#999): z")];
        let findings = reify_audit::ptodo::liveness::resolve_liveness(&statuses, &corpus, &cited);

        assert_eq!(findings.len(), 1, "got {findings:?}");
        assert_eq!(findings[0].severity(), Severity::Medium); // task η: unknown-id stays Medium (DB-sync race must not hard-fail)
        assert!(findings[0].summary().starts_with("unknown-id:"), "{}", findings[0].summary());
        assert!(findings[0].summary().contains("#999"), "{}", findings[0].summary());
        assert_eq!(
            findings[0].evidence()[0],
            EvidenceRef::FileLine { path: "c.rs".to_string(), line: 5, symbol: None },
        );
    }

    #[test]
    fn one_live_cite_suffices_for_multi_cite_marker() {
        let statuses = statuses(&[("4444", "done"), ("5555", "pending")]);
        let corpus = corpus([]);

        // A single marker citing one terminal (done) AND one live (pending) id
        // → tracked → NO finding (§8.2 "one live cite suffices").
        let cited = vec![marker("m.rs", 3, &[4444, 5555], "// TODO(#4444, #5555): x")];
        let findings = reify_audit::ptodo::liveness::resolve_liveness(&statuses, &corpus, &cited);

        assert!(findings.is_empty(), "one live cite suffices; got {findings:?}");
    }

    /// The status census is the only status authority: an id it does not hold
    /// classifies as `unknown-id` (Medium), exactly as a wholly-absent id
    /// would — NOT tracked, NOT orphaned — even when the corpus holds the task
    /// as live.
    #[test]
    fn id_absent_from_statuses_is_unknown_id_even_if_in_corpus() {
        let statuses = statuses(&[("8", "pending")]);
        let corpus = corpus([task("7", "pending")]);

        let cited = vec![marker("t.rs", 1, &[7], "// TODO(#7): x")];
        let findings = reify_audit::ptodo::liveness::resolve_liveness(&statuses, &corpus, &cited);

        assert_eq!(findings.len(), 1, "got {findings:?}");
        assert_eq!(findings[0].kind(), Kind::PTodo(PtodoKind::UnknownId));
        assert_eq!(findings[0].severity(), Severity::Medium);
        assert!(
            findings[0].summary().contains("#7"),
            "{}",
            findings[0].summary()
        );
    }

    // -------------------------------------------------------------------
    // Scenario 14: parked-on-anchor positive case
    // -------------------------------------------------------------------

    /// A cite resolving to a non-terminal task with `do_not_complete:true`
    /// must emit exactly one Medium `parked-on-anchor` finding.
    #[test]
    fn parked_on_anchor_cite_emits_finding() {
        let statuses = statuses(&[("42", "deferred")]);
        let corpus = corpus([parked_task("42", "deferred")]);

        let cited = vec![marker("perf.rs", 5, &[42], "// TODO(#42): perf, see anchor")];
        let findings = reify_audit::ptodo::liveness::resolve_liveness(&statuses, &corpus, &cited);

        assert_eq!(findings.len(), 1, "expected one parked-on-anchor finding; got {findings:?}");
        let f = &findings[0];
        assert_eq!(f.pattern(), Pattern::PTodo);
        assert_eq!(f.severity(), Severity::Medium, "parked-on-anchor must be Medium: {:?}", f);
        assert!(
            f.summary().starts_with("parked-on-anchor:"),
            "summary must start with 'parked-on-anchor:': {}",
            f.summary()
        );
        assert!(f.summary().contains("#42"), "summary must carry id: {}", f.summary());
        assert!(f.summary().contains("deferred"), "summary must carry status: {}", f.summary());
        assert!(f.summary().contains("do_not_complete"), "summary must cite the flag: {}", f.summary());
        assert_eq!(f.subject_key(), "perf.rs");
        assert_eq!(
            f.evidence(),
            [EvidenceRef::FileLine { path: "perf.rs".to_string(), line: 5, symbol: None }],
            "evidence must be a single FileLine ref at the marker's line",
        );
    }

    // -------------------------------------------------------------------
    // Scenario 15a: deferred without do_not_complete — no finding (FP guard)
    // -------------------------------------------------------------------

    /// A deferred task the corpus does not hold (so no do_not_complete flag)
    /// must NOT produce a parked-on-anchor finding — genuine paused/human-owned
    /// deferred tasks must stay live.
    #[test]
    fn deferred_without_do_not_complete_no_finding() {
        let statuses = statuses(&[("42", "deferred")]);
        let corpus = corpus([]);

        let cited = vec![marker("p.rs", 1, &[42], "// TODO(#42): something")];
        let findings = reify_audit::ptodo::liveness::resolve_liveness(&statuses, &corpus, &cited);

        assert!(
            findings.is_empty(),
            "deferred task without do_not_complete must not produce a finding; got {findings:?}"
        );
    }

    // -------------------------------------------------------------------
    // Scenario 15b: a corpus task not flagged do_not_complete — no finding (FP guard)
    // -------------------------------------------------------------------

    /// A deferred task the corpus holds WITHOUT `do_not_complete` (a
    /// human-owned `do_not_dispatch` task, say) must NOT produce a
    /// parked-on-anchor finding.
    #[test]
    fn deferred_corpus_task_without_do_not_complete_no_finding() {
        let statuses = statuses(&[("42", "deferred")]);
        let corpus = corpus([task("42", "deferred")]);

        let cited = vec![marker("q.rs", 2, &[42], "// TODO(#42): human-owned")];
        let findings = reify_audit::ptodo::liveness::resolve_liveness(&statuses, &corpus, &cited);

        assert!(
            findings.is_empty(),
            "do_not_dispatch-only task must not produce a parked-on-anchor finding; got {findings:?}"
        );
    }

    // -------------------------------------------------------------------
    // Scenario 16: §8.2 preservation — one genuinely-live cite suppresses finding
    // -------------------------------------------------------------------

    /// A marker citing both a parked anchor (#42, do_not_complete) AND a
    /// genuinely-live task (#43, pending) must emit NO finding — §8.2 "one live
    /// cite suffices".
    #[test]
    fn parked_anchor_with_one_live_cite_no_finding() {
        let statuses = statuses(&[("42", "deferred"), ("43", "pending")]);
        let corpus = corpus([parked_task("42", "deferred")]);

        let cited = vec![marker("m.rs", 3, &[42, 43], "// TODO(#42, #43): perf anchor + live")];
        let findings = reify_audit::ptodo::liveness::resolve_liveness(&statuses, &corpus, &cited);

        assert!(
            findings.is_empty(),
            "one genuinely-live cite must suppress the parked-on-anchor finding (§8.2); got {findings:?}"
        );
    }
}

// -----------------------------------------------------------------------
// G-allow owner-cite liveness resolver — resolve_g_allow_owner_liveness
// -----------------------------------------------------------------------
//
// These tests drive `ptodo::g_allow::resolve_g_allow_owner_liveness` directly against
// an in-memory status census. They pin:
// - g-allow-orphaned (High) for terminal owner cites
// - no finding for genuinely-live owner cites
// - g-allow-unknown-id (Medium) for absent ids
// - EVERY terminal owner flagged (no one-live-suffices semantics)

mod g_allow_liveness {
    use crate::common::task_store::statuses;
    use reify_audit::kind::{Kind, PtodoKind};
    use reify_audit::{EvidenceRef, Pattern, Severity, Subject};

    fn marker(path: &str, line: usize, ids: &[u32], text: &str) -> (String, usize, Vec<u32>, String) {
        (path.to_string(), line, ids.to_vec(), text.to_string())
    }

    /// A terminal (done) owner cite → one g-allow-orphaned High finding.
    #[test]
    fn terminal_done_owner_emits_g_allow_orphaned_high() {
        let statuses = statuses(&[("3429", "cancelled")]);

        let cited = vec![marker("src/x.rs", 10, &[3429], "// G-allow: marker text")];
        let findings = reify_audit::ptodo::g_allow::resolve_g_allow_owner_liveness(&statuses, &cited);

        assert_eq!(findings.len(), 1, "one g-allow-orphaned; got {findings:?}");
        let f = &findings[0];
        assert_eq!(f.pattern(), Pattern::PTodo);
        assert_eq!(f.severity(), Severity::High);
        assert!(f.summary().starts_with("g-allow-orphaned:"), "summary: {}", f.summary());
        assert!(f.summary().contains("#3429"), "must carry id: {}", f.summary());
        assert!(f.summary().contains("cancelled"), "must carry status: {}", f.summary());
        assert_eq!(f.subject_key(), "src/x.rs");
        assert_eq!(f.kind(), Kind::PTodo(PtodoKind::GAllowOrphaned));
        assert_eq!(f.subject(), &Subject::Path("src/x.rs".to_string()));
        assert_eq!(
            f.evidence()[0],
            EvidenceRef::FileLine { path: "src/x.rs".to_string(), line: 10, symbol: None },
        );
    }

    /// A second terminal variant (done status) → High g-allow-orphaned.
    #[test]
    fn terminal_done_owner_also_emits_g_allow_orphaned() {
        let statuses = statuses(&[("4444", "done")]);

        let cited = vec![marker("src/y.rs", 5, &[4444], "// G-allow: done task cite")];
        let findings = reify_audit::ptodo::g_allow::resolve_g_allow_owner_liveness(&statuses, &cited);

        assert_eq!(findings.len(), 1, "got {findings:?}");
        assert_eq!(findings[0].severity(), Severity::High);
        assert!(findings[0].summary().starts_with("g-allow-orphaned:"), "{}", findings[0].summary());
        assert!(findings[0].summary().contains("#4444"), "{}", findings[0].summary());
        assert!(findings[0].summary().contains("done"), "{}", findings[0].summary());
    }

    /// A non-terminal (pending) owner cite → zero findings.
    #[test]
    fn live_owner_emits_no_finding() {
        let statuses = statuses(&[("4743", "pending")]);

        let cited = vec![marker("src/p.rs", 1, &[4743], "// G-allow: live owner")];
        let findings = reify_audit::ptodo::g_allow::resolve_g_allow_owner_liveness(&statuses, &cited);

        assert!(findings.is_empty(), "live owner must yield no finding; got {findings:?}");
    }

    /// An absent owner id → g-allow-unknown-id Medium (fail-soft, DB-sync race).
    #[test]
    fn absent_id_emits_g_allow_unknown_id_medium() {
        // 99999 is absent from the statuses
        let statuses = statuses(&[]);

        let cited = vec![marker("src/c.rs", 5, &[99999], "// G-allow: absent id")];
        let findings = reify_audit::ptodo::g_allow::resolve_g_allow_owner_liveness(&statuses, &cited);

        assert_eq!(findings.len(), 1, "got {findings:?}");
        assert_eq!(findings[0].severity(), Severity::Medium);
        assert!(findings[0].summary().starts_with("g-allow-unknown-id:"), "{}", findings[0].summary());
        assert!(findings[0].summary().contains("#99999"), "{}", findings[0].summary());
        assert_eq!(
            findings[0].evidence()[0],
            EvidenceRef::FileLine { path: "src/c.rs".to_string(), line: 5, symbol: None },
        );
    }

    /// Two-owner marker [pending, done] → exactly one g-allow-orphaned for the
    /// done owner; no finding for the pending one.  Proves owner semantics flag
    /// EVERY terminal cite — unlike resolve_liveness "one-live-suffices".
    #[test]
    fn every_terminal_owner_flagged_not_one_live_suffices() {
        let statuses = statuses(&[("4743", "pending"), ("4444", "done")]);

        let cited = vec![marker("src/m.rs", 3, &[4743, 4444], "// G-allow: mixed owner marker")];
        let findings = reify_audit::ptodo::g_allow::resolve_g_allow_owner_liveness(&statuses, &cited);

        // Exactly one finding: for the done owner #4444. The pending #4743 is live.
        assert_eq!(findings.len(), 1, "expected exactly one g-allow-orphaned for #4444; got {findings:?}");
        assert_eq!(findings[0].severity(), Severity::High);
        assert!(findings[0].summary().starts_with("g-allow-orphaned:"), "{}", findings[0].summary());
        assert!(findings[0].summary().contains("#4444"), "{}", findings[0].summary());
    }
}
