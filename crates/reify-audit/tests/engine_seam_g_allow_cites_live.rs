//! Enforcement guard for the §3.2 engine-seam G-allow allowlist.
//!
//! **Seam status (task #5255): fully graduated.** All three seam owners —
//! #4743 (α, VolumeMesh realization), #4744 (β, morph arm), and #5007
//! (quality hardening) — are now terminal, and the morph seam has no live
//! successor. Every remaining engine-seam `// G-allow:` cite is therefore
//! provenance-exempt (`(done)` / `re-homed` / `formerly`), so the live scan
//! extracts ZERO owner cites. Live drift is owned by the cadenced
//! dark-factory 5796 sweep (PRD §19(c)); both live checks, this file's Test B
//! and `g_allow_repo_wide_hard_gate_live`, are on-demand. This test's
//! has-teeth is carried structurally (marker-line presence + a synthetic
//! control) rather than by a live-owner cite, because no live owner remains
//! to point at.
//!
//! User-observable signal:
//!   `cargo test -p reify-audit --test engine_seam_g_allow_cites_live`
//!
//! Two tests:
//! - **Test A** (hermetic, always runs): an open status source seeded with the
//!   REAL terminal statuses of the (now-graduated) seam owners. `ptodo::
//!   check_with_stats` over the real tree, handed exactly SOURCE_FILES, and
//!   over a fixture file rendering each PINS comment block as one `// G-allow:`
//!   line → ZERO g-allow-orphaned (post-graduation no owner is extracted; a
//!   residual bare terminal cite would resolve as orphaned and fail). Test-has-teeth is
//!   carried by (1) a structural presence guard over EVERY scanned SOURCE_FILES
//!   entry — the one still-orphan file at marker-line granularity, the four
//!   marker-free files at `pub fn` granularity — so a file move/rename/deletion
//!   still fails (anti-vacuous-green) and (2) a synthetic `done`-cite control
//!   that must yield exactly one g-allow-orphaned.
//! - **Test B** (live, on-demand `#[ignore]`): read the live task statuses
//!   through the task API and fail loud when they are unavailable or empty;
//!   the same two sweeps as Test A must yield ZERO g-allow-orphaned (in the
//!   graduated steady state no owner is extracted, so they pass trivially).
//!
//! Scan scope: `// G-allow:` lines in the source files pinned by
//! `engine_seam_orphans_g_allow.rs` PLUS the PINS array per-entry `//`
//! comment blocks (module doc excluded — contains only origin/provenance refs).

mod common;

use common::ptodo_tree::{line_at, sweep};
use common::task_store;
use reify_audit::fused_memory_client::{default_url, open_status_source};
use reify_audit::kind::{Kind, PtodoKind};
use reify_audit::ptodo::{self, ScanStats};
use reify_audit::source_shape::g_allow_marker_for;
use reify_audit::task_rows::StatusSource;
use reify_audit::test_support::RepoFixture;
use reify_audit::{
    AuditContext, Finding, MockGitOps, MockJCodemunchOps, Severity, TrackedFiles,
};
use std::path::Path;

// -----------------------------------------------------------------------
// Workspace-relative paths of the distinct source files pinned by PINS.
//
// Task #4743 (α) removed the two §3.2 VolumeMesh-seam G-allow markers when it
// wired their real consumers — `dispatch_volume_mesh`
// (crates/reify-eval/src/engine_build.rs) and `mesh_surface_to_volume_with_diagnostics`
// (crates/reify-kernel-gmsh/src/mesh_volume.rs) — so those two files no longer
// carry a `// G-allow:` cite and drop out of this scan scope. The remaining
// entries were the #4744 (β) morph-arm producers in reify-mesh-morph; task
// #5255 graduated #4744 too (all seam owners terminal), deleting the now-wired
// markers; the one still-orphan marker (elasticity_morph_with_cg_opts) is
// done-annotated, so every cite these files now carry is provenance-exempt and
// the scan yields no owner.
// -----------------------------------------------------------------------
const SOURCE_FILES: &[&str] = &[
    "crates/reify-mesh-morph/src/boundary.rs",
    "crates/reify-mesh-morph/src/elasticity.rs",
    "crates/reify-mesh-morph/src/laplacian.rs",
    "crates/reify-mesh-morph/src/lib.rs",
    "crates/reify-mesh-morph/src/quality.rs",
];

/// The engine_seam_orphans_g_allow.rs test file (source of the PINS array).
const PINS_FILE: &str = "crates/reify-audit/tests/engine_seam_orphans_g_allow.rs";

fn workspace_root() -> std::path::PathBuf {
    reify_test_support::workspace_root::workspace_root().to_path_buf()
}

/// The seeded statuses Test A resolves against: the REAL terminal statuses of
/// the now-graduated seam owners, plus the synthetic control's `#9999`.
const SEEDED_STATUSES: &[(&str, &str)] = &[
    ("4744", "done"),
    ("4743", "done"),
    ("5007", "done"),
    ("3429", "cancelled"),
    ("2947", "cancelled"),
    ("2949", "done"),
    ("9999", "done"), // synthetic control only
];

/// `ptodo::check_with_stats` over the REAL tree at `ws_root`, handed exactly
/// SOURCE_FILES, with `source` as the run's status source. The G-allow lane
/// reads each file's `// G-allow:` lines and extracts their owner cites with
/// its own grammar.
fn sweep_source_files(ws_root: &Path, source: StatusSource) -> (Vec<Finding>, ScanStats) {
    let git = MockGitOps::new();
    let jc = MockJCodemunchOps::new();
    let tracked = TrackedFiles::new(SOURCE_FILES.iter().map(|p| p.to_string()).collect())
        .expect("SOURCE_FILES is non-empty");
    let ctx = AuditContext::new(ws_root, &git, &jc).with_status_source(source);
    ptodo::check_with_stats(&ctx, &tracked)
}

/// A fixture `.rs` file holding one `// G-allow: <block>` line per joined PINS
/// comment block, so the G-allow lane extracts the blocks' owner cites with the
/// same grammar it applies to a real marker.
fn write_pins_fixture(fx: &mut RepoFixture, ws_root: &Path) {
    let content: String =
        scan_pins_blocks(ws_root).iter().map(|block| format!("// G-allow: {block}\n")).collect();
    fx.write("pins_blocks.rs", &content);
}

/// The g-allow-orphaned findings among `findings`.
fn g_allow_orphaned(findings: &[Finding]) -> Vec<&Finding> {
    findings.iter().filter(|f| f.kind() == Kind::PTodo(PtodoKind::GAllowOrphaned)).collect()
}

/// One line per finding, for a failure message.
fn listed(findings: &[&Finding]) -> String {
    findings
        .iter()
        .map(|f| format!("  {}: {}", f.subject_key(), f.summary()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Scan the PINS array per-entry `//` comment blocks from
/// `engine_seam_orphans_g_allow.rs`. Returns each joined block's raw text; the
/// G-allow lane extracts its owner cites (see [`write_pins_fixture`]).
///
/// Excludes `//!` module-doc lines (which contain origin/provenance refs
/// like the terminal #3533 reference; including them would falsely fire
/// g-allow-orphaned on the current post-#4747 state).
///
/// Starts collecting comment blocks AFTER the `const PINS` declaration
/// line so module-level doc and `///` doc comments are skipped.
fn scan_pins_blocks(ws_root: &Path) -> Vec<String> {
    let pins_path = ws_root.join(PINS_FILE);
    let content = match std::fs::read_to_string(&pins_path) {
        Ok(c) => c,
        Err(_) => return vec![], // missing file — skip gracefully
    };

    let mut blocks = Vec::new();
    let mut in_pins = false;
    let mut block: Vec<String> = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim_start();

        if !in_pins {
            if trimmed.starts_with("const PINS") {
                in_pins = true;
            }
            continue;
        }

        // End of the PINS array.
        if trimmed.starts_with("];") {
            // Flush any trailing comment block (shouldn't happen, but safe).
            if !block.is_empty() {
                blocks.push(block.join(" "));
                block.clear();
            }
            break;
        }

        // Collect contiguous regular `//` comment lines (not `//!` or `///`).
        if trimmed.starts_with("//") && !trimmed.starts_with("//!") && !trimmed.starts_with("///") {
            let body = trimmed.strip_prefix("//").unwrap_or("").trim_start();
            block.push(body.to_string());
        } else if trimmed.starts_with('(') {
            // Found a tuple entry — emit the accumulated comment block.
            if !block.is_empty() {
                blocks.push(block.join(" "));
                block.clear();
            }
        } else if trimmed.is_empty()
            || trimmed.starts_with('"')
            || trimmed.starts_with(')')
            || trimmed.starts_with(',')
        {
            // Whitespace or tuple content — don't reset the comment accumulator.
        } else {
            // Any other non-comment, non-tuple line resets the accumulator.
            block.clear();
        }
    }

    blocks
}

/// Anti-vacuous-green / anti-file-move guard for the graduated seam.
///
/// Post-graduation every engine-seam owner cite is provenance-exempt, so the
/// live scan extracts ZERO owners and the "zero orphaned" assertion can no
/// longer prove the scan actually ran over real markers. This structural check
/// asserts that a STILL-ORPHAN marker governs `pub fn <fn_name>(` in
/// `rel_path` under the shared positional rule,
/// [`g_allow_marker_for`]: the marker sits in the contiguous `//` / `#[…]`
/// block directly above the signature, so inserting an attribute
/// (`#[inline]`, `#[cfg(…)]`, `#[allow(…)]`) or a doc line between the marker
/// and the signature does not spuriously fail. An inner attribute `#![…]`
/// ends that block, since it cannot precede an item (#8199). A file move/rename/deletion that
/// drops the marker fails here — the same event would also un-pin the
/// orphan-producer audit in `engine_seam_orphans_g_allow.rs`.
fn assert_g_allow_marker_above_fn(ws_root: &Path, rel_path: &str, fn_name: &str) {
    let full = ws_root.join(rel_path);
    let content = std::fs::read_to_string(&full)
        .unwrap_or_else(|e| panic!("read {rel_path} for still-orphan marker guard: {e}"));
    let lines: Vec<&str> = content.lines().collect();
    let sig = format!("pub fn {fn_name}(");
    let fn_idx = lines
        .iter()
        .position(|l| l.trim_start().starts_with(&sig))
        .unwrap_or_else(|| {
            panic!(
                "expected `pub fn {fn_name}(` in {rel_path} (still-orphan marker guard); \
                 a move/rename/deletion would remove it — if the seam legitimately \
                 changed, update SOURCE_FILES/PINS and this guard together"
            )
        });
    let marker_ok = g_allow_marker_for(&lines[..fn_idx]).is_some();
    assert!(
        marker_ok,
        "expected a `// G-allow:` marker within the leading comment/attribute \
         block above `pub fn {fn_name}(` in {rel_path} (fn at line {}); the \
         still-orphan marker must remain to suppress the orphan-producer audit.",
        fn_idx + 1,
    );
}

/// Anti-vacuous-green floor for the still-scanned SOURCE_FILES that no longer
/// carry a `// G-allow:` marker (their case-B markers were deleted when task
/// #5255 wired the consumers — boundary/laplacian, and quality whose cite is
/// provenance-exempt). Post-graduation `scan_source_file` returns EMPTY for
/// these files, so a silent move/rename/deletion would leave Test A vacuously
/// green (assertion (a) trivially holds over an empty scan). Assert a
/// representative pinned `pub fn` is still physically present so such drift
/// fails locally here rather than only in the repo-wide gate.
fn assert_pub_fn_present(ws_root: &Path, rel_path: &str, fn_name: &str) {
    let full = ws_root.join(rel_path);
    let content = std::fs::read_to_string(&full)
        .unwrap_or_else(|e| panic!("read {rel_path} for pinned-fn presence guard: {e}"));
    let sig = format!("pub fn {fn_name}(");
    let present = content.lines().any(|l| l.trim_start().starts_with(&sig));
    assert!(
        present,
        "expected `pub fn {fn_name}(` in {rel_path} (pinned-fn presence guard for \
         the graduated seam); a move/rename/deletion silently empties this file's \
         G-allow scan — if the seam legitimately changed, update SOURCE_FILES/PINS \
         and this guard together"
    );
}

// -----------------------------------------------------------------------
// Test A: hermetic, always runs — real markers + synthetic done-cite control.
// -----------------------------------------------------------------------

#[test]
fn engine_seam_g_allow_owner_cites_resolve_live_hermetic() {
    let ws_root = workspace_root();

    // Anti-vacuous-green / anti-file-move guard. Post-graduation (task #5255)
    // every engine-seam owner cite is provenance-exempt, so the G-allow lane
    // extracts no owner in the steady state and the "zero orphaned" assertion below can no longer
    // prove the scan ran. Instead assert a representative pinned symbol is
    // physically present in EVERY scanned SOURCE_FILES entry, so a file
    // move/rename/deletion (which would silently empty that file's G-allow scan)
    // fails here — and would also un-pin the orphan-producer audit in
    // engine_seam_orphans_g_allow.rs. The one still-orphan file is checked at
    // marker granularity (the `// G-allow:` marker must remain in the fn's
    // leading block); the four marker-free files (boundary/laplacian/quality,
    // whose markers were deleted when #5255 wired their consumers, and lib.rs)
    // are checked at `pub fn` granularity, since they carry no marker to key on.
    //
    // A live-owner-cite guard (formerly `all_owner_ids.contains(&4744)`) is no
    // longer possible: the lane's owner grammar skips exempt cites, so a
    // still-extractable cite and a non-orphaned cite are mutually exclusive once
    // the owner is terminal — and all three seam owners (#4743/#4744/#5007) are
    // terminal with no live successor to repoint to. Precedent: feat(4743)
    // 0487726b18 dropped #4743 from this same guard when it graduated.
    assert_g_allow_marker_above_fn(
        &ws_root,
        "crates/reify-mesh-morph/src/elasticity.rs",
        "elasticity_morph_with_cg_opts",
    );
    // The remaining SOURCE_FILES carry no marker; pin one `pub fn` each so a
    // silent move/rename of boundary/laplacian/lib/quality is caught locally.
    assert_pub_fn_present(
        &ws_root,
        "crates/reify-mesh-morph/src/boundary.rs",
        "compute_dirichlet_bcs",
    );
    assert_pub_fn_present(
        &ws_root,
        "crates/reify-mesh-morph/src/laplacian.rs",
        "laplacian_smooth",
    );
    assert_pub_fn_present(
        &ws_root,
        "crates/reify-mesh-morph/src/lib.rs",
        "compose_morph",
    );
    assert_pub_fn_present(
        &ws_root,
        "crates/reify-mesh-morph/src/quality.rs",
        "quality_check",
    );

    // An open status source seeded with the REAL terminal statuses of the
    // now-graduated seam owners (task #5255): #4744 (β morph arm), #4743 (α),
    // and #5007 (quality) are all done; 3429/2947 = cancelled; 2949 = done
    // (debug-RPC provenance). Every scanned cite is provenance-exempt, so in the
    // graduated steady state no owner resolves — but a residual bare terminal
    // cite (e.g. a regression re-adding `#4744` without a `(done)` annotation)
    // WOULD resolve as orphaned and fail assertion (a) below.
    // 9999 = done (synthetic control — must NOT appear in real scanned cites).

    // (a) The real markers in SOURCE_FILES and the PINS comment blocks must
    // yield ZERO g-allow-orphaned findings.
    let (real_findings, stats) =
        sweep_source_files(&ws_root, task_store::open(SEEDED_STATUSES));
    assert_eq!(
        stats.files_scanned,
        SOURCE_FILES.len(),
        "the sweep must read every pinned SOURCE_FILES entry (anti-vacuity)"
    );
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut pins = RepoFixture::new(tmp.path());
    write_pins_fixture(&mut pins, &ws_root);
    let (pins_findings, _) = sweep(&pins, SEEDED_STATUSES, []);
    let orphaned: Vec<&Finding> = g_allow_orphaned(&real_findings)
        .into_iter()
        .chain(g_allow_orphaned(&pins_findings))
        .collect();
    assert!(
        orphaned.is_empty(),
        "ZERO g-allow-orphaned expected for the graduated engine-seam markers \
         (all owners terminal → every cite provenance-exempt → no owner extracted). A \
         non-empty result means a residual BARE terminal cite regressed into a \
         SOURCE_FILES marker or a PINS comment block — annotate it `(done)` or \
         re-home it. Found {} orphaned:\n{}",
        orphaned.len(),
        listed(&orphaned),
    );

    // (b) Synthetic control: a marker citing a `done` task must yield exactly
    // one g-allow-orphaned High finding (test-has-teeth).
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut control = RepoFixture::new(tmp.path());
    control.write(
        "test_control.rs",
        &line_at(1, "// G-allow: synthetic terminal-owner control, task #9999"),
    );
    let (control_findings, _) = sweep(&control, SEEDED_STATUSES, []);
    let control_orphaned = g_allow_orphaned(&control_findings);
    assert_eq!(
        control_orphaned.len(),
        1,
        "synthetic done-cite control must yield exactly one g-allow-orphaned; \
         got {control_findings:?}"
    );
    assert_eq!(control_orphaned[0].severity(), Severity::High);
    assert!(
        control_orphaned[0].detail().contains("#9999"),
        "control finding must name the id: {}",
        control_orphaned[0].detail()
    );
}

// -----------------------------------------------------------------------
// Test B: live drift check, on demand — live task statuses.
// -----------------------------------------------------------------------

/// Live drift check, on demand: resolve the real scanned engine-seam cites
/// against the live task statuses, read through the task API at
/// `fused_memory_client::default_url()`, and assert ZERO g-allow-orphaned.
/// Run it with `--ignored` on a host whose fused-memory serves this project.
///
/// `#[ignore]`d because liveness never reds a commit gate (PRD §19(c)); the
/// cadenced dark-factory 5796 sweep owns live drift. Because it only runs when
/// asked for, unavailable or empty statuses fail loud rather than skipping. Post-graduation
/// (task #5255) the lane extracts no owner, so both sweeps pass trivially; a
/// regression that re-adds a bare terminal owner cite to a SOURCE_FILES marker
/// or a PINS comment block resolves against the live statuses and fails here
/// once that owner is terminal.
#[test]
#[ignore = "on-demand liveness check; owned by the DF 5796 cadenced sweep — run with --ignored in the main checkout"]
fn engine_seam_g_allow_owner_cites_resolve_live_real_db() {
    let ws_root = workspace_root();

    let url = default_url();
    let source = open_status_source(&url, &ws_root);
    if source.statuses().is_none_or(|statuses| statuses.is_empty()) {
        panic!(
            "no task statuses from fused-memory at '{url}' ({}), so cite \
             liveness cannot be checked",
            source.unavailable_cause().unwrap_or("an empty census")
        );
    }

    // The real markers in SOURCE_FILES and the PINS comment blocks, resolved
    // against the live statuses; assert ZERO g-allow-orphaned.
    let (findings, stats) = sweep_source_files(&ws_root, source.clone());
    assert_eq!(
        stats.files_scanned,
        SOURCE_FILES.len(),
        "the sweep must read every pinned SOURCE_FILES entry (anti-vacuity)"
    );
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut pins = RepoFixture::new(tmp.path());
    write_pins_fixture(&mut pins, &ws_root);
    let pins_ctx = pins.context().with_status_source(source);
    let (pins_findings, _) = ptodo::check_with_stats(&pins_ctx, &pins.listing());
    let orphaned: Vec<&Finding> = g_allow_orphaned(&findings)
        .into_iter()
        .chain(g_allow_orphaned(&pins_findings))
        .collect();
    assert!(
        orphaned.is_empty(),
        "ZERO g-allow-orphaned expected for real engine-seam markers against \
         the live task statuses. A cite has drifted to a terminal task. \
         Repoint the G-allow marker(s) and PINS entry to a live owner task.\n\
         {} orphaned finding(s):\n{}",
        orphaned.len(),
        listed(&orphaned),
    );
}
