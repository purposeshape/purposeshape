//! Reify architecture audit forensics.
//!
//! The detectors behind the `reify-audit` binary, one per `--pattern` token
//! ([`pattern_flag::TOKENS`]). Each reports its findings under one or more
//! [`Pattern`]s, and reaches git, runs.db and jcodemunch through the seams
//! below. Its other inputs arrive on the run's [`AuditContext`]: the task
//! corpus, and task statuses as a [`task_rows::StatusSource`] the caller
//! opens. The tree-scanning detectors take the tracked-file listing from git
//! and read the files themselves with `std::fs`. Design:
//! `docs/architecture-audit/f-infra-design.md`.
//!
//! ## Design seams
//!
//! Per `f-infra-design.md` §3 ("pure logic; no scheduler, no MCP server")
//! and §10 (T-1 single-crate, narrow-lock-friendly), the detectors reach
//! git, runs.db and jcodemunch through three seams:
//!
//! 1. **[`task_rows::RunsDb`]** — the context's runs.db handle. Production
//!    opens `<project-root>/data/orchestrator/runs.db` read-only; tests hand
//!    [`task_rows::RunsDb::from_connection`] an in-memory connection seeded
//!    with the schema in `tests/common/schema.rs`.
//! 2. **[`GitOps`] trait** — production uses [`RealGitOps`], which shells out
//!    to `git`; tests use [`MockGitOps`] (gated behind the `test-support`
//!    feature) with HashMap-backed canned answers, or a real repository
//!    (`test_support::RepoFixture`, `tests/real_git_ops.rs`).
//! 3. **[`JCodemunchOps`] trait** — production uses
//!    [`jcodemunch_client::RealJCodemunchOps`], backed by a live jcodemunch
//!    MCP server; tests use [`MockJCodemunchOps`] (gated behind
//!    `feature = "test-support"`) with HashMap-backed canned answers keyed on
//!    `(since_sha, until_sha)` for changed-symbol queries and on the symbol's
//!    name for reference queries, as jcodemunch's own lookup is keyed. Per
//!    `f-infra-design.md` §5 P1.

pub mod kind;
pub mod p5_phantom_done;
pub mod p2_consumer_stub;
pub mod p1_producer_orphan;
pub mod pdead_dead_code;
pub mod puntested;
pub mod ptodo;
pub mod pdssentinel;
pub mod pdiag;
pub mod pdoccover;
pub mod pdoccover_baseline;
pub mod ratchet_ledger;
pub mod pdcheck;
pub mod pcite;
pub mod pprdstatus;
pub mod plinecite;
pub mod plinecite_baseline;
pub mod poldcore;
pub mod pspec;
pub mod pdrop;
pub mod pdrop_baseline;
pub mod pvac;
pub mod pattern_flag;
/// A task's status, parsed once at load, and the classifications the
/// detectors read from it.
pub mod task_status;
/// Crate-internal: the one truncation rule for a list named in a one-line
/// diagnostic or finding detail.
pub(crate) mod capped_list;
/// The run's status-source handle and the scaffolding the status lanes share.
pub mod task_rows;
/// The source-shape recognisers (cfg gates, test regions, G-allow markers,
/// test paths) every structural detector reads through.
pub mod source_shape;
/// Crate-internal: shared text-scanning primitives for the structural
/// detectors. Not part of the detector API surface — the detectors are.
pub(crate) mod scan_util;
/// Crate-internal: the comment-region lexer PDIAG and PDOCCOVER share. Not
/// part of the detector API surface — the detectors are.
pub(crate) mod comment_lex;
/// Crate-internal: the const struct-literal reader the declaration
/// detectors (PDROP and the result-field vacuity gate) share.
pub(crate) mod const_literal;
/// Crate-internal: which tracked files are production Rust a declaration
/// detector reads, the scope PDROP and the result-field vacuity gate share.
pub(crate) mod declaration_scope;
/// Crate-internal: the stdlib `.ri` census (structures, `@optimized`
/// targets) the declaration detectors (PDROP and the result-field vacuity
/// gate) share.
pub(crate) mod stdlib_census;
/// Crate-internal: PTODO lane δ-C's owner-position grammar for task cites.
pub(crate) mod ptodo_promise;
/// Crate-internal: the §8.2 cite grammar PTODO and PPRDSTATUS share. Not part
/// of the detector API surface — the detectors are.
pub(crate) mod cite_grammar;
/// Crate-internal: the old-core hold list's format, invariants and matching rule.
pub(crate) mod old_core_hold;
/// Crate-internal: the paths each ratchet reads, from the one file selection reads too.
pub(crate) mod scope_predicates;
/// Not a detector: public only so the live-serve test harnesses decode MCP
/// response bodies with the same function both clients use.
pub mod mcp_wire;
/// Crate-internal: the one rule for what counts as a completed MCP
/// `initialize`, shared by both MCP clients.
pub(crate) mod mcp_handshake;
/// The MCP streamable-HTTP session both MCP clients wrap. Public only for
/// [`mcp_session::McpError`], the transport error both clients report.
pub mod mcp_session;
pub mod fused_memory_client;
pub mod jcodemunch_client;
pub mod jcodemunch_index;
pub mod jcodemunch_seam;
/// The `reify-audit` CLI's policy behind one entry point, [`cli::run`].
pub mod cli;
/// Crate-internal: the git seam; its public surface is re-exported below.
mod git_ops;
/// Crate-internal: the in-memory branch-history snapshot behind the git seam.
mod git_history;
/// Crate-internal: the jcodemunch seam; its public surface is re-exported below.
mod jcodemunch_ops;
/// Crate-internal: the finding and input shapes; re-exported below.
mod model;
/// Crate-internal: the caller lookup P1 and P5 H2 share.
pub(crate) mod caller_lookup;
/// The working-tree fixture detector tests drive `check(...)` over.
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

pub use git_ops::{
    EnumerationError, GitCommit, GitError, GitOps, RealGitOps, TrackedFiles, LOG_GREP_FORMAT,
};
#[cfg(any(test, feature = "test-support"))]
pub use git_ops::{GitMethod, MockGitOps};
pub use jcodemunch_ops::{
    ChangedSymbol, DeadSymbol, DeclSuppression, JCodemunchCallFailed, JCodemunchOps,
    NoopJCodemunchOps, SymbolReference, UntestedSymbol,
};
#[cfg(any(test, feature = "test-support"))]
pub use jcodemunch_ops::MockJCodemunchOps;
pub use kind::Pattern;
pub use model::{
    AuditContext, DoneProvenance, EvidenceRef, Finding, PreDonePosture, Severity, Subject,
    TaskMetadata,
};
