//! What the host's core reported of itself while it answered: a fault of
//! the core or of a kind's obligations, never an answer, so the answers told
//! stand. Each text is the Debug rendering of the core's value, as
//! `HostAnswer::Pending` carries one, so no engine type crosses the host's
//! interface; nothing routes on it.

// G-allow: what the host's core reported; the corpus runner turns each into a problem naming its entry
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreReport {
    /// In the debug mode, re-deriving the final answer told at `path` from
    /// its snapshot's index found `rederived` (contract 4.4).
    Disagreed { path: String, rederived: String },
    /// A run of the kind whose id text is `kind`, at `path`, claimed its
    /// result deterministic, and `failure` says how the claim proved false
    /// (contract 5.6).
    ClaimFailed {
        path: String,
        kind: &'static str,
        failure: String,
    },
}
