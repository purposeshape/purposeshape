//! Repo-wide G-allow hard-gate lane — `ptodo::check()` integration tests.
//!
//! User-observable signal:
//!   `cargo test -p reify-audit --test g_allow_repo_wide_hard_gate`
//!
//! Two tests:
//! - **Test A** (hermetic, always runs): drives `ptodo::check()` end-to-end
//!   over five fixture files in a tempdir.  Asserts:
//!   - exactly 2 `g-allow-orphaned` findings (for the un-annotated and γ-style
//!     cites, both with a seeded `done` task), BOTH `Severity::High`
//!     (hard gate — the flip from the former advisory `Severity::Medium`);
//!   - ZERO `g-allow-orphaned` for the DONE-annotated cite (broadened grammar
//!     exemption, rule (a) `(…DONE…)` form);
//!   - ZERO findings for the pending cite (non-terminal acceptance); and
//!   - exactly 1 `g-allow-unknown-id` finding at `Severity::Medium` (a cite
//!     the status census does not hold is a fail-soft sync race; the remap
//!     removal must not promote unknown-id to High).
//! - **Test B** (live, on-demand `#[ignore]`): runs the PTODO scan over the
//!   real repo against the live task statuses (one `get_statuses` through the
//!   task API) and asserts ZERO `g-allow-orphaned`. It fails loud when the
//!   statuses are unavailable or empty, or the scan read no files, since any
//!   of those would make that zero vacuous. Liveness never
//!   reds a commit gate (PRD §19(c)); the cadenced dark-factory 5796 sweep owns
//!   live drift, and Test A is the always-on assertion.

mod common;

use common::task_store;
use reify_audit::{AuditContext, MockGitOps, MockJCodemunchOps, Severity, TrackedFiles};
use rusqlite::Connection;
use std::path::Path;

/// Write `content` to relative `path` inside `root`, creating parent dirs.
fn write_file(root: &Path, path: &str, content: &str) {
    let full = root.join(path);
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent).expect("create_dir_all");
    }
    std::fs::write(&full, content).expect("write_file");
}

/// Test A: hermetic end-to-end check() with an open status source.
///
/// Five `.rs` fixtures are written to a tempdir (NOT under crates/reify-audit/,
/// so not allowlisted):
///
/// - `tots_done.rs`   — `// G-allow: helper, task #3870 (κ — TOTS SQP, DONE)`
///   DONE token in following paren → exempt by broadened rule (a)
///   → PROVENANCE EXEMPTION: ZERO findings for #3870
///
/// - `unannotated.rs` — `// G-allow: task #1234 const-slice registry; consumer same-file`
///   no exemption annotation, task seeded done → TERMINAL-CITE REJECTION
///   → one g-allow-orphaned (Severity::High)
///
/// - `gamma.rs`       — `// G-allow: task #5678 (γ) fn-pointer blind spot`
///   γ paren has no done/cancelled token, task seeded done → TERMINAL-CITE REJECTION
///   → one g-allow-orphaned (Severity::High)
///
/// - `live.rs`        — `// G-allow: task #4321 live owner`
///   task seeded pending → NON-TERMINAL ACCEPTANCE: ZERO findings for #4321
///
/// - `unknown.rs`     — `// G-allow: task #9999 unknown owner`
///   #9999 NOT in the status census → sync-race path
///   → one g-allow-unknown-id (Severity::Medium — fail-soft, never bumps High)
///   Verifies the remap removal did NOT accidentally promote unknown-id to High.
///
/// Assertions (HARD-GATE semantics — flipped from former advisory Medium):
///   - exactly 2 g-allow-orphaned findings
///   - BOTH Severity::High
///   - none name #3870 or #4321
///   - the two name #1234 and #5678
///   - exactly 1 g-allow-unknown-id finding, Severity::Medium
#[test]
fn g_allow_repo_wide_hard_gate_hermetic() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();

    // Fixture 1: DONE-annotated cite — exempt by broadened grammar rule (a).
    write_file(
        root,
        "tots_done.rs",
        "// G-allow: helper, task #3870 (\u{03ba} \u{2014} TOTS SQP, DONE)\n",
    );
    // Fixture 2: plain owner cite, done task — no exemption annotation.
    write_file(
        root,
        "unannotated.rs",
        "// G-allow: task #1234 const-slice registry; consumer same-file\n",
    );
    // Fixture 3: γ-style following paren with no done/cancelled token, done task.
    write_file(
        root,
        "gamma.rs",
        "// G-allow: task #5678 (\u{03b3}) fn-pointer blind spot\n",
    );
    // Fixture 4: plain owner cite, PENDING task — non-terminal acceptance.
    write_file(
        root,
        "live.rs",
        "// G-allow: task #4321 live owner\n",
    );
    // Fixture 5: plain owner cite, task ABSENT from the census — sync race (unknown-id).
    // Verifies the remap removal did NOT promote g-allow-unknown-id to High;
    // it must remain Severity::Medium (fail-soft).
    write_file(
        root,
        "unknown.rs",
        "// G-allow: task #9999 unknown owner\n",
    );

    // #9999 is intentionally NOT in the census — triggers the unknown-id path.
    let statuses = task_store::open(&[
        ("3870", "done"),
        ("1234", "done"),
        ("5678", "done"),
        ("4321", "pending"),
    ]);

    let git = MockGitOps::new();
    let tracked = TrackedFiles::new(vec![
        "tots_done.rs".to_string(),
        "unannotated.rs".to_string(),
        "gamma.rs".to_string(),
        "live.rs".to_string(),
        "unknown.rs".to_string(),
    ])
    .expect("the fixture tracks five files");

    let conn = Connection::open_in_memory().expect("in-memory sqlite");
    let jc = MockJCodemunchOps::new();
    let ctx = AuditContext::new(root.to_path_buf(), &conn, &git, &jc).with_status_source(statuses);

    let findings = reify_audit::ptodo::check(&ctx, &tracked);

    // Collect g-allow-orphaned findings only.
    let orphaned: Vec<_> = findings
        .iter()
        .filter(|f| f.summary().starts_with("g-allow-orphaned:"))
        .collect();

    // Exactly 2 orphaned findings (unannotated.rs #1234 and gamma.rs #5678).
    assert_eq!(
        orphaned.len(),
        2,
        "expected exactly 2 g-allow-orphaned findings; got {findings:?}"
    );

    // Both must be Severity::High — the hard gate is never exit-neutral.
    // RED until step-3 removes `f.severity() = Severity::Medium` from check().
    for f in &orphaned {
        assert_eq!(
            f.severity(),
            Severity::High,
            "hard-gate g-allow-orphaned must be Severity::High; got {f:?}"
        );
    }

    // tots_done.rs #3870 is DONE-annotated — zero findings for it (provenance exemption).
    let tots_orphaned = orphaned.iter().any(|f| f.summary().contains("#3870"));
    assert!(
        !tots_orphaned,
        "tots_done.rs #3870 is DONE-annotated and must not appear in orphaned; \
         findings={findings:?}"
    );

    // live.rs #4321 is a pending task — zero findings for it (non-terminal acceptance).
    let live_orphaned = orphaned.iter().any(|f| f.summary().contains("#4321"));
    assert!(
        !live_orphaned,
        "live.rs #4321 is a pending owner and must not appear in orphaned; \
         findings={findings:?}"
    );

    // Each orphaned finding names its id.
    let has_1234 = orphaned.iter().any(|f| f.summary().contains("#1234"));
    let has_5678 = orphaned.iter().any(|f| f.summary().contains("#5678"));
    assert!(has_1234, "expected g-allow-orphaned for #1234; findings={findings:?}");
    assert!(has_5678, "expected g-allow-orphaned for #5678; findings={findings:?}");

    // Fixture 5 verification: unknown-id stays Severity::Medium (fail-soft).
    // The remap removal must NOT accidentally promote g-allow-unknown-id to High.
    let unknown_id_findings: Vec<_> = findings
        .iter()
        .filter(|f| f.summary().starts_with("g-allow-unknown-id:"))
        .collect();
    assert_eq!(
        unknown_id_findings.len(),
        1,
        "expected exactly 1 g-allow-unknown-id finding for #9999; got {findings:?}"
    );
    assert_eq!(
        unknown_id_findings[0].severity(),
        Severity::Medium,
        "g-allow-unknown-id must remain Severity::Medium (DB-sync race, fail-soft); \
         remap removal must not promote it; got {findings:?}"
    );
    // Confirm the unknown-id finding names #9999.
    assert!(
        unknown_id_findings[0].summary().contains("#9999"),
        "g-allow-unknown-id finding must name #9999; got {:?}",
        unknown_id_findings[0]
    );
}

/// Test B: live drift check, on demand.
///
/// Runs the PTODO scan over the real repo against the live task statuses,
/// read through the task API at `fused_memory_client::default_url()`, and
/// asserts ZERO `g-allow-orphaned`. Run it with `--ignored` on a host whose
/// fused-memory serves this project.
///
/// It is `#[ignore]`d because liveness never reds a commit gate (PRD §19(c)):
/// a cite orphans when its task closes, with no change to the tree, so a
/// commit-path liveness gate reds whoever commits next. The cadenced
/// dark-factory 5796 sweep owns live drift. Because the test only runs when
/// asked for, unavailable or empty statuses, or a scan that read no files,
/// fail loud rather than skipping: any of them reports zero orphans vacuously. The count is
/// printed to stderr.
#[test]
#[ignore = "on-demand liveness check; owned by the DF 5796 cadenced sweep — run with --ignored in the main checkout"]
fn g_allow_repo_wide_hard_gate_live() {
    use reify_audit::fused_memory_client::{default_url, open_status_source};
    use reify_audit::task_rows::DbUse;
    use reify_audit::{AuditContext, GitOps, MockJCodemunchOps, RealGitOps};
    use rusqlite::Connection;

    let ws_root = reify_test_support::workspace_root::workspace_root().to_path_buf();

    let url = default_url();
    let source = open_status_source(&url, &ws_root);
    let census_size = source.statuses().map_or(0, |s| s.len());
    assert!(
        census_size > 0,
        "no task statuses from fused-memory at '{url}' ({}), so a zero-orphan \
         result would be vacuous",
        source.unavailable_cause().unwrap_or("an empty census")
    );

    let git = RealGitOps::new(ws_root.clone());
    let tracked = git.ls_files().unwrap_or_else(|e| {
        panic!(
            "{e} under {} (git unavailable, or not a git checkout), so a \
             zero-orphan result would be vacuous",
            ws_root.display()
        )
    });
    let conn = Connection::open_in_memory().expect("in-memory sqlite");
    let jc = MockJCodemunchOps::new();
    let ctx = AuditContext::new(ws_root.clone(), &conn, &git, &jc).with_status_source(source);

    let (findings, stats) = reify_audit::ptodo::check_with_stats(&ctx, &tracked);

    // The enumeration cannot be empty, but every listed file can still be
    // unreadable or unswept; the scan's own count is the run proof.
    assert!(
        stats.files_scanned > 0,
        "the scan read no tracked files under {} (git unavailable, or not a git \
         checkout), so a zero-orphan result would be vacuous",
        ws_root.display()
    );
    assert_eq!(
        stats.tasks_db,
        DbUse::Read,
        "PTODO did not read the {census_size} task statuses, so the G-allow lane \
         degraded and a zero-orphan result would be vacuous"
    );

    let orphaned: Vec<_> = findings
        .iter()
        .filter(|f| f.summary().starts_with("g-allow-orphaned:"))
        .collect();

    // Print count for visibility.
    eprintln!(
        "g_allow_repo_wide_hard_gate_live: {} g-allow-orphaned finding(s) in live repo",
        orphaned.len()
    );

    // The hard-gate invariant: ZERO orphaned cites in the live tree.
    // If this fires, a `// G-allow:` owner cite in a swept .rs file (outside
    // crates/reify-audit/) points to a done/cancelled task. Either re-point the
    // marker to a live owner task, or annotate with `(…DONE…)` / `(…CANCELLED…)`
    // to exempt it as provenance. See: PTODO §6.7, task η #4559.
    assert!(
        orphaned.is_empty(),
        "ZERO g-allow-orphaned expected on the clean tree (hard gate). \
         {} orphaned finding(s) found:\n{}",
        orphaned.len(),
        orphaned
            .iter()
            .map(|f| format!("  {}: {}", f.subject_key(), f.summary()))
            .collect::<Vec<_>>()
            .join("\n"),
    );
}
