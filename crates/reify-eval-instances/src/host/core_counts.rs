//! What the host's core has counted so far (contract 2.4).

use crate::host::body_runs::BodyRuns;

// G-allow: a measurement of the host's core; read by tests/instance_cost and the corpus runner's the_runners_cores_run_in_debug_mode
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreCounts {
    /// How many bodies of each kind have been started.
    pub body_runs: BodyRuns,
    /// How many sections have been started on a resource's thread.
    pub sections: u64,
    /// How many times the core has worked out what a path is in a snapshot.
    pub paths_resolved: u64,
    /// How many times the core has probed the store: each step of each
    /// lookup.
    pub store_lookups: u64,
    /// How many times the core has touched an entry of an index.
    pub index_entries_touched: u64,
    /// How many final answers the debug mode re-derived and gave a verdict
    /// on; none with it off.
    pub answers_rederived: u64,
    /// How many runs that claimed their result deterministic the debug mode
    /// ran again to check the claim; none unless the core re-runs claims.
    pub determinism_reruns: u64,
    /// How many of those re-runs compared requests alone, their kind not
    /// hashing its value by value.
    pub reruns_not_compared_by_bits: u64,
}
