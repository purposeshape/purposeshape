//! The evaluation status of a value cell: determinacy, undefinedness cause, satisfaction, freshness and the error and result references.

use reify_core::diagnostics::{DiagnosticCode, SourceSpan};
use reify_core::hash::ContentHash;
use reify_core::identity::ValueCellId;

use crate::solve_failure::SolveFailure;

/// The determinacy state of a value cell in the evaluation graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeterminacyState {
    /// Value is fully determined.
    Determined,
    /// Value cannot be determined (missing input, cycle, error).
    Undetermined,
    /// Value is provisionally determined (may change during solving).
    Provisional,
    /// Value is marked auto — to be resolved by the constraint solver.
    Auto,
}

/// WHY a value cell is `undef` — per-cell origin captured by the engine's
/// post-eval classification pass when `capture_undef_causes` is enabled.
///
/// # Task scope
/// This enum is defined in full up-front so task γ (op-sink) can add
/// `OpContractFailed` construction without any enum churn.  Task α
/// (this task) constructs the four Layer-1 variants only;
/// `OpContractFailed` is reserved for task γ.
///
/// # PRD references
/// - §9.2.9 "Tracing" substrate
/// - A1 TRANSPARENCY: recorded in a parallel side-map, never on `Value`
/// - PRD Q4: `Eq + Hash` enables β's dedup-by-(kind, originating-cell)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum UndefCause {
    /// The cell is an unbound required param with no default expression and no
    /// caller-supplied override.  The cell is absent from `EvalResult.values`
    /// but present in `snapshot.values` as `(Undef, Undetermined)` via the
    /// pre-seed in `Snapshot::from_env`.
    Unbound {
        /// The `ValueCellId` of the unbound param.
        param: ValueCellId,
        /// Source span of the param declaration.
        span: SourceSpan,
    },
    /// The cell is an `auto` (or `Provisional`) param that has not yet been
    /// resolved by the constraint solver — either because no solver was
    /// attached to the engine, or because the template's constraint problem
    /// yielded no solution and the cell was not touched.
    ///
    /// Distinguished from `SolveFailed`: here the solver was either absent or
    /// returned `Solved` (updating other cells), but this cell stayed `Undef`.
    AwaitingSolve {
        /// The `ValueCellId` of the unsolved auto param.
        param: ValueCellId,
    },
    /// The cell is an `auto` (or `Provisional`) param whose template's
    /// constraint solve explicitly failed (`SolveResult::Infeasible` or
    /// `SolveResult::NoProgress`).
    ///
    /// Carries the typed [`SolveFailure`] taken from the actual `SolveResult`
    /// (§8.3 — no fabricated detail): `Infeasible`, or `NoProgress` with the
    /// solver's own [`crate::NoProgressReason`]. Its rendering lives in
    /// `SolveFailure`'s `Display` (`crate::solve_failure`).
    SolveFailed(SolveFailure),
    /// The cell's default expression evaluated successfully (all inputs were
    /// determined) but the op returned `Undef` — typically a type/contract
    /// violation in a built-in or user-defined op.
    ///
    /// **Constructed by task γ (the op-sink) only.**  Task α records nothing
    /// for cells that fall into this branch; the variant exists now so γ can
    /// construct it without editing the enum.
    OpContractFailed {
        /// Diagnostic code identifying the violated contract.
        code: DiagnosticCode,
        /// Source span of the offending expression.
        span: SourceSpan,
    },
    /// The cell has an explicit `= undef` default expression (i.e. the author
    /// deliberately wrote `undef` as the param default).
    UserUndef {
        /// Source span of the `undef` literal in the default expression.
        span: SourceSpan,
    },
    /// A realization-dependent member (a feature's datum, a selector's
    /// geometry) was evaluated with no realized world attached, so it has no
    /// value yet.
    AwaitingRealization,
}

/// The satisfaction state of a constraint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Satisfaction {
    /// All constraint conditions are met.
    Satisfied,
    /// At least one constraint condition is violated.
    Violated,
    /// Satisfaction cannot be determined (undef inputs).
    Indeterminate,
}

impl Satisfaction {
    /// Compute a content hash for incremental caching.
    /// Domain-separated with tag byte [10], exclusively reserved for Satisfaction
    /// (Value tags use 0-9, 11+).
    pub fn content_hash(&self) -> ContentHash {
        match self {
            Satisfaction::Satisfied => ContentHash::of(&[10, 0]),
            Satisfaction::Violated => ContentHash::of(&[10, 1]),
            Satisfaction::Indeterminate => ContentHash::of(&[10, 2]),
        }
    }
}

/// An error produced during value evaluation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvalError(pub String);

impl EvalError {
    /// Returns the error message string.
    ///
    /// Provides an accessor so wrappers (e.g. [`ErrorRef`]) can delegate
    /// without depending on the tuple-field representation.
    pub fn message(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for EvalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for EvalError {}

/// Opaque carrier for the last substantive result referenced by
/// [`Freshness::Pending`].
///
/// Wraps `Option<ContentHash>` with private inner field so callers cannot
/// pattern-match on `Some`/`None` directly, satisfying the "opaque type"
/// requirement of the spec.  The two-state semantics (no prior result vs.
/// prior result identified by hash) are exposed via `none()` / `of_hash()`
/// constructors and `has_hash()` / `content_hash()` accessors.
///
/// See arch §7.1 lines 716-728.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultRef(Option<ContentHash>);

impl ResultRef {
    /// Construct a `ResultRef` that carries no prior substantive result.
    pub fn none() -> Self {
        ResultRef(None)
    }

    /// Construct a `ResultRef` that carries the given content hash.
    pub fn of_hash(hash: ContentHash) -> Self {
        ResultRef(Some(hash))
    }

    /// Returns `true` when a prior substantive result is available (identified
    /// by a content hash).  Returns `false` when no prior result exists.
    pub fn has_hash(&self) -> bool {
        self.0.is_some()
    }

    /// Returns the content hash of the last substantive result, if any.
    pub fn content_hash(&self) -> Option<ContentHash> {
        self.0
    }
}

/// Opaque nominal wrapper for an evaluation failure stored in [`Freshness::Failed`].
///
/// Wraps the existing [`EvalError`] with a private inner field.  The
/// public accessors are `message() -> &str` and `code() -> Option<DiagnosticCode>`;
/// `Display` is delegated to the inner `EvalError`.  Use
/// `ErrorRef::from(eval_error)` or `.into()` for ergonomic conversion from
/// any site that already holds an `EvalError`.
///
/// The optional `code` field carries an opaque [`DiagnosticCode`] so that
/// downstream consumers can match on a typed identifier rather than a
/// substring of the message text. See arch §9.2 lines 880-890 and
/// spec §9.6 lines 1799-1819.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorRef {
    error: EvalError,
    code: Option<DiagnosticCode>,
}

impl ErrorRef {
    /// Construct an `ErrorRef` from a plain message string. The diagnostic
    /// code defaults to `None`; use [`ErrorRef::with_code`] to attach one.
    pub fn new(message: impl Into<String>) -> Self {
        ErrorRef {
            error: EvalError(message.into()),
            code: None,
        }
    }

    /// Returns the error message string.
    ///
    /// Delegates to [`EvalError::message`] so the wrapper depends on
    /// `EvalError`'s API rather than its tuple-field representation.
    pub fn message(&self) -> &str {
        self.error.message()
    }

    /// Returns the optional diagnostic code attached to this error.
    pub fn code(&self) -> Option<DiagnosticCode> {
        self.code
    }

    /// Builder: attach a [`DiagnosticCode`] to this error, replacing any
    /// previously-set code.
    pub fn with_code(mut self, code: DiagnosticCode) -> Self {
        self.code = Some(code);
        self
    }
}

impl std::fmt::Display for ErrorRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.error.fmt(f)
    }
}

impl std::error::Error for ErrorRef {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

impl From<EvalError> for ErrorRef {
    fn from(error: EvalError) -> Self {
        ErrorRef { error, code: None }
    }
}

/// Four-variant evaluation lifecycle tag for cached nodes.
///
/// The four variants model the full lifecycle of a node in the incremental
/// evaluation cache: `Final | Intermediate | Pending | Failed`.  All four
/// share the same cache infrastructure (see arch §7.1 line 728).
///
/// See arch §7.1 lines 716-728, arch §9.2 lines 880-890,
/// and spec §9.6 lines 1799-1819.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Freshness {
    /// Committed, fully evaluated; the cached value is authoritative.
    ///
    /// See arch §7.1 lines 716-728.
    Final,
    /// Still refining; generation monotonically increases across passes.
    ///
    /// See arch §7.1 lines 716-728.
    Intermediate { generation: u64 },
    /// Current entry not authoritative; previous best on display (either
    /// gated on upstream, or recomputation in flight via a ComputeNode).
    ///
    /// `last_substantive` carries the opaque identity of the last
    /// known-good result (if any); use [`ResultRef::none()`] when no
    /// prior result exists.
    ///
    /// See arch §7.1 lines 716-728.
    Pending { last_substantive: ResultRef },
    /// Computation failure — see arch §9.2.
    ///
    /// See arch §9.2 lines 880-890 and spec §9.6 lines 1799-1819.
    Failed { error: ErrorRef },
}

impl Default for Freshness {
    /// `Default::default()` returns `Final`; this is the canonical fallback for
    /// cache reads on absent entries (see `CacheStore::freshness`) and pins
    /// task #2326's "default to Final on read" contract.
    fn default() -> Self {
        Freshness::Final
    }
}

impl Freshness {
    /// Returns `true` iff this freshness tag is `Final` — the only state in
    /// which a cached value is authoritative and safe for a downstream
    /// `OnlyRunOnFinalInputs` node to consume.
    ///
    /// Single audit point for the canonical "is final?" check.  Any future
    /// addition of a fifth `Freshness` variant (e.g. a `Provisional` state,
    /// see arch §7.1 lines 716–728) only needs to be handled here rather than
    /// at every `matches!(f, Freshness::Final)` call site.
    ///
    /// See arch §7.1 lines 716–728 and §7.3 lines 762–767.
    pub const fn is_final(&self) -> bool {
        matches!(self, Freshness::Final)
    }
}

#[cfg(test)]
mod tests;
