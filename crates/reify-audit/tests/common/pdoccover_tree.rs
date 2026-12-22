//! PDOCCOVER fixture paths, shared fixture text and finding readers, shared
//! by the three pdoccover test binaries (`pdoccover`,
//! `pdoccover_fabrication`, `pdoccover_ledger`).
//!
//! The paths are the paths the detector reads, so a
//! [`RepoFixture`](reify_audit::test_support::RepoFixture) tree reproduces
//! them and nothing depends on the real tree. The census sources and the
//! ledger are the detector's own consts, never a copy, so a move of either
//! moves the fixtures with it.
//!
//! Per the `common` partial-consumer contract, every item here carries
//! `#[allow(dead_code)]` so a test binary may consume only a subset.

use reify_audit::pdoccover_baseline::BASELINE_PATH;
use reify_audit::{EvidenceRef, Finding};

/// The omission census's registry source.
#[allow(dead_code)]
pub const FIX_CENSUS: &str = reify_audit::pdoccover::REGISTRY_CENSUS_PATH;
/// The omission census's second registry source: the geometry builtins' names.
#[allow(dead_code)]
pub const FIX_GEOMETRY_CENSUS: &str = reify_audit::pdoccover::GEOMETRY_NAMES_CENSUS_PATH;
/// The omission fixtures' chunk.
#[allow(dead_code)]
pub const FIX_CHUNK: &str = "crates/reify-mcp/src/tools/chunks/geometry.md";
/// A second chunk path, so the fabrication fixtures do not collide with the
/// omission fixtures' `geometry.md`.
#[allow(dead_code)]
pub const FIX_STDLIB_CHUNK: &str = "crates/reify-mcp/src/tools/chunks/stdlib.md";
/// `.ri` stdlib source — the oracle arm that has no Rust literal to harvest.
#[allow(dead_code)]
pub const FIX_RI: &str = "crates/reify-compiler/stdlib/geometry.ri";
/// The committed ratchet ledger.
#[allow(dead_code)]
pub const FIX_BASELINE: &str = BASELINE_PATH;

/// The chunk that documents `alpha_op` — and nothing else.
#[allow(dead_code)]
pub const ALPHA_CHUNK: &str = "\
# Geometry

- `alpha_op(shape, amount)` — the alpha operation.
";

/// A tracked chunk that documents nothing. An omission fixture with no chunk
/// at all is a degenerate tree, which `check()` reports as `no-chunks:` alone.
#[allow(dead_code)]
pub const SILENT_CHUNK: &str = "# Geometry\n";

/// The detail up to the first space — i.e. the offending name a finding is
/// about.
#[allow(dead_code)]
pub fn finding_name(f: &Finding) -> &str {
    let detail = f.detail();
    detail.split_whitespace().next().unwrap_or(detail)
}

/// The finding's category: its kind's token.
#[allow(dead_code)]
pub fn finding_category(f: &Finding) -> &'static str {
    f.kind().token()
}

/// Each finding as its `(category, name)` pair, in report order.
#[allow(dead_code)]
pub fn category_name_pairs(findings: &[Finding]) -> Vec<(&str, &str)> {
    findings
        .iter()
        .map(|f| (finding_category(f), finding_name(f)))
        .collect()
}

/// Whether the finding's evidence points at the committed ledger.
#[allow(dead_code)]
pub fn cites_baseline(f: &Finding) -> bool {
    f.evidence()
        .iter()
        .any(|e| matches!(e, EvidenceRef::File { path } if path == BASELINE_PATH))
}
