//! PTODO's sweep over a [`RepoFixture`] tree, shared by the four ptodo test
//! binaries (`ptodo`, `ptodo_liveness`, `ptodo_inverse`,
//! `ptodo_g_allow_liveness`).
//!
//! Per the `common` partial-consumer contract, every item here carries
//! `#[allow(dead_code)]` so a test binary may consume only a subset.

use reify_audit::ptodo::{self, ScanStats};
use reify_audit::test_support::RepoFixture;
use reify_audit::{Finding, TaskMetadata};

use super::task_store;

/// `ptodo::check_with_stats` over `fx`'s tree and listing, with an open
/// status source over `statuses` and the corpus `tasks`: every status lane
/// (liveness, inverse, G-allow) runs.
#[allow(dead_code)]
pub fn sweep(
    fx: &RepoFixture,
    statuses: &[(&str, &str)],
    tasks: impl IntoIterator<Item = TaskMetadata>,
) -> (Vec<Finding>, ScanStats) {
    let ctx = fx
        .context()
        .with_status_source(task_store::open(statuses))
        .with_tasks(task_store::corpus(tasks));
    ptodo::check_with_stats(&ctx, &fx.listing())
}

/// `n - 1` blank filler lines, then `text`: a file whose one marker sits at
/// line `n` (1-based).
#[allow(dead_code)]
pub fn line_at(n: usize, text: &str) -> String {
    assert!(n >= 1, "lines are 1-based");
    format!("{}{text}\n", "\n".repeat(n - 1))
}
