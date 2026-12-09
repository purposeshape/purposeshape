//! `ptodo-baseline-gen` — the SINGLE canonical regenerator for
//! `crates/reify-audit/ptodo-baseline.txt` (task δ §6.6).
//!
//! It runs `ptodo::check` over the real working tree and maps every
//! source-marker finding through `Finding::fingerprint` — the exact derivation
//! the ε ratchet check uses — then sorts and deduplicates. Using ONE Rust
//! derivation for both baseline generation and the live ratchet comparison is
//! what makes the drift PRD §6.6 warns about structurally impossible. (The
//! previous doc-only `sed` recipe re-implemented the derivation by hand —
//! stripping `line N:` unconditionally, not folding internal whitespace, and
//! sorting under the default locale — and could silently disagree with
//! `Finding::fingerprint()`. This binary replaces it.)
//!
//! Usage:
//! ```text
//! cargo run --release -p reify-audit --bin ptodo-baseline-gen -- \
//!   --project-root . > crates/reify-audit/ptodo-baseline.txt
//! ```
//!
//! The committed baseline is structural-only and is generated DB-absent, as
//! above (PRD §19): task statuses are read only from an explicit
//! `--fused-memory-url <url>`, never from `$FUSED_MEMORY_URL`, so a run
//! without that flag has no status source by construction. With the flag the
//! liveness kinds are emitted too: fine for diagnostics, never valid for the
//! committed baseline, because `baseline_is_well_formed` rejects them. Such a
//! run loads no task corpus, so it reports only the status-only liveness
//! kinds (no parked-on-anchor, no inverse-lane finding). The fingerprint set is keyed only by
//! findings on a swept source path — the same boundary `baseline_is_well_formed`
//! enforces — so ζ inverse-lane task-keyed findings are correctly excluded.
//!
//! Output: one `path :: kind :: text` fingerprint per line, sorted ascending,
//! deduplicated, with a single trailing newline (empty output → an empty
//! baseline, the §6.4 zero-residual end state). Diagnostics go to stderr.
//!
//! ## Stderr MACHINE CONTRACT (§6.6 scan evidence)
//!
//! Every run emits exactly one machine-readable line to STDERR:
//!
//! ```text
//! @@PTODO_SCAN@@ files_scanned=<N> markers_examined=<M> tasks_db=<absent|present>
//! ```
//!
//! The counters come straight from `ptodo::check_with_stats` (counted inside
//! the single sweep, so they cannot drift from what was actually walked). The
//! line is emitted UNCONDITIONALLY on the normal exit path — including when
//! stdout is empty — and never on stdout, which is the baseline stream: a leak
//! there would corrupt `ptodo-baseline.txt` on the next regen.
//!
//! Its consumer is the vacuity floor in `tests/infra/test_reify_audit_ptodo.sh`,
//! which passes iff the line is present with `files_scanned >= 1`. That floor
//! keys on evidence the detector RAN rather than on what it FOUND; the rationale
//! is in `docs/prds/reify-audit-ptodo-detector.md` §6.6 and is not restated here.
//! A binary predating this contract emits no such line, so a stale/reverted
//! generator fails the floor on evidence rather than on a freshness heuristic.
//!
//! `tasks_db` is `absent` iff `task_rows::tasks_db_degraded` reports a
//! degradation for this run (no census, or PTODO's status lanes (β, ζ,
//! G-allow) did not read it); `present` otherwise. It is an ADDITIVE field
//! under §6.6's extensibility rule, so the vacuity floor and
//! `parse_scan_line`'s required-field check ignore it. Scenario (a)'s DB-absent floor in the same shell test requires
//! `tasks_db=absent` (PRD §19).
//!
//! The human-readable `N fingerprint(s) emitted` line is kept alongside it as
//! the operator-facing diagnostic; nothing keys on that one.
//!
//! ## Exit codes
//!
//! `0` when a baseline was rendered, even an empty one. `2` on `-h`/`--help`
//! or a bad argument: neither renders a baseline, and the documented redirect
//! has already truncated its target, so neither may report success. `3` when
//! `git ls-files` cannot enumerate the tree (not a git work-tree, a git
//! failure, or nothing tracked): nothing reaches stdout and no
//! `@@PTODO_SCAN@@` line is emitted, because no scan ran.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::ExitCode;

// `NoopJCodemunchOps` is the library's: `ptodo::check` never touches the
// jcodemunch seam, but `AuditContext` requires the field.
use reify_audit::kind::Kind;
use reify_audit::ratchet_ledger::regenerator::enumerate_or_refuse;
use reify_audit::task_rows::{StatusSource, tasks_db_degraded};
use reify_audit::{
    AuditContext, Finding, NoopJCodemunchOps, RealGitOps, Subject, fused_memory_client,
};

fn main() -> ExitCode {
    // Minimal arg parse: `--project-root <path>` (default ".") and an optional
    // `--fused-memory-url <url>`. A bare first positional argument is also
    // accepted as the project root for convenience.
    let mut project_root = ".".to_string();
    let mut fused_memory_url: Option<String> = None;
    let mut argv = std::env::args().skip(1);
    while let Some(arg) = argv.next() {
        match arg.as_str() {
            "--project-root" => {
                project_root = argv.next().unwrap_or_else(|| {
                    eprintln!("ptodo-baseline-gen: --project-root requires a value");
                    std::process::exit(2);
                });
            }
            "--fused-memory-url" => {
                fused_memory_url = Some(argv.next().unwrap_or_else(|| {
                    eprintln!("ptodo-baseline-gen: --fused-memory-url requires a value");
                    std::process::exit(2);
                }));
            }
            "-h" | "--help" => {
                eprintln!(
                    "Usage: ptodo-baseline-gen [--project-root <path>] [--fused-memory-url <url>]\n\
                     For the committed baseline, pass no --fused-memory-url: the run is then\n\
                     DB-absent by construction ($FUSED_MEMORY_URL is never read).\n\
                     Emits sorted, deduplicated `path :: kind :: text` fingerprints to stdout."
                );
                // Exit 2, NOT 0: help renders no baseline, and the documented
                // redirect has already truncated its target.
                std::process::exit(2);
            }
            other if !other.starts_with('-') => project_root = other.to_string(),
            other => {
                eprintln!("ptodo-baseline-gen: unknown argument {other:?}");
                std::process::exit(2);
            }
        }
    }

    let root = PathBuf::from(&project_root);
    let git = RealGitOps::new(root.clone());
    let tracked = match enumerate_or_refuse(
        "ptodo-baseline-gen",
        &git,
        &root,
        "crates/reify-audit/ptodo-baseline.txt",
    ) {
        Ok(tracked) => tracked,
        Err(refused) => return refused,
    };
    let status_source = match &fused_memory_url {
        Some(url) => fused_memory_client::open_status_source(url, &root),
        None => StatusSource::Unavailable {
            cause: "no --fused-memory-url: the committed baseline is DB-absent by \
                    construction (PRD §19)"
                .to_string(),
        },
    };
    // `conn` is an inert placeholder the PTODO lanes never read.
    let conn = rusqlite::Connection::open_in_memory()
        .expect("in-memory sqlite connection for AuditContext placeholder");
    let jc = NoopJCodemunchOps;
    let ctx = AuditContext::new(root, &conn, &git, &jc).with_status_source(status_source);

    let (findings, stats) = reify_audit::ptodo::check_with_stats(&ctx, &tracked);
    let tasks_db = if tasks_db_degraded(true, ctx.status_source(), &stats.tasks_db).is_some() {
        "absent"
    } else {
        "present"
    };

    // Keep only source-marker findings: swept source path (same boundary as
    // `baseline_is_well_formed`) AND not a G-allow advisory finding.
    //
    // ζ inverse findings are about a TASK, not a path, so the subject filter
    // excludes them.
    //
    // G-allow advisory findings (g-allow-orphaned / g-allow-unknown-id) are
    // about swept .rs files, so they pass the subject filter, but their kind
    // tokens ("g-allow-*") are outside `ptodo::STRUCTURAL_KINDS`, which
    // `baseline_is_well_formed` enforces — including them would make a
    // future regen fail the kind check. Exclude them explicitly here, mirroring
    // the ζ exclusion. (A DB-absent run emits none anyway.)
    let fingerprints: BTreeSet<String> = findings
        .iter()
        .filter(|f| {
            let on_swept_path = matches!(
                f.subject(),
                Subject::Path(path) if reify_audit::ptodo::is_swept_ext(path)
            );
            let g_allow = matches!(f.kind(), Kind::PTodo(kind) if kind.is_g_allow());
            on_swept_path && !g_allow
        })
        .map(Finding::fingerprint)
        .collect();

    let mut out = String::new();
    for fp in &fingerprints {
        out.push_str(fp);
        out.push('\n');
    }
    // Single write; `out` already carries exactly one trailing newline per line
    // (and is empty when there are no findings → an empty baseline file).
    print!("{out}");
    // MACHINE CONTRACT (§6.6) — emitted on STDERR every run, before the human
    // diagnostic. Grammar and consumer are documented in the module doc above.
    eprintln!(
        "@@PTODO_SCAN@@ files_scanned={} markers_examined={} tasks_db={}",
        stats.files_scanned, stats.markers_examined, tasks_db
    );
    eprintln!("ptodo-baseline-gen: {} fingerprint(s) emitted", fingerprints.len());
    ExitCode::SUCCESS
}
