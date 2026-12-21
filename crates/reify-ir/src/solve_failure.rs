//! Typed solve-failure cause (task 9298, ruling K3-D4).
//!
//! Every solve failure that crosses the solver → engine seam is a typed value
//! rather than a sentence: [`NoProgressReason`] says why a solver declined to
//! answer, and [`SolveFailure`] is what the engine records as an undef cell's
//! cause (`UndefCause::SolveFailed`). A consumer branches on the variant; it
//! never parses the text.
//!
//! # Display is byte-stable
//!
//! Each type's `Display` reproduces, byte for byte, the free-text reason its
//! producer formatted before the reason was typed, so every rendered diagnostic
//! and undef note is unchanged (the same precedent as
//! [`crate::BestFoundReason::describe`]). The wording therefore lives in one
//! place per reason: the `Display` match below, not at the producer.
//!
//! # Layering
//!
//! A leaf module: it imports only `std` and `reify_core`. [`crate::constraint`],
//! [`crate::ranked`] and `value` import it downward, so it adds no module cycle
//! (INV-ARCH-1).
//!
//! # Name
//!
//! The new evaluation core (`reify_eval_instances`) has an unrelated
//! `SolveFailure` of its own, the own-failure of a solve body. This one is the
//! old engine's solver-outcome failure; a module that needs both names one by
//! path.
//!
//! Within this crate it is also distinct from [`crate::SolveFailureCause`]:
//! [`SolveFailure`] is the `Eq + Hash` carrier `UndefCause::SolveFailed`
//! holds, while `SolveFailureCause` is the rich termination cause of a
//! continuous solve, whose `f64` fields make it `PartialEq` only, so it cannot
//! sit inside `UndefCause` (and neither type wraps the other).

use std::fmt;

use reify_core::identity::ValueCellId;

/// Why an objective could not produce an orderable score.
///
/// Structured rather than a disjunctive free-text sentence, because the causes
/// send a user somewhere different, and the two NON-FINITE ones send them as far
/// apart as either does from `Undefined`: `NonFiniteTerm` means the ±Inf/NaN came
/// OUT of a term's own expression and no weight was involved yet, so the fix is in
/// that expression; `NonFiniteFold` means every term value was finite and the
/// combination overflowed anyway, so the fix is in the weights or the magnitudes
/// being combined. Telling a user their "weighted fold" overflowed when their
/// expression handed the fold an `inf` points them at the wrong half of their
/// objective. The solver reports each as its own
/// [`NoProgressReason::ObjectiveAbstained`], so a reader — and a test — can tell
/// which fired.
///
/// Its `Display` is the cause half of that reason; [`AbstentionPoint`] is the
/// other half.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjectiveAbstention {
    /// A term's expression did not evaluate to a number here (e.g. `x / 0`).
    Undefined,
    /// A term's expression evaluated to a number, but not a finite one — the
    /// ±Inf/NaN arrived from the expression itself, before any weight was
    /// applied and before anything was folded.
    NonFiniteTerm,
    /// Every term value was finite and the weighted accumulator went ±Inf/NaN
    /// regardless (task #6377).
    NonFiniteFold,
}

impl fmt::Display for ObjectiveAbstention {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Undefined => "objective expression evaluated to undefined",
            Self::NonFiniteTerm => "objective term evaluated to a non-finite value",
            Self::NonFiniteFold => "objective's weighted fold was non-finite",
        })
    }
}

/// Where the DimensionalSolver measured an [`ObjectiveAbstention`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AbstentionPoint {
    /// The feasible fallback point the solver returns when the simplex did not
    /// improve on the initial point.
    FallbackPoint,
    /// The point the solver converged to.
    SolutionPoint,
}

impl fmt::Display for AbstentionPoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::FallbackPoint => "fallback point",
            Self::SolutionPoint => "solution point",
        })
    }
}

/// Why a solver declined to answer: the reason a `NoProgress` solve result
/// carries.
///
/// One variant per fixed reason, grouped by producer. Exactly three variants
/// carry foreign prose verbatim, because their text is opaque by origin:
/// [`Self::ExecutorError`], [`Self::NotEnumerable`] and
/// [`SolveSpaceNoProgress::PatternBuildFailed`]. There is no catch-all.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum NoProgressReason {
    /// DimensionalSolver: the optimisation executor returned an error, carried
    /// as its rendered text.
    ExecutorError(String),
    /// DimensionalSolver: the executor finished without a best parameter.
    NoBestParam,
    /// DimensionalSolver: the objective could not be scored at the fallback or
    /// solution point.
    ObjectiveAbstained {
        cause: ObjectiveAbstention,
        at: AbstentionPoint,
    },
    /// DimensionalSolver's cost/robustness tradeoff: the cost or min-slack
    /// expression was undefined at an anchor solution.
    TradeoffAnchorUndefined,
    /// CpSatSolver: the problem is not enumerable, with cpsat's own account of
    /// why, carried verbatim.
    NotEnumerable(String),
    /// CpSatSolver: the enumeration node budget ran out before any solution was
    /// found, so the search was truncated rather than exhausted.
    EnumerationBudgetExhausted {
        node_budget: usize,
        auto_params: usize,
        constraints: usize,
    },
    /// SolveSpaceSolver (libslvs adapter).
    SolveSpace(SolveSpaceNoProgress),
    /// The mixed discrete × continuous solve.
    Mixed(MixedNoProgress),
}

impl fmt::Display for NoProgressReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ExecutorError(error) => write!(f, "solver error: {error}"),
            Self::NoBestParam => f.write_str("solver returned no solution"),
            Self::ObjectiveAbstained { cause, at } => write!(f, "{cause} at {at}"),
            Self::TradeoffAnchorUndefined => f.write_str(
                "cost_robustness_tradeoff: cost or min-slack expression evaluated to undefined \
                 at an anchor solution",
            ),
            Self::NotEnumerable(reason) => f.write_str(reason),
            Self::EnumerationBudgetExhausted {
                node_budget,
                auto_params,
                constraints,
            } => write!(
                f,
                "CpSatSolver: enumeration node budget of {node_budget} exhausted while searching \
                 {auto_params} auto params with {constraints} constraints; the search was \
                 TRUNCATED, so the constraints are not known to be unsatisfiable"
            ),
            Self::SolveSpace(reason) => fmt::Display::fmt(reason, f),
            Self::Mixed(reason) => fmt::Display::fmt(reason, f),
        }
    }
}

/// Why the SolveSpace (libslvs) adapter declined to answer.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SolveSpaceNoProgress {
    /// The constraint pattern builder rejected a recognized pattern, with its
    /// message carried verbatim.
    PatternBuildFailed(String),
    /// A constraint matched no geometric pattern the adapter knows.
    UnrecognizedPattern,
    /// No constraint of the problem matched a geometric pattern.
    NoPatternsRecognized,
    /// libslvs did not converge.
    DidNotConverge,
    /// libslvs reported too many unknowns.
    TooManyUnknowns,
    /// The system exceeds the entity count libslvs can index.
    TooLarge,
    /// The adapter's global solver lock was poisoned by an earlier panic.
    LockPoisoned,
    /// libslvs returned a result code the adapter does not know.
    UnknownError(i32),
}

impl fmt::Display for SolveSpaceNoProgress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PatternBuildFailed(message) => f.write_str(message),
            Self::UnrecognizedPattern => f.write_str("unrecognized geometric constraint pattern"),
            Self::NoPatternsRecognized => {
                f.write_str("no geometric constraint patterns recognized")
            }
            Self::DidNotConverge => f.write_str("SolveSpace solver did not converge"),
            Self::TooManyUnknowns => f.write_str("too many unknowns for SolveSpace solver"),
            Self::TooLarge => f.write_str(
                "constraint system too large for SolveSpace (exceeds i32::MAX entities)",
            ),
            Self::LockPoisoned => f.write_str(
                "solver lock poisoned by earlier panic — libslvs global state may be corrupted",
            ),
            Self::UnknownError(code) => {
                write!(f, "SolveSpace solver returned unknown error code {code}")
            }
        }
    }
}

/// Why the mixed discrete × continuous solve declined to answer.
///
/// `enumerated` names the discrete autos the walk enumerated, in problem order.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MixedNoProgress {
    /// mixed_solve's verdict: the enumeration node budget ran out before any
    /// feasible pair was found.
    EnumerationBudgetExhausted {
        node_budget: usize,
        leaves_tried: usize,
        enumerated: Vec<ValueCellId>,
    },
    /// mixed_solve's verdict: the walk was exhausted, some leaves' inner solves
    /// declined to answer, and no leaf yielded a feasible pair.
    LeavesUndecided {
        undecided: usize,
        leaves_tried: usize,
        enumerated: Vec<ValueCellId>,
        first: MixedLeafUndecided,
    },
}

impl fmt::Display for MixedNoProgress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EnumerationBudgetExhausted {
                node_budget,
                leaves_tried,
                enumerated,
            } => write!(
                f,
                "mixed solve: enumeration node budget of {node_budget} exhausted after \
                 {leaves_tried} assignments of the discrete autos {} with no feasible pair; the \
                 search was TRUNCATED, so the constraints are not known to be unsatisfiable",
                CellIdList(enumerated),
            ),
            Self::LeavesUndecided {
                undecided,
                leaves_tried,
                enumerated,
                first,
            } => write!(
                f,
                "mixed solve: {undecided} of {leaves_tried} assignments of the discrete autos {} \
                 could not be decided by the inner solve and none yielded a feasible pair; first \
                 inner reason: {first}",
                CellIdList(enumerated),
            ),
        }
    }
}

/// Why one leaf of the mixed walk was left undecided: the first such leaf's
/// reason is what [`MixedNoProgress::LeavesUndecided`] reports.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MixedLeafUndecided {
    /// mixed_solve's leaf outcome: the inner solve reported no progress, with
    /// its own reason.
    Inner(Box<NoProgressReason>),
    /// mixed_solve's leaf outcome: the inner ranked solve returned no candidate.
    EmptyRanking,
}

impl fmt::Display for MixedLeafUndecided {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Inner(reason) => fmt::Display::fmt(reason, f),
            Self::EmptyRanking => f.write_str("the inner solve returned an empty ranking"),
        }
    }
}

/// Why a solve left its auto params undefined: the cause the engine records as
/// `UndefCause::SolveFailed`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SolveFailure {
    /// The solve result was `Infeasible`. Its diagnostics are reported
    /// separately; every infeasible solve records this one variant.
    Infeasible,
    /// The solve result was `NoProgress`, with the solver's reason.
    NoProgress(NoProgressReason),
}

impl fmt::Display for SolveFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Infeasible => f.write_str("infeasible"),
            Self::NoProgress(reason) => write!(f, "no progress: {reason}"),
        }
    }
}

/// Renders a list of cell ids as `[a, b]`.
///
/// The one home of the list rendering in mixed-solve messages: both
/// [`MixedNoProgress`] reasons render their `enumerated` list through it, and
/// so do the mixed solve's aggregate `Infeasible` diagnostics, so the messages
/// of one walk name its autos alike.
#[derive(Debug, Clone, Copy)]
pub struct CellIdList<'a>(pub &'a [ValueCellId]);

impl fmt::Display for CellIdList<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[")?;
        for (i, id) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{id}")?;
        }
        f.write_str("]")
    }
}
