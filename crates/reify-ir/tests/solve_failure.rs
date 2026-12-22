//! Typed solve-failure cause (task 9298, ruling K3-D4).
//!
//! Every solve failure that crosses the solver → engine seam is a typed value,
//! and its `Display` reproduces, byte for byte, the free-text reason the
//! producers formatted before it was typed. Each expected literal below was
//! copied from the producer source it replaces:
//! - reify-constraints `solver/core.rs` (executor error, no best param, the
//!   two objective-abstention sites) and `solver/cost.rs`
//!   (`ObjectiveAbstention`'s causes);
//! - `solver/tradeoff.rs` (the cost/robustness anchor);
//! - `cpsat.rs` (`enumeration_budget_exhausted_reason`);
//! - `solvespace.rs` (the eight SolveSpace reasons);
//! - `mixed_solve.rs` (the two mixed-walk reasons and the empty-ranking leaf).

use reify_core::identity::ValueCellId;
use reify_ir::{
    AbstentionPoint, CellIdList, MixedLeafUndecided, MixedNoProgress, NoProgressReason,
    ObjectiveAbstention, SolveFailure, SolveSpaceNoProgress,
};
use std::collections::HashSet;

// ── ObjectiveAbstention / AbstentionPoint ────────────────────────────────────

#[test]
fn objective_abstention_display_is_the_cause_half_of_the_reason() {
    assert_eq!(
        ObjectiveAbstention::Undefined.to_string(),
        "objective expression evaluated to undefined"
    );
    assert_eq!(
        ObjectiveAbstention::NonFiniteTerm.to_string(),
        "objective term evaluated to a non-finite value"
    );
    assert_eq!(
        ObjectiveAbstention::NonFiniteFold.to_string(),
        "objective's weighted fold was non-finite"
    );
}

#[test]
fn abstention_point_display_names_where_it_was_measured() {
    assert_eq!(AbstentionPoint::FallbackPoint.to_string(), "fallback point");
    assert_eq!(AbstentionPoint::SolutionPoint.to_string(), "solution point");
}

// ── NoProgressReason: DimensionalSolver ──────────────────────────────────────

#[test]
fn executor_error_renders_the_carried_error_after_a_prefix() {
    assert_eq!(
        NoProgressReason::ExecutorError("boom".into()).to_string(),
        "solver error: boom"
    );
}

#[test]
fn no_best_param_renders_no_solution() {
    assert_eq!(
        NoProgressReason::NoBestParam.to_string(),
        "solver returned no solution"
    );
}

#[test]
fn objective_abstained_renders_cause_then_point_for_every_combination() {
    let causes = [
        (
            ObjectiveAbstention::Undefined,
            "objective expression evaluated to undefined",
        ),
        (
            ObjectiveAbstention::NonFiniteTerm,
            "objective term evaluated to a non-finite value",
        ),
        (
            ObjectiveAbstention::NonFiniteFold,
            "objective's weighted fold was non-finite",
        ),
    ];
    let points = [
        (AbstentionPoint::FallbackPoint, "fallback point"),
        (AbstentionPoint::SolutionPoint, "solution point"),
    ];
    for (cause, cause_text) in causes {
        for (at, at_text) in points {
            assert_eq!(
                NoProgressReason::ObjectiveAbstained { cause, at }.to_string(),
                format!("{cause_text} at {at_text}"),
            );
        }
    }
    // One combination spelled out in full, so the join is pinned literally.
    assert_eq!(
        NoProgressReason::ObjectiveAbstained {
            cause: ObjectiveAbstention::Undefined,
            at: AbstentionPoint::SolutionPoint,
        }
        .to_string(),
        "objective expression evaluated to undefined at solution point"
    );
}

#[test]
fn tradeoff_anchor_undefined_renders_the_tradeoff_reason() {
    assert_eq!(
        NoProgressReason::TradeoffAnchorUndefined.to_string(),
        "cost_robustness_tradeoff: cost or min-slack expression evaluated to undefined at an \
         anchor solution"
    );
}

// ── NoProgressReason: CP-SAT ─────────────────────────────────────────────────

#[test]
fn not_enumerable_renders_its_carried_text_verbatim() {
    let text = "CpSatSolver: auto param S.n has no enumerable domain";
    assert_eq!(
        NoProgressReason::NotEnumerable(text.into()).to_string(),
        text
    );
}

#[test]
fn cpsat_enumeration_budget_exhausted_renders_the_truncation_reason() {
    assert_eq!(
        NoProgressReason::EnumerationBudgetExhausted {
            node_budget: 7,
            auto_params: 2,
            constraints: 3,
        }
        .to_string(),
        "CpSatSolver: enumeration node budget of 7 exhausted while searching 2 auto params with 3 \
         constraints; the search was TRUNCATED, so the constraints are not known to be \
         unsatisfiable"
    );
}

// ── NoProgressReason: SolveSpace ─────────────────────────────────────────────

#[test]
fn solvespace_reasons_render_byte_for_byte() {
    let cases = [
        (
            SolveSpaceNoProgress::PatternBuildFailed("point P.a is not on line L.b".into()),
            "point P.a is not on line L.b",
        ),
        (
            SolveSpaceNoProgress::UnrecognizedPattern,
            "unrecognized geometric constraint pattern",
        ),
        (
            SolveSpaceNoProgress::NoPatternsRecognized,
            "no geometric constraint patterns recognized",
        ),
        (
            SolveSpaceNoProgress::DidNotConverge,
            "SolveSpace solver did not converge",
        ),
        (
            SolveSpaceNoProgress::TooManyUnknowns,
            "too many unknowns for SolveSpace solver",
        ),
        (
            SolveSpaceNoProgress::TooLarge,
            "constraint system too large for SolveSpace (exceeds i32::MAX entities)",
        ),
        (
            SolveSpaceNoProgress::LockPoisoned,
            "solver lock poisoned by earlier panic \u{2014} libslvs global state may be corrupted",
        ),
        (
            SolveSpaceNoProgress::UnknownError(-3),
            "SolveSpace solver returned unknown error code -3",
        ),
    ];
    for (reason, expected) in cases {
        assert_eq!(reason.to_string(), expected);
        assert_eq!(NoProgressReason::SolveSpace(reason).to_string(), expected);
    }
}

// ── NoProgressReason: mixed solve ────────────────────────────────────────────

/// The list rendering both mixed no-progress reasons and mixed_solve's
/// aggregate `Infeasible` messages share: bracketed, comma-space separated, in
/// the given order.
#[test]
fn cell_id_list_renders_bracketed_and_comma_space_separated() {
    assert_eq!(CellIdList(&[]).to_string(), "[]");
    assert_eq!(
        CellIdList(&[ValueCellId::new("S", "up")]).to_string(),
        "[S.up]"
    );
    assert_eq!(
        CellIdList(&[ValueCellId::new("S", "b"), ValueCellId::new("S", "a")]).to_string(),
        "[S.b, S.a]"
    );
}

#[test]
fn mixed_enumeration_budget_exhausted_renders_one_enumerated_auto() {
    let reason = NoProgressReason::Mixed(MixedNoProgress::EnumerationBudgetExhausted {
        node_budget: 2,
        leaves_tried: 1,
        enumerated: vec![ValueCellId::new("S", "up")],
    });
    assert_eq!(
        reason.to_string(),
        "mixed solve: enumeration node budget of 2 exhausted after 1 assignments of the discrete \
         autos [S.up] with no feasible pair; the search was TRUNCATED, so the constraints are not \
         known to be unsatisfiable"
    );
}

#[test]
fn mixed_enumeration_budget_exhausted_joins_enumerated_autos_with_comma_space() {
    let reason = NoProgressReason::Mixed(MixedNoProgress::EnumerationBudgetExhausted {
        node_budget: 4,
        leaves_tried: 3,
        enumerated: vec![ValueCellId::new("S", "a"), ValueCellId::new("S", "b")],
    });
    assert_eq!(
        reason.to_string(),
        "mixed solve: enumeration node budget of 4 exhausted after 3 assignments of the discrete \
         autos [S.a, S.b] with no feasible pair; the search was TRUNCATED, so the constraints are \
         not known to be unsatisfiable"
    );
}

#[test]
fn mixed_leaves_undecided_renders_the_first_inner_reason() {
    let reason = NoProgressReason::Mixed(MixedNoProgress::LeavesUndecided {
        undecided: 2,
        leaves_tried: 3,
        enumerated: vec![ValueCellId::new("S", "a"), ValueCellId::new("S", "b")],
        first: MixedLeafUndecided::Inner(Box::new(NoProgressReason::NoBestParam)),
    });
    let text = reason.to_string();
    assert_eq!(
        text,
        "mixed solve: 2 of 3 assignments of the discrete autos [S.a, S.b] could not be decided by \
         the inner solve and none yielded a feasible pair; first inner reason: solver returned no \
         solution"
    );
    assert!(text.ends_with("first inner reason: solver returned no solution"));
}

#[test]
fn mixed_leaf_undecided_empty_ranking_renders_its_literal() {
    assert_eq!(
        MixedLeafUndecided::EmptyRanking.to_string(),
        "the inner solve returned an empty ranking"
    );
    let reason = NoProgressReason::Mixed(MixedNoProgress::LeavesUndecided {
        undecided: 1,
        leaves_tried: 1,
        enumerated: vec![ValueCellId::new("S", "up")],
        first: MixedLeafUndecided::EmptyRanking,
    });
    assert_eq!(
        reason.to_string(),
        "mixed solve: 1 of 1 assignments of the discrete autos [S.up] could not be decided by the \
         inner solve and none yielded a feasible pair; first inner reason: the inner solve \
         returned an empty ranking"
    );
}

#[test]
fn mixed_leaf_undecided_inner_renders_the_inner_reason_verbatim() {
    let inner = NoProgressReason::SolveSpace(SolveSpaceNoProgress::DidNotConverge);
    assert_eq!(
        MixedLeafUndecided::Inner(Box::new(inner.clone())).to_string(),
        inner.to_string()
    );
}

// ── SolveFailure ─────────────────────────────────────────────────────────────

#[test]
fn solve_failure_infeasible_renders_infeasible() {
    assert_eq!(SolveFailure::Infeasible.to_string(), "infeasible");
}

#[test]
fn solve_failure_no_progress_prefixes_its_reason() {
    assert_eq!(
        SolveFailure::NoProgress(NoProgressReason::NoBestParam).to_string(),
        "no progress: solver returned no solution"
    );
}

// ── Value semantics: the UndefCause dedup contract ───────────────────────────

#[test]
fn equal_failures_collapse_in_a_hash_set() {
    let mut set = HashSet::new();
    set.insert(SolveFailure::Infeasible);
    set.insert(SolveFailure::Infeasible);
    set.insert(SolveFailure::NoProgress(NoProgressReason::ExecutorError(
        "boom".into(),
    )));
    set.insert(SolveFailure::NoProgress(NoProgressReason::ExecutorError(
        "boom".into(),
    )));
    assert_eq!(set.len(), 2);
}

#[test]
fn infeasible_differs_from_every_no_progress() {
    assert_ne!(
        SolveFailure::Infeasible,
        SolveFailure::NoProgress(NoProgressReason::NoBestParam)
    );
}

#[test]
fn no_progress_failures_with_different_reasons_differ() {
    assert_ne!(
        SolveFailure::NoProgress(NoProgressReason::NoBestParam),
        SolveFailure::NoProgress(NoProgressReason::TradeoffAnchorUndefined)
    );
    assert_ne!(
        NoProgressReason::ObjectiveAbstained {
            cause: ObjectiveAbstention::Undefined,
            at: AbstentionPoint::SolutionPoint,
        },
        NoProgressReason::ObjectiveAbstained {
            cause: ObjectiveAbstention::Undefined,
            at: AbstentionPoint::FallbackPoint,
        }
    );
}
