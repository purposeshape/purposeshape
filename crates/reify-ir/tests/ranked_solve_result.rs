//! Integration tests for RankedSolveResult carrier types (PRD ranked-solve-result §3.1).
//!
//! Written TDD: each test/impl step pair adds a new type, going RED→GREEN.
//! Step 1 (RED): OptimalityStatus variants, reason round-trip, Debug, Clone.
//! Step 3 (RED): RankedCandidate construction, field access, Debug, Clone.
//! Step 5 (RED): RankedSolveResult construction, destructure, Debug, Clone.

use reify_ir::OptimalityStatus;
use reify_ir::{BestFoundReason, RankedCandidate, RankedSolveResult, Value};
use reify_ir::{Completeness, PartialReason};
use reify_core::diagnostics::{Diagnostic, DiagnosticCode};
use reify_ir::{AbstentionPoint, NoProgressReason, ObjectiveAbstention, SolveResult};
use reify_core::identity::ValueCellId;
use std::collections::HashMap;

// ── BestFoundReason enum (S2, task #4871) ────────────────────────────────────

/// [S2] BestFoundReason enum: variants construct, are PartialEq, and describe()
/// returns four pairwise-distinct non-empty strings.
///
/// The test intentionally does NOT pin describe() wording via substring checks —
/// that would relocate the rewording-fragility the enum was introduced to remove.
/// The real behavioral contract (which variant fires the gate) is covered by
/// `best_found_reason_stopped_at_budget_classifies_every_variant` below.
///
/// RED until step-3 introduces the enum in ranked.rs and re-exports it from lib.rs.
#[test]
fn best_found_reason_variants_describe() {
    // All four variants must be constructible and are Copy + PartialEq.
    assert_eq!(BestFoundReason::IterationLimit, BestFoundReason::IterationLimit);
    assert_eq!(BestFoundReason::ConvergedWithinBudget, BestFoundReason::ConvergedWithinBudget);
    assert_eq!(BestFoundReason::Unreported, BestFoundReason::Unreported);
    assert_eq!(BestFoundReason::EnumerationBudget, BestFoundReason::EnumerationBudget);

    // Each variant must map to a non-empty describe() string, and all four
    // strings must be pairwise distinct.  This locks the round-trip contract
    // without pinning exact wording (which would recreate the rewording-fragility
    // the enum was designed to remove — S2 plan note).
    let il_desc = BestFoundReason::IterationLimit.describe();
    let cb_desc = BestFoundReason::ConvergedWithinBudget.describe();
    let ur_desc = BestFoundReason::Unreported.describe();
    let eb_desc = BestFoundReason::EnumerationBudget.describe();

    assert!(!il_desc.is_empty(), "IterationLimit.describe() must be non-empty");
    assert!(!cb_desc.is_empty(), "ConvergedWithinBudget.describe() must be non-empty");
    assert!(!ur_desc.is_empty(), "Unreported.describe() must be non-empty");
    assert!(!eb_desc.is_empty(), "EnumerationBudget.describe() must be non-empty");

    assert_ne!(il_desc, cb_desc, "IterationLimit and ConvergedWithinBudget must describe() differently");
    assert_ne!(il_desc, ur_desc, "IterationLimit and Unreported must describe() differently");
    assert_ne!(cb_desc, ur_desc, "ConvergedWithinBudget and Unreported must describe() differently");
    assert_ne!(eb_desc, il_desc, "EnumerationBudget and IterationLimit must describe() differently");
    assert_ne!(eb_desc, cb_desc, "EnumerationBudget and ConvergedWithinBudget must describe() differently");
    assert_ne!(eb_desc, ur_desc, "EnumerationBudget and Unreported must describe() differently");

    // OptimalityStatus::BestFound accepts BestFoundReason in the reason field.
    let status = OptimalityStatus::BestFound { reason: BestFoundReason::IterationLimit };
    assert!(matches!(status, OptimalityStatus::BestFound { reason: BestFoundReason::IterationLimit }));
}

/// `stopped_at_budget()` is the one predicate the engine's
/// `W_SOLVER_OPTIMALITY_UNPROVEN` gate consults, so this pins that classification
/// for every variant.
#[test]
fn best_found_reason_stopped_at_budget_classifies_every_variant() {
    assert!(BestFoundReason::IterationLimit.stopped_at_budget());
    assert!(BestFoundReason::EnumerationBudget.stopped_at_budget());
    assert!(!BestFoundReason::ConvergedWithinBudget.stopped_at_budget());
    assert!(!BestFoundReason::Unreported.stopped_at_budget());
}

// ── OptimalityStatus ─────────────────────────────────────────────────────────

#[test]
fn optimality_status_variants_construct() {
    let _proven = OptimalityStatus::ProvenOptimal;
    let _best = OptimalityStatus::BestFound { reason: BestFoundReason::IterationLimit };
    let _feasibility = OptimalityStatus::FeasibilityOnly;
}

#[test]
fn optimality_status_best_found_reason_round_trips() {
    let status = OptimalityStatus::BestFound { reason: BestFoundReason::IterationLimit };
    match status {
        OptimalityStatus::BestFound { reason } => {
            assert_eq!(reason, BestFoundReason::IterationLimit);
        }
        _ => panic!("expected BestFound"),
    }
}

#[test]
fn optimality_status_debug_smoke() {
    assert!(format!("{:?}", OptimalityStatus::ProvenOptimal).contains("ProvenOptimal"));
    assert!(
        format!(
            "{:?}",
            OptimalityStatus::BestFound { reason: BestFoundReason::IterationLimit }
        )
        .contains("BestFound")
    );
    assert!(format!("{:?}", OptimalityStatus::FeasibilityOnly).contains("FeasibilityOnly"));
}

#[test]
fn optimality_status_clone_smoke() {
    let status = OptimalityStatus::BestFound { reason: BestFoundReason::ConvergedWithinBudget };
    let cloned = status.clone();
    assert_eq!(format!("{:?}", status), format!("{:?}", cloned));
}

// ── RankedCandidate ──────────────────────────────────────────────────────────

#[test]
fn ranked_candidate_with_objective_score() {
    let mut values: HashMap<ValueCellId, Value> = HashMap::new();
    values.insert(ValueCellId::new("Part", "x"), Value::length(0.05));

    let candidate = RankedCandidate {
        values,
        objective_score: Some(1.0),
        unique: true,
    };

    assert!(candidate.values.contains_key(&ValueCellId::new("Part", "x")));
    assert_eq!(candidate.objective_score, Some(1.0));
    assert!(candidate.unique);
}

#[test]
fn ranked_candidate_feasibility_only() {
    let candidate = RankedCandidate {
        values: HashMap::new(),
        objective_score: None,
        unique: false,
    };

    assert!(candidate.objective_score.is_none());
    assert!(!candidate.unique);
}

#[test]
fn ranked_candidate_debug_and_clone_smoke() {
    let mut values: HashMap<ValueCellId, Value> = HashMap::new();
    values.insert(ValueCellId::new("Part", "y"), Value::length(0.1));

    let candidate = RankedCandidate { values, objective_score: Some(2.0), unique: false };
    let cloned = candidate.clone();
    let d1 = format!("{:?}", candidate);
    let d2 = format!("{:?}", cloned);
    assert!(d1.contains("RankedCandidate"));
    assert_eq!(d1, d2);
}

// ── RankedSolveResult ────────────────────────────────────────────────────────

fn make_candidate() -> RankedCandidate {
    let mut values = HashMap::new();
    values.insert(ValueCellId::new("Part", "x"), Value::length(0.05));
    RankedCandidate { values, objective_score: Some(0.5), unique: false }
}

#[test]
fn ranked_solve_result_ranked_variant() {
    let result = RankedSolveResult::Ranked {
        candidates: vec![make_candidate()],
        optimality: OptimalityStatus::BestFound {
            reason: BestFoundReason::IterationLimit,
        },
        completeness: Completeness::not_attempted(),
    };

    match result {
        RankedSolveResult::Ranked { candidates, optimality, .. } => {
            assert_eq!(candidates.len(), 1);
            assert!(matches!(optimality, OptimalityStatus::BestFound { .. }));
        }
        _ => panic!("expected Ranked"),
    }
}

#[test]
fn ranked_solve_result_infeasible_variant() {
    let result = RankedSolveResult::Infeasible {
        diagnostics: vec![Diagnostic::warning("no feasible point")],
    };

    match result {
        RankedSolveResult::Infeasible { diagnostics } => {
            assert_eq!(diagnostics.len(), 1);
        }
        _ => panic!("expected Infeasible"),
    }
}

#[test]
fn ranked_solve_result_no_progress_variant() {
    let result = RankedSolveResult::NoProgress {
        reason: NoProgressReason::NoBestParam,
    };

    match result {
        RankedSolveResult::NoProgress { reason } => {
            assert_eq!(reason, NoProgressReason::NoBestParam);
        }
        _ => panic!("expected NoProgress"),
    }
}

#[test]
fn ranked_solve_result_debug_and_clone_smoke() {
    let result = RankedSolveResult::Ranked {
        candidates: vec![make_candidate()],
        optimality: OptimalityStatus::ProvenOptimal,
        completeness: Completeness::not_attempted(),
    };
    let cloned = result.clone();
    let d1 = format!("{:?}", result);
    let d2 = format!("{:?}", cloned);
    assert!(d1.contains("Ranked"));
    assert_eq!(d1, d2);
}

// ── Completeness carrier on Ranked (solution-set-completeness §3.1, #6706) ────

/// `RankedSolveResult::Ranked` carries the additive `completeness` field and it
/// round-trips out of a full three-binding destructure.
///
/// The optimality binding is present but nothing is asserted about it: #6706 does
/// not touch the optimality axis.
#[test]
fn ranked_carries_completeness() {
    let result = RankedSolveResult::Ranked {
        candidates: vec![make_candidate()],
        optimality: OptimalityStatus::FeasibilityOnly,
        completeness: Completeness::Exhaustive,
    };

    match &result {
        RankedSolveResult::Ranked { candidates, optimality: _, completeness } => {
            assert_eq!(candidates.len(), 1);
            assert_eq!(*completeness, Completeness::Exhaustive);
        }
        _ => panic!("expected Ranked"),
    }

    // Clone and Debug still hold with the new field.
    let cloned = result.clone();
    let d1 = format!("{result:?}");
    assert_eq!(d1, format!("{cloned:?}"));
    assert!(d1.contains("Ranked"));
    assert!(d1.contains("Exhaustive"), "completeness must appear in Debug");
}

/// A `Partial` verdict on `Ranked` round-trips its reason, so a consumer can
/// attribute the decline without reaching past the carrier.
#[test]
fn ranked_carries_partial_completeness_with_reason() {
    let result = RankedSolveResult::Ranked {
        candidates: vec![make_candidate()],
        optimality: OptimalityStatus::FeasibilityOnly,
        completeness: Completeness::Partial { reason: PartialReason::NotAttempted },
    };

    match result {
        RankedSolveResult::Ranked { completeness, .. } => {
            assert_eq!(
                completeness,
                Completeness::Partial { reason: PartialReason::NotAttempted }
            );
        }
        _ => panic!("expected Ranked"),
    }
}

// ── Ranked → plain downgrade (task 9298, ruling K3-D4) ───────────────────────
//
// One home each for the I2 check (`winner`), the candidate → `Solved`
// projection (`RankedCandidate::to_solved`) and the failure-arm re-map
// (`into_winner`), replacing the hand copies at the engine and registry seams.

fn two_candidates() -> (RankedCandidate, RankedCandidate) {
    let mut v0 = HashMap::new();
    v0.insert(ValueCellId::new("Part", "x"), Value::length(0.01));
    let mut v1 = HashMap::new();
    v1.insert(ValueCellId::new("Part", "x"), Value::length(0.02));
    (
        RankedCandidate {
            values: v0,
            objective_score: Some(1.0),
            unique: false,
        },
        RankedCandidate {
            values: v1,
            objective_score: Some(2.0),
            unique: true,
        },
    )
}

/// (a) Index 0 is the winner — not the best-unique candidate, not the last one.
#[test]
fn into_winner_projects_candidate_zero_to_solved() {
    let (c0, c1) = two_candidates();
    let expected_values = c0.values.clone();
    let ranked = RankedSolveResult::Ranked {
        candidates: vec![c0, c1],
        optimality: OptimalityStatus::ProvenOptimal,
        completeness: Completeness::not_attempted(),
    };
    match ranked.into_winner() {
        SolveResult::Solved { values, unique } => {
            assert_eq!(values, expected_values);
            assert!(!unique, "the winner's own `unique` (false) must be carried");
        }
        other => panic!("expected Solved, got {other:?}"),
    }
}

/// (b) `Infeasible` passes through with the same diagnostics.
#[test]
fn into_winner_passes_infeasible_through() {
    let ranked = RankedSolveResult::Infeasible {
        diagnostics: vec![
            Diagnostic::error("x >= 8mm contradicts x <= 2mm")
                .with_code(DiagnosticCode::ConstraintUnsatisfiable),
            Diagnostic::warning("second"),
        ],
    };
    match ranked.into_winner() {
        SolveResult::Infeasible { diagnostics } => {
            let got: Vec<_> = diagnostics
                .iter()
                .map(|d| (d.message.as_str(), d.code))
                .collect();
            assert_eq!(
                got,
                vec![
                    (
                        "x >= 8mm contradicts x <= 2mm",
                        Some(DiagnosticCode::ConstraintUnsatisfiable)
                    ),
                    ("second", None),
                ]
            );
        }
        other => panic!("expected Infeasible, got {other:?}"),
    }
}

/// (b) `NoProgress` passes through with the same reason.
#[test]
fn into_winner_passes_no_progress_through() {
    let reason = NoProgressReason::ObjectiveAbstained {
        cause: ObjectiveAbstention::Undefined,
        at: AbstentionPoint::SolutionPoint,
    };
    let ranked = RankedSolveResult::NoProgress {
        reason: reason.clone(),
    };
    match ranked.into_winner() {
        SolveResult::NoProgress { reason: got } => {
            assert_eq!(got, reason, "the typed reason must pass through unchanged");
        }
        other => panic!("expected NoProgress, got {other:?}"),
    }
}

/// (c) `winner()` is candidate 0 for `Ranked`, `None` for both failure arms.
#[test]
fn winner_is_candidate_zero_or_none() {
    let (c0, c1) = two_candidates();
    let ranked = RankedSolveResult::Ranked {
        candidates: vec![c0, c1],
        optimality: OptimalityStatus::ProvenOptimal,
        completeness: Completeness::not_attempted(),
    };
    let RankedSolveResult::Ranked { candidates, .. } = &ranked else {
        unreachable!()
    };
    let winner = ranked.winner().expect("Ranked has a winner");
    assert!(
        std::ptr::eq(winner, &candidates[0]),
        "winner() must borrow candidates[0]"
    );

    let infeasible = RankedSolveResult::Infeasible {
        diagnostics: vec![],
    };
    assert!(infeasible.winner().is_none());
    let no_progress = RankedSolveResult::NoProgress {
        reason: NoProgressReason::NoBestParam,
    };
    assert!(no_progress.winner().is_none());
}

/// (d) `optimality()` is the Ranked arm's status, `None` for both failure arms.
#[test]
fn optimality_is_the_ranked_status_or_none() {
    let ranked = RankedSolveResult::Ranked {
        candidates: vec![make_candidate()],
        optimality: OptimalityStatus::BestFound {
            reason: BestFoundReason::IterationLimit,
        },
        completeness: Completeness::not_attempted(),
    };
    assert!(matches!(
        ranked.optimality(),
        Some(OptimalityStatus::BestFound {
            reason: BestFoundReason::IterationLimit
        })
    ));

    let infeasible = RankedSolveResult::Infeasible {
        diagnostics: vec![],
    };
    assert!(infeasible.optimality().is_none());
    let no_progress = RankedSolveResult::NoProgress {
        reason: NoProgressReason::NoBestParam,
    };
    assert!(no_progress.optimality().is_none());
}

/// (e) `to_solved` is the one candidate → `Solved` projection.
#[test]
fn to_solved_projects_values_and_unique() {
    let (_, c1) = two_candidates();
    match c1.to_solved() {
        SolveResult::Solved { values, unique } => {
            assert_eq!(values, c1.values);
            assert_eq!(unique, c1.unique);
        }
        other => panic!("expected Solved, got {other:?}"),
    }
}

/// (f) I2 is enforced in its one home: `into_winner` on an empty ranking panics.
#[test]
#[should_panic(expected = "RankedSolveResult::Ranked must carry >=1 candidate (I2)")]
fn into_winner_on_an_empty_ranking_violates_i2() {
    let ranked = RankedSolveResult::Ranked {
        candidates: vec![],
        optimality: OptimalityStatus::FeasibilityOnly,
        completeness: Completeness::not_attempted(),
    };
    let _ = ranked.into_winner();
}

/// (f) I2 is enforced in its one home: `winner` on an empty ranking panics.
#[test]
#[should_panic(expected = "RankedSolveResult::Ranked must carry >=1 candidate (I2)")]
fn winner_on_an_empty_ranking_violates_i2() {
    let ranked = RankedSolveResult::Ranked {
        candidates: vec![],
        optimality: OptimalityStatus::FeasibilityOnly,
        completeness: Completeness::not_attempted(),
    };
    let _ = ranked.winner();
}

// ── Consuming accessors (task 9298 amendment) ────────────────────────────────
//
// `into_ranked_parts` is the registry's one-match consumer: the full candidate
// vector and the status on success, the failure arm already downgraded
// otherwise. `RankedCandidate::into_solved` is the consuming twin of
// `to_solved`, which `into_winner` moves the winner through.

/// (g) `Ranked` yields the whole vector, in order, and its optimality status.
#[test]
fn into_ranked_parts_yields_every_candidate_and_the_status() {
    let (c0, c1) = two_candidates();
    let expected = vec![c0.values.clone(), c1.values.clone()];
    let ranked = RankedSolveResult::Ranked {
        candidates: vec![c0, c1],
        optimality: OptimalityStatus::BestFound {
            reason: BestFoundReason::IterationLimit,
        },
        completeness: Completeness::not_attempted(),
    };
    match ranked.into_ranked_parts() {
        Ok((candidates, optimality)) => {
            let got: Vec<_> = candidates.into_iter().map(|c| c.values).collect();
            assert_eq!(got, expected, "every candidate, best-first, must survive");
            assert!(matches!(
                optimality,
                OptimalityStatus::BestFound {
                    reason: BestFoundReason::IterationLimit
                }
            ));
        }
        Err(other) => panic!("expected Ok, got Err({other:?})"),
    }
}

/// (g) `Infeasible` comes back downgraded, with the same diagnostics.
#[test]
fn into_ranked_parts_downgrades_infeasible() {
    let ranked = RankedSolveResult::Infeasible {
        diagnostics: vec![
            Diagnostic::error("x >= 8mm contradicts x <= 2mm")
                .with_code(DiagnosticCode::ConstraintUnsatisfiable),
        ],
    };
    match ranked.into_ranked_parts() {
        Err(SolveResult::Infeasible { diagnostics }) => {
            let got: Vec<_> = diagnostics
                .iter()
                .map(|d| (d.message.as_str(), d.code))
                .collect();
            assert_eq!(
                got,
                vec![(
                    "x >= 8mm contradicts x <= 2mm",
                    Some(DiagnosticCode::ConstraintUnsatisfiable)
                )]
            );
        }
        other => panic!("expected Err(Infeasible), got {other:?}"),
    }
}

/// (g) `NoProgress` comes back downgraded, with the same typed reason.
#[test]
fn into_ranked_parts_downgrades_no_progress() {
    let reason = NoProgressReason::NoBestParam;
    let ranked = RankedSolveResult::NoProgress {
        reason: reason.clone(),
    };
    match ranked.into_ranked_parts() {
        Err(SolveResult::NoProgress { reason: got }) => assert_eq!(got, reason),
        other => panic!("expected Err(NoProgress), got {other:?}"),
    }
}

/// (g) I2 holds for `into_ranked_parts` too: an empty ranking never reaches
/// the caller as `Ok`.
#[test]
#[should_panic(expected = "RankedSolveResult::Ranked must carry >=1 candidate (I2)")]
fn into_ranked_parts_on_an_empty_ranking_violates_i2() {
    let ranked = RankedSolveResult::Ranked {
        candidates: vec![],
        optimality: OptimalityStatus::FeasibilityOnly,
        completeness: Completeness::not_attempted(),
    };
    let _ = ranked.into_ranked_parts();
}

/// (h) `into_solved` is the same projection as `to_solved`, by value.
#[test]
fn into_solved_projects_values_and_unique() {
    let (_, c1) = two_candidates();
    let expected_values = c1.values.clone();
    let expected_unique = c1.unique;
    match c1.into_solved() {
        SolveResult::Solved { values, unique } => {
            assert_eq!(values, expected_values);
            assert_eq!(unique, expected_unique);
        }
        other => panic!("expected Solved, got {other:?}"),
    }
}
