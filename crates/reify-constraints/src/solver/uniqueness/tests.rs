//! Unit tests of the uniqueness layer: `verify_uniqueness`, its perturbation
//! anchors, `solutions_agree`, `classify_uniqueness` and `best_found_reason`.

use reify_ir::{ResolutionProblem, ValueMap};

use crate::solver::derive::Determinedness;
use crate::test_support::{domain_table_of, real_auto_param};

// ---- shared solver test helpers ----

/// Returns a `Value::Scalar` with the given `si_value` and `DimensionVector::LENGTH`.
/// `solutions_agree_*` and `build_perturbation_anchors_*` tests use `Type::length()`, so a
/// fixed-dimension helper avoids repeating the dimension on every call site.
fn scalar(v: f64) -> reify_ir::Value {
    use reify_core::DimensionVector;
    use reify_ir::Value;
    Value::Scalar {
        si_value: v,
        dimension: DimensionVector::LENGTH,
    }
}

/// Returns a canonical single-param tuple: (`ValueCellId::new("Part","x")`, one-element
/// `Vec<AutoParam>` with `Type::length()`, `free: false`).
/// Used by `solutions_agree_*` and `build_perturbation_anchors_*` tests that work with one parameter.
fn test_param() -> (reify_core::ValueCellId, Vec<reify_ir::AutoParam>) {
    use reify_core::{Type, ValueCellId};
    use reify_ir::AutoParam;
    let id = ValueCellId::new("Part", "x");
    let params = vec![AutoParam {
        id: id.clone(),
        param_type: Type::length(),
        free: false,
    }];
    (id, params)
}

/// The reflection box the `build_perturbation_anchors_*` fixtures below were
/// written against: `(0.0, 1.0)` for every param, handed straight to
/// [`super::build_perturbation_anchors`]' caller-supplied box (task #5618).
fn unit_box(params: &[reify_ir::AutoParam]) -> Vec<(f64, f64)> {
    vec![(0.0, 1.0); params.len()]
}

// ---- end shared solver test helpers ----

// ---- verify_uniqueness test helpers ----

/// Runs `verify_uniqueness(problem, solved_values)` under a warn-capturing tracing
/// subscriber and asserts the aggregated WARN contract:
///
/// 1. Exactly one WARN event containing `"midpoint as comparison anchor"` is emitted.
/// 2. Every substring in `expected_warn_substrings` appears in the joined WARN messages
///    (verifies that the relevant `ValueCellId`s were rendered into the message body via
///    the `{:?}` placeholder; `WarnCapturingSubscriber`'s `MessageVisitor` only captures
///    the `message` field and ignores all structured fields — see
///    `crates/reify-test-support/src/tracing_support.rs`).
///
/// Returns the [`Determinedness`] verdict so each call site can assert it with its
/// own descriptive message, consistent with the named-local style of the sibling tests.
///
/// See the section comment below (above `verify_uniqueness_aggregates_warn_for_multiple_missing_params`)
/// for the early-return coverage rationale (solve_core and solutions_agree are NOT
/// invoked on the missing/non-numeric path).
fn assert_verify_uniqueness_aggregated_warn(
    problem: &ResolutionProblem,
    solved_values: &std::collections::HashMap<reify_core::ValueCellId, reify_ir::Value>,
    expected_warn_substrings: &[&str],
) -> Determinedness {
    use reify_test_support::warn_capturing_subscriber;

    use super::verify_uniqueness;

    let (subscriber, capture) = warn_capturing_subscriber();
    let verdict = tracing::subscriber::with_default(subscriber, || {
        verify_uniqueness(problem, &domain_table_of(problem), solved_values, None, None)
    });

    let msgs = capture.messages();
    let vu_warn_count = msgs
        .iter()
        .filter(|m| m.contains("midpoint as comparison anchor"))
        .count();
    assert_eq!(
        vu_warn_count, 1,
        "expected exactly 1 verify_uniqueness WARN containing 'midpoint as comparison \
         anchor'; got {vu_warn_count}; messages: {msgs:?}"
    );

    let all_msgs = msgs.join("\n");
    for substring in expected_warn_substrings {
        assert!(
            all_msgs.contains(substring),
            "expected WARN messages to contain {substring:?}; messages: {msgs:?}"
        );
    }

    // Pin the rendered count placeholder ({} via missing.len()) so a future cleanup
    // cannot silently drop it from the format-string body without test failure.
    let expected_count_fragment = format!("{} solved value(s)", expected_warn_substrings.len());
    assert!(
        all_msgs.contains(&expected_count_fragment),
        "expected WARN messages to contain rendered count {expected_count_fragment:?} \
         (via the {{}} placeholder in the format-string body); messages: {msgs:?}"
    );

    verdict
}

// ---- end verify_uniqueness test helpers ----

// ---- verify_uniqueness integration test ----
// None-branch data logic is tested in isolation by the build_perturbation_anchors
// unit tests below. This single end-to-end test verifies that warn emission actually
// fires through verify_uniqueness when params are missing.

#[test]
fn verify_uniqueness_aggregates_warn_for_multiple_missing_params() {
    use std::collections::HashMap;

    use reify_core::{Type, ValueCellId};
    use reify_ir::AutoParam;

    let param_x = ValueCellId::new("Part", "x");
    let param_y = ValueCellId::new("Part", "y");
    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![
            AutoParam {
                id: param_x.clone(),
                param_type: Type::length(),
                free: false,
            },
            AutoParam {
                id: param_y.clone(),
                param_type: Type::length(),
                free: false,
            },
        ],
        constraints: vec![],
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    };

    // Empty solved_values: both params are missing → both hit the None branch
    let solved_values: HashMap<ValueCellId, reify_ir::Value> = HashMap::new();

    let verdict = assert_verify_uniqueness_aggregated_warn(
        &problem,
        &solved_values,
        &["Part.x", "Part.y"],
    );
    assert!(
        matches!(verdict, Determinedness::NotDetermined),
        "expected NotDetermined (the evidence-free verdict) when both params are \
         missing; got {verdict:?}"
    );
}

/// Proves that `verify_uniqueness` takes the early-return path when a param
/// is missing from `solved_values` — i.e. it does NOT call `solve_core`.
///
/// Observable contract:
/// - returns false (no change)
/// - exactly 1 WARN event (the aggregated missing-param warn)
/// - exactly 0 DEBUG events from `reify_constraints` target
///
/// The DEBUG-count assertion is the key TDD signal: if the early-return is
/// absent, at least the `"verifying uniqueness via perturbation"` debug event
/// (emitted inside `verify_uniqueness` itself) fires (DEBUG ≥ 1), plus
/// additional debug events from inside `solve_core`'s no-constraint /
/// no-objective early-return path (DEBUG ≥ 2).  Zero DEBUG events proves
/// both were skipped.
#[test]
fn verify_uniqueness_skips_solve_core_when_param_missing() {
    use std::collections::HashMap;
    use std::sync::atomic::Ordering;

    use reify_core::{Type, ValueCellId};
    use reify_ir::AutoParam;
    use reify_test_support::CountingSubscriberBuilder;

    use super::verify_uniqueness;

    let param_id = ValueCellId::new("Part", "x");
    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![AutoParam {
            id: param_id.clone(),
            param_type: Type::length(),
            free: false,
        }],
        constraints: vec![],
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    };

    // Empty solved_values: param is missing → early-return path should fire
    let solved_values: HashMap<ValueCellId, reify_ir::Value> = HashMap::new();

    let (subscriber, counters) = CountingSubscriberBuilder::new()
        .count_level(tracing::Level::WARN)
        .count_level(tracing::Level::DEBUG)
        .target_prefix("reify_constraints")
        .build();

    let warn_count = std::sync::Arc::clone(&counters[&tracing::Level::WARN]);
    let debug_count = std::sync::Arc::clone(&counters[&tracing::Level::DEBUG]);

    let verdict = tracing::subscriber::with_default(subscriber, || {
        verify_uniqueness(&problem, &domain_table_of(&problem), &solved_values, None, None)
    });

    assert!(
        matches!(verdict, Determinedness::NotDetermined),
        "verify_uniqueness must return NotDetermined when param is missing from \
         solved_values; got {verdict:?}"
    );

    let warn_n = warn_count.load(Ordering::Acquire);
    assert_eq!(
        warn_n, 1,
        "expected exactly 1 WARN (the aggregated missing-param early-return warn); \
         got {warn_n}"
    );

    let debug_n = debug_count.load(Ordering::Acquire);
    assert_eq!(
        debug_n, 0,
        "expected 0 DEBUG events (early-return skips both the \
         'verifying uniqueness via perturbation' debug and all solve_core debug events); \
         got {debug_n}"
    );
}

/// Proves that `verify_uniqueness` takes the early-return path when a param
/// value is non-numeric (e.g. `Value::Undef`) — i.e. it does NOT call `solve_core`.
///
/// Observable contract:
/// - returns false (no change)
/// - exactly 1 WARN event (the aggregated missing-or-non-numeric early-return warn)
/// - exactly 0 DEBUG events from `reify_constraints` target
///
/// The DEBUG-count assertion is the key TDD signal: if the early-return is
/// absent, at least the `"verifying uniqueness via perturbation"` debug event
/// fires (DEBUG ≥ 1), plus additional debug events from inside `solve_core`'s
/// no-constraint / no-objective early-return path (DEBUG ≥ 2).  Zero DEBUG
/// events proves both were skipped.
#[test]
fn verify_uniqueness_skips_solve_core_when_param_non_numeric() {
    use std::collections::HashMap;
    use std::sync::atomic::Ordering;

    use reify_core::{Type, ValueCellId};
    use reify_ir::{AutoParam, Value};
    use reify_test_support::CountingSubscriberBuilder;

    use super::verify_uniqueness;

    let param_id = ValueCellId::new("Part", "x");
    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![AutoParam {
            id: param_id.clone(),
            param_type: Type::length(),
            free: false,
        }],
        constraints: vec![],
        current_values: ValueMap::new(),
        objective: None,
        functions: vec![].into(),
    };

    // Value::Undef: as_f64() returns None → early-return path should fire
    let mut solved_values: HashMap<ValueCellId, Value> = HashMap::new();
    solved_values.insert(param_id.clone(), Value::Undef);

    let (subscriber, counters) = CountingSubscriberBuilder::new()
        .count_level(tracing::Level::WARN)
        .count_level(tracing::Level::DEBUG)
        .target_prefix("reify_constraints")
        .build();

    let warn_count = std::sync::Arc::clone(&counters[&tracing::Level::WARN]);
    let debug_count = std::sync::Arc::clone(&counters[&tracing::Level::DEBUG]);

    let verdict = tracing::subscriber::with_default(subscriber, || {
        verify_uniqueness(&problem, &domain_table_of(&problem), &solved_values, None, None)
    });

    assert!(
        matches!(verdict, Determinedness::NotDetermined),
        "verify_uniqueness must return NotDetermined when param value is \
         non-numeric; got {verdict:?}"
    );

    let warn_n = warn_count.load(Ordering::Acquire);
    assert_eq!(
        warn_n, 1,
        "expected exactly 1 WARN (the aggregated missing-or-non-numeric early-return warn); \
         got {warn_n}"
    );

    let debug_n = debug_count.load(Ordering::Acquire);
    assert_eq!(
        debug_n, 0,
        "expected 0 DEBUG events (early-return skips both the \
         'verifying uniqueness via perturbation' debug and all solve_core debug events); \
         got {debug_n}"
    );
}

// ---- build_perturbation_anchors unit tests ----

#[test]
fn build_perturbation_anchors_valid_f64() {
    use std::collections::HashMap;

    use super::build_perturbation_anchors;

    let (id, params) = test_param();
    let mut solved_values = HashMap::new();
    solved_values.insert(id, scalar(0.25));

    let (perturbed, missing) =
        build_perturbation_anchors(&params, &solved_values, &unit_box(&params));

    assert!(
        missing.is_empty(),
        "expected no missing params; got {:?}",
        missing
    );
    // Empty `missing` means verify_uniqueness will not emit a WARN for this input.
    // The explicit tracing-silence integration test was removed when end-to-end
    // tracing coverage was consolidated into unit tests; coverage of the no-warn
    // path is now implicit via this assertion (empty missing => no WARN emitted).
    assert_eq!(perturbed.len(), 1);
    // solution 0.25 < mid 0.5 → lo + 0.9*(hi-lo) = 0.0 + 0.9*1.0 = 0.9
    assert!(
        (perturbed[0] - 0.9).abs() < 1e-10,
        "expected perturbed[0] == 0.9, got {}",
        perturbed[0]
    );
}

#[test]
fn build_perturbation_anchors_missing_param() {
    use std::collections::HashMap;

    use super::build_perturbation_anchors;

    let (_id, params) = test_param();
    // Empty map: param is absent → None branch fires, mid is used as fallback
    let solved_values: HashMap<reify_core::ValueCellId, reify_ir::Value> = HashMap::new();

    let (perturbed, missing) =
        build_perturbation_anchors(&params, &solved_values, &unit_box(&params));

    assert_eq!(missing, vec!["Part.x"], "expected Part.x in missing list");
    assert_eq!(perturbed.len(), 1);
    // fallback is mid = 0.5, which is NOT < mid → upper-half branch: lo + 0.1*(hi-lo) = 0.1
    assert!(
        (perturbed[0] - 0.1).abs() < 1e-10,
        "expected perturbed[0] == 0.1 (midpoint fallback goes to lower side), got {}",
        perturbed[0]
    );
}

#[test]
fn build_perturbation_anchors_non_numeric_undef() {
    use std::collections::HashMap;

    use super::build_perturbation_anchors;

    let (id, params) = test_param();
    let mut solved_values: HashMap<reify_core::ValueCellId, reify_ir::Value> = HashMap::new();
    // Value::Undef: as_f64() returns None → same None-branch as missing
    solved_values.insert(id, reify_ir::Value::Undef);

    let (perturbed, missing) =
        build_perturbation_anchors(&params, &solved_values, &unit_box(&params));

    assert_eq!(
        missing,
        vec!["Part.x"],
        "Value::Undef should appear in missing list"
    );
    assert_eq!(perturbed.len(), 1);
    // fallback mid = 0.5 (not < 0.5) → lo + 0.1*(hi-lo) = 0.1
    assert!(
        (perturbed[0] - 0.1).abs() < 1e-10,
        "expected perturbed[0] == 0.1 for Undef fallback, got {}",
        perturbed[0]
    );
}

#[test]
fn build_perturbation_anchors_multiple_missing() {
    use std::collections::HashMap;

    use super::build_perturbation_anchors;
    use reify_core::{Type, ValueCellId};
    use reify_ir::AutoParam;

    let param_x = ValueCellId::new("Part", "x");
    let param_y = ValueCellId::new("Part", "y");
    let params = vec![
        AutoParam {
            id: param_x,
            param_type: Type::length(),
            free: false,
        },
        AutoParam {
            id: param_y,
            param_type: Type::length(),
            free: false,
        },
    ];
    // Both params absent → both hit the None branch
    let solved_values: HashMap<reify_core::ValueCellId, reify_ir::Value> = HashMap::new();

    let (perturbed, missing) =
        build_perturbation_anchors(&params, &solved_values, &unit_box(&params));

    assert_eq!(
        missing.len(),
        2,
        "both params should be missing; got {:?}",
        missing
    );
    assert!(
        missing.contains(&"Part.x".to_string()),
        "Part.x should be missing"
    );
    assert!(
        missing.contains(&"Part.y".to_string()),
        "Part.y should be missing"
    );
    assert_eq!(perturbed.len(), 2);
    // Both fall back to mid = 0.5 → lo + 0.1*(hi-lo) = 0.1 each
    assert!(
        (perturbed[0] - 0.1).abs() < 1e-10,
        "expected perturbed[0] == 0.1, got {}",
        perturbed[0]
    );
    assert!(
        (perturbed[1] - 0.1).abs() < 1e-10,
        "expected perturbed[1] == 0.1, got {}",
        perturbed[1]
    );
}

#[test]
fn build_perturbation_anchors_upper_half_solution() {
    use std::collections::HashMap;

    use super::build_perturbation_anchors;

    let (id, params) = test_param();
    let mut solved_values = HashMap::new();
    // 0.75 >= mid 0.5 → upper half → lo + 0.1*(hi-lo) = 0.1 (perturbation to lower side)
    solved_values.insert(id, scalar(0.75));

    let (perturbed, missing) =
        build_perturbation_anchors(&params, &solved_values, &unit_box(&params));

    assert!(
        missing.is_empty(),
        "expected no missing params; got {:?}",
        missing
    );
    assert_eq!(perturbed.len(), 1);
    assert!(
        (perturbed[0] - 0.1).abs() < 1e-10,
        "expected perturbed[0] == 0.1 (upper-half solution → lower-end perturbation), got {}",
        perturbed[0]
    );
}

/// Task #5618 step-7: the reflection box is supplied BY THE CALLER, so the
/// uniqueness re-solve anchors inside the constraint-derived box.
///
/// `verify_uniqueness` reflects to `lo + 0.9·(hi − lo)` of the param's box.  On a
/// dimensionless auto that box is, by default, `(-1e6, 1e6)`, so the anchor is ~8×10⁵ — nowhere near a `q ∈ [1, 100]`
/// bracket, and the re-solve has no chance of reconverging on the same answer.
/// Passing the derived seed box `[1, 100]` puts the anchor at 90.1 instead.
#[test]
fn build_perturbation_anchors_uses_caller_supplied_box() {
    use std::collections::HashMap;

    use super::build_perturbation_anchors;

    let q = reify_core::ValueCellId::new("Derive", "q");
    let params = vec![real_auto_param(q.clone())];
    let mut solved_values = HashMap::new();
    solved_values.insert(
        q,
        reify_ir::Value::Scalar {
            si_value: 1.02,
            dimension: reify_core::DimensionVector::DIMENSIONLESS,
        },
    );

    // The CALLER's box, not the dimensionless default (-1e6, 1e6).
    let bounds = vec![(1.0, 100.0)];
    let (perturbed, missing) = build_perturbation_anchors(&params, &solved_values, &bounds);

    assert!(
        missing.is_empty(),
        "expected no missing params; got {missing:?}"
    );
    assert_eq!(perturbed.len(), 1);
    // 1.02 < mid 50.5 → lower half → reflect high: 1.0 + 0.9*99.0 = 90.1.
    assert!(
        (perturbed[0] - 90.1).abs() < 1e-9,
        "expected the anchor at 90.1 (inside the supplied box [1, 100]); a value near \
         8e5 means the reflection is still reading the dimensionless default box. got {}",
        perturbed[0]
    );
}

// ---- solutions_agree tests ----

#[test]
fn solutions_agree_matching_values_returns_true() {
    use std::collections::HashMap;

    use super::solutions_agree;
    use reify_core::ValueCellId;

    let (param_id, params) = test_param();

    let mut solved: HashMap<ValueCellId, _> = HashMap::new();
    solved.insert(param_id.clone(), scalar(0.5));

    let mut perturbed: HashMap<ValueCellId, _> = HashMap::new();
    perturbed.insert(param_id.clone(), scalar(0.5000001)); // within tolerance

    assert!(
        solutions_agree(&params, &solved, &perturbed),
        "nearly-identical values should be considered agreeing"
    );
}

#[test]
fn solutions_agree_different_values_returns_false() {
    use std::collections::HashMap;

    use super::solutions_agree;
    use reify_core::ValueCellId;

    let (param_id, params) = test_param();

    let mut solved: HashMap<ValueCellId, _> = HashMap::new();
    solved.insert(param_id.clone(), scalar(0.1));

    let mut perturbed: HashMap<ValueCellId, _> = HashMap::new();
    perturbed.insert(param_id.clone(), scalar(0.9));

    assert!(
        !solutions_agree(&params, &solved, &perturbed),
        "significantly different values should not agree"
    );
}

// ---- solutions_agree: None/non-numeric handling tests ----
//
// These tests originally exercised a bug where `unwrap_or(0.0)` silently
// substituted 0.0 for missing or non-numeric values. When both sides were
// None, diff was 0.0 and the function incorrectly returned true (agreed).
// After the fix landed, these tests now guard against regression — they
// must continue to return false.

#[test]
fn solutions_agree_both_params_missing_returns_false() {
    use std::collections::HashMap;

    use super::solutions_agree;
    use reify_core::ValueCellId;
    use reify_ir::Value;

    let (_param_id, params) = test_param();

    // Both maps are empty — neither contains the param
    let solved: HashMap<ValueCellId, Value> = HashMap::new();
    let perturbed: HashMap<ValueCellId, Value> = HashMap::new();

    assert!(
        !solutions_agree(&params, &solved, &perturbed),
        "both params missing should be non-agreeing (cannot verify uniqueness)"
    );
}

#[test]
fn solutions_agree_original_param_is_undef_returns_false() {
    use std::collections::HashMap;

    use super::solutions_agree;
    use reify_core::ValueCellId;
    use reify_ir::Value;

    let (param_id, params) = test_param();

    // Original solution has Undef for the param.
    // Perturbed has a value very close to zero — the bug: unwrap_or(0.0) on the Undef
    // produces s1=0.0, and s2≈0.0, so diff≈0 and the function incorrectly returns true.
    let mut solved: HashMap<ValueCellId, Value> = HashMap::new();
    solved.insert(param_id.clone(), Value::Undef);

    let mut perturbed: HashMap<ValueCellId, _> = HashMap::new();
    perturbed.insert(param_id.clone(), scalar(1e-15)); // near zero — exposes the unwrap_or(0.0) bug

    assert!(
        !solutions_agree(&params, &solved, &perturbed),
        "Undef in original solution should be non-agreeing"
    );
}

#[test]
fn solutions_agree_perturbed_param_is_bool_returns_false() {
    use std::collections::HashMap;

    use super::solutions_agree;
    use reify_core::ValueCellId;
    use reify_ir::Value;

    let (param_id, params) = test_param();

    // Original has a value near zero; perturbed has Bool(true) (non-numeric).
    // The bug: unwrap_or(0.0) on Bool(true) → 0.0, and original ≈ 0.0,
    // so diff ≈ 0.0 and the function incorrectly returns true.
    let mut solved: HashMap<ValueCellId, _> = HashMap::new();
    solved.insert(param_id.clone(), scalar(1e-15)); // near zero — exposes the unwrap_or(0.0) bug

    // Perturbed solution has a Bool (non-numeric) for the param
    let mut perturbed: HashMap<ValueCellId, Value> = HashMap::new();
    perturbed.insert(param_id.clone(), Value::Bool(true));

    assert!(
        !solutions_agree(&params, &solved, &perturbed),
        "Bool in perturbed solution should be non-agreeing"
    );
}

#[test]
fn solutions_agree_original_missing_perturbed_near_zero_returns_false() {
    use std::collections::HashMap;

    use super::solutions_agree;
    use reify_core::ValueCellId;
    use reify_ir::Value;

    let (param_id, params) = test_param();

    // Original map doesn't contain the param at all
    let solved: HashMap<ValueCellId, Value> = HashMap::new();

    // Perturbed has a value very close to zero (so the old unwrap_or(0.0) bug
    // would produce diff ≈ 0 and incorrectly report agreement)
    let mut perturbed: HashMap<ValueCellId, _> = HashMap::new();
    perturbed.insert(param_id.clone(), scalar(1e-15));

    assert!(
        !solutions_agree(&params, &solved, &perturbed),
        "missing original param should be non-agreeing even when perturbed is near zero"
    );
}

// ---- end solutions_agree None/non-numeric tests ----

// ---- solutions_agree: edge case tests ----

#[test]
fn solutions_agree_nan_value_returns_false() {
    use std::collections::HashMap;

    use super::solutions_agree;
    use reify_core::ValueCellId;

    let (param_id, params) = test_param();

    let mut solved: HashMap<ValueCellId, _> = HashMap::new();
    solved.insert(param_id.clone(), scalar(0.5));

    // Perturbed has NaN — as_f64() returns Some(NaN), which slips through
    // the None guard; NaN comparisons in the tolerance check are always
    // false, so the function incorrectly returns true without this fix.
    let mut perturbed: HashMap<ValueCellId, _> = HashMap::new();
    perturbed.insert(param_id.clone(), scalar(f64::NAN));

    assert!(
        !solutions_agree(&params, &solved, &perturbed),
        "NaN in perturbed solution should be non-agreeing"
    );
}

#[test]
fn solutions_agree_infinity_value_returns_false() {
    use std::collections::HashMap;

    use super::solutions_agree;
    use reify_core::ValueCellId;

    let (param_id, params) = test_param();

    let mut solved: HashMap<ValueCellId, _> = HashMap::new();
    solved.insert(param_id.clone(), scalar(0.5));

    // Perturbed has Infinity — as_f64() returns Some(Inf), which would
    // slip past a None guard; the is_finite() guard rejects it.
    let mut perturbed: HashMap<ValueCellId, _> = HashMap::new();
    perturbed.insert(param_id.clone(), scalar(f64::INFINITY));

    assert!(
        !solutions_agree(&params, &solved, &perturbed),
        "Infinity in perturbed solution should be non-agreeing"
    );
}

#[test]
fn solutions_agree_multi_param_second_diverges_returns_false() {
    use std::collections::HashMap;

    use super::solutions_agree;
    use reify_core::{Type, ValueCellId};
    use reify_ir::AutoParam;

    // Two params: 'x' agrees within tolerance, 'y' diverges sharply.
    // This verifies the for-loop iterates ALL params and does not
    // short-circuit on the first match.
    // The multi-param vec is constructed inline (no helper) — test_param()
    // returns only the canonical single-param shape.
    let param_x = ValueCellId::new("Part", "x");
    let param_y = ValueCellId::new("Part", "y");
    let params = vec![
        AutoParam {
            id: param_x.clone(),
            param_type: Type::length(),
            free: false,
        },
        AutoParam {
            id: param_y.clone(),
            param_type: Type::length(),
            free: false,
        },
    ];

    // First param ('x') agrees: 0.5 vs 0.5000001 — well within tolerance.
    // Second param ('y') diverges: 0.1 vs 0.9 — should trigger return false.
    let mut solved: HashMap<ValueCellId, _> = HashMap::new();
    solved.insert(param_x.clone(), scalar(0.5));
    solved.insert(param_y.clone(), scalar(0.1));

    let mut perturbed: HashMap<ValueCellId, _> = HashMap::new();
    perturbed.insert(param_x.clone(), scalar(0.5000001));
    perturbed.insert(param_y.clone(), scalar(0.9));

    assert!(
        !solutions_agree(&params, &solved, &perturbed),
        "second param divergence should make solutions_agree return false"
    );
}

// ---- classify_uniqueness tests (task #5711) ----
//
// classify_uniqueness is the pure verdict classifier behind PRD
// docs/reify-implementation-architecture.md §11.6's two disjunctive
// well-determinedness tests: parameter comparison answers "uniquely
// determined by constraints", objective-score comparison answers
// "uniquely optimal under the applicable objective". The
// `objective_scores` closure, when invoked, returns `(incumbent,
// perturbed)` on the pure-minimiser scale where LOWER is better,
// matching `eval_objective_set`'s convention.

#[test]
fn classify_uniqueness_params_agree_with_score_returns_unique() {
    use std::collections::HashMap;

    use super::{UniquenessVerdict, classify_uniqueness};
    use reify_core::ValueCellId;

    let (param_id, params) = test_param();

    let mut solved: HashMap<ValueCellId, _> = HashMap::new();
    solved.insert(param_id.clone(), scalar(0.5));
    let mut perturbed: HashMap<ValueCellId, _> = HashMap::new();
    perturbed.insert(param_id.clone(), scalar(0.5000001)); // within tolerance

    // The objective_scores closure must not even be INVOKED once the
    // params already agree — there's nothing to suppress, and the
    // laziness contract (classify_uniqueness's doc, review suggestion 7)
    // is structural, not just documented: panic if it's called.
    let verdict = classify_uniqueness(&params, &solved, &perturbed, || {
        panic!("objective_scores must not be consulted when params already agree")
    });
    assert_eq!(
        verdict,
        UniquenessVerdict::Unique,
        "params agreeing within tolerance must be Unique regardless of objective_scores"
    );
}

#[test]
fn classify_uniqueness_params_agree_without_score_returns_unique() {
    use std::collections::HashMap;

    use super::{UniquenessVerdict, classify_uniqueness};
    use reify_core::ValueCellId;

    let (param_id, params) = test_param();

    let mut solved: HashMap<ValueCellId, _> = HashMap::new();
    solved.insert(param_id.clone(), scalar(0.5));
    let mut perturbed: HashMap<ValueCellId, _> = HashMap::new();
    perturbed.insert(param_id.clone(), scalar(0.5000001));

    let verdict = classify_uniqueness(&params, &solved, &perturbed, || None);
    assert_eq!(
        verdict,
        UniquenessVerdict::Unique,
        "params agreeing within tolerance must be Unique even with no objective score"
    );
}

#[test]
fn classify_uniqueness_params_differ_no_objective_returns_non_unique() {
    use std::collections::HashMap;

    use super::{UniquenessVerdict, classify_uniqueness};
    use reify_core::ValueCellId;

    let (param_id, params) = test_param();

    let mut solved: HashMap<ValueCellId, _> = HashMap::new();
    solved.insert(param_id.clone(), scalar(0.1));
    let mut perturbed: HashMap<ValueCellId, _> = HashMap::new();
    perturbed.insert(param_id.clone(), scalar(0.9));

    // No effective objective at all (no explicit, no synthesisable) — the
    // ONLY applicable §11.6 test is "uniquely determined by constraints",
    // and the params differ, so NonUnique.
    let verdict = classify_uniqueness(&params, &solved, &perturbed, || None);
    assert_eq!(verdict, UniquenessVerdict::NonUnique);
}

#[test]
fn classify_uniqueness_params_differ_scores_tie_returns_non_unique() {
    use std::collections::HashMap;

    use super::{UniquenessVerdict, classify_uniqueness};
    use reify_core::ValueCellId;

    let (param_id, params) = test_param();

    let mut solved: HashMap<ValueCellId, _> = HashMap::new();
    solved.insert(param_id.clone(), scalar(0.1));
    let mut perturbed: HashMap<ValueCellId, _> = HashMap::new();
    perturbed.insert(param_id.clone(), scalar(0.9));

    // Params differ, but the objective ties (flat region) — genuinely
    // NOT uniquely optimal, so NonUnique (the flat-objective /
    // defined_objective_at_fallback_returns_solved mechanism).
    let verdict = classify_uniqueness(&params, &solved, &perturbed, || Some((5.0, 5.0)));
    assert_eq!(verdict, UniquenessVerdict::NonUnique);
}

#[test]
fn classify_uniqueness_params_differ_perturbed_strictly_lower_returns_incumbent_suboptimal()
 {
    use std::collections::HashMap;

    use super::{UniquenessVerdict, classify_uniqueness};
    use reify_core::ValueCellId;

    let (param_id, params) = test_param();

    let mut solved: HashMap<ValueCellId, _> = HashMap::new();
    solved.insert(param_id.clone(), scalar(0.1));
    let mut perturbed: HashMap<ValueCellId, _> = HashMap::new();
    perturbed.insert(param_id.clone(), scalar(0.9));

    // Perturbed strictly BETTER (lower, pure-minimiser scale) beyond
    // tolerance: the incumbent was not the argmin, so this is a
    // suboptimality finding, not a non-uniqueness one — suppress.
    let verdict = classify_uniqueness(&params, &solved, &perturbed, || Some((10.0, 5.0)));
    // Asserts the carried evidence too (review suggestion 8), not just
    // the variant discriminant.
    assert_eq!(
        verdict,
        UniquenessVerdict::IncumbentSuboptimal {
            incumbent: 10.0,
            perturbed: 5.0
        }
    );
}

#[test]
fn classify_uniqueness_params_differ_perturbed_strictly_higher_returns_non_unique() {
    use std::collections::HashMap;

    use super::{UniquenessVerdict, classify_uniqueness};
    use reify_core::ValueCellId;

    let (param_id, params) = test_param();

    let mut solved: HashMap<ValueCellId, _> = HashMap::new();
    solved.insert(param_id.clone(), scalar(0.1));
    let mut perturbed: HashMap<ValueCellId, _> = HashMap::new();
    perturbed.insert(param_id.clone(), scalar(0.9));

    // Perturbed strictly WORSE beyond tolerance: logically inconclusive
    // (the re-solve may have simply stalled at a worse point), but
    // DELIBERATELY kept at today's NonUnique verdict — see
    // classify_uniqueness's doc comment for why. Pinned here so a later
    // reader cannot mistake this for an oversight.
    let verdict = classify_uniqueness(&params, &solved, &perturbed, || Some((5.0, 10.0)));
    assert_eq!(verdict, UniquenessVerdict::NonUnique);
}

#[test]
fn classify_uniqueness_large_magnitude_tie_uses_relative_tolerance() {
    use std::collections::HashMap;

    use super::{UniquenessVerdict, classify_uniqueness};
    use reify_core::ValueCellId;

    let (param_id, params) = test_param();

    let mut solved: HashMap<ValueCellId, _> = HashMap::new();
    solved.insert(param_id.clone(), scalar(0.1));
    let mut perturbed: HashMap<ValueCellId, _> = HashMap::new();
    perturbed.insert(param_id.clone(), scalar(0.9));

    // 1e8-scale pair at the `defined_objective_at_fallback_returns_solved`
    // magnitude: incumbent 1e8, perturbed 1e8 - 50.0. An ABSOLUTE-only
    // tolerance (UNIQUENESS_ABS_TOL = 1e-10) would see a diff of 50 as
    // "different" and misclassify this as IncumbentSuboptimal (perturbed
    // is numerically lower). The RELATIVE arm (UNIQUENESS_REL_TOL * scale
    // = 1e-6 * 1e8 = 100) correctly treats a 50-unit difference at this
    // magnitude as a tie, so the verdict must be NonUnique.
    let verdict =
        classify_uniqueness(&params, &solved, &perturbed, || Some((1e8, 1e8 - 50.0)));
    assert_eq!(
        verdict,
        UniquenessVerdict::NonUnique,
        "a 50-unit diff at 1e8 scale is within the RELATIVE tolerance arm and must tie"
    );
}

#[test]
fn classify_uniqueness_params_missing_returns_non_unique() {
    use std::collections::HashMap;

    use super::{UniquenessVerdict, classify_uniqueness};
    use reify_core::ValueCellId;
    use reify_ir::Value;

    let (_param_id, params) = test_param();

    // Both maps empty — the param is missing from both. solutions_agree
    // already treats this as "loud, not silent" (returns false rather
    // than defaulting to 0.0); classify_uniqueness must preserve that —
    // a missing/non-numeric value is never grounds to report Unique.
    let solved: HashMap<ValueCellId, Value> = HashMap::new();
    let perturbed: HashMap<ValueCellId, Value> = HashMap::new();

    let verdict = classify_uniqueness(&params, &solved, &perturbed, || None);
    assert_eq!(verdict, UniquenessVerdict::NonUnique);
}

// ---- end classify_uniqueness tests ----

/// Pins the suppression rule (task #5711) — a genuinely SUBOPTIMAL
/// incumbent must never be reported as non-unique — and, as a corollary,
/// the open-interval / infimum-not-attained ruling: `x > 5mm AND x < 6mm`
/// is an OPEN interval under `minimize(x)`, so the infimum (5mm) is never
/// attained, there is no argmin, and "uniquely optimal" (\u{a7}11.6) is
/// vacuous rather than false. `verify_uniqueness` must ABSTAIN (report
/// "cannot prove non-unique") rather than manufacture a
/// `ConstraintNonUnique` for a problem that simply has no optimum — and
/// the `IncumbentSuboptimal` branch is what makes it abstain, for free,
/// with no special-casing of open intervals.
///
/// MUST be a unit test, not an integration test: the distinction is
/// invisible through the public `SolveResult` — this fixture already
/// reports `Solved` (i.e. `verify_uniqueness` already returns `true`)
/// BOTH before and after step-5, via two entirely different mechanisms.
/// Precedent for reaching into the private fn directly:
/// `verify_uniqueness_skips_solve_core_when_param_missing`.
///
/// Rebuilds the
/// `warm_start_falls_back_to_initial_when_optimizer_drifts_infeasible`
/// shape (`solver_integration.rs`) locally: `Part.x`,
/// `Type::length()`, `free: false`;
/// `x > 5mm AND x < 6mm`; `minimize(x)`; `current_values: {x: 5.5mm}`.
/// `solved = {x: 0.0055}` is that fixture's real, measured `Solved`
/// result (the drift fallback returning the exact seed) — taken as a
/// given incumbent here rather than re-derived, since the mechanism
/// under test is `verify_uniqueness`'s re-solve, not the main solve.
///
/// RED today (MEASURED, task #5711 pre-step-5 — not guessed): calling
/// `super::verify_uniqueness` on this exact problem/incumbent under a
/// WARN-capturing subscriber shows it reaches its `true` verdict via the
/// inert `_ =>` arm — the anchor from the fixture's then-explicit
/// `(0, 100mm)` box (`0.09`, i.e. 90mm)
/// is so far outside the 1mm bracket that `solve_core`'s re-solve from
/// there lands at `Infeasible` (measured max residual `5.00e-7` — just
/// outside `FEASIBILITY_THRESHOLD`), so ZERO WARN events fire;
/// `verify_uniqueness` only ever emits a DEBUG event on this path
/// ("perturbed solve did not converge; assuming unique"). This is the
/// part that makes the test RED: `capture.count()` is `0` today.
///
/// AFTER step-5 wires the derived box, the SAME incumbent instead
/// re-solves via a FEASIBLE anchor (MEASURED: derived box `(0.005,
/// 0.006)`, anchor `0.0051`, re-solve lands `Solved` at exactly `0.0051`
/// — strictly below the incumbent's `0.0055` under `minimize(x)`),
/// `classify_uniqueness` returns `IncumbentSuboptimal`, and step-5 wires
/// `verify_uniqueness` to emit exactly one WARN naming the suppression —
/// so `capture.count() == 1` afterward. The (b) block below independently
/// re-derives that same anchor/re-solve/verdict chain from the raw
/// building blocks (`build_perturbation_anchors`, `solve_core`,
/// `classify_uniqueness`), pinning the MECHANISM itself, not just its
/// observable side effect.
#[test]
fn incumbent_suboptimal_is_suppressed_not_reported_non_unique() {
    use reify_core::{DimensionVector, Type, ValueCellId};
    use reify_ir::{
        AutoParam, ObjectiveSense, ObjectiveSet, ResolutionProblem, SolveResult, Value,
        ValueMap,
    };
    use reify_test_support::{cnid, gt, literal, lt, mm, value_ref, vcid, warn_capturing_subscriber};

    use super::{
        UniquenessVerdict, build_perturbation_anchors, classify_uniqueness, verify_uniqueness,
    };
    use crate::solver::core::{SolveRegime, solve_core};
    use crate::solver::cost::eval_objective_set;
    use crate::trial::build_scoring_values;

    let x_id = vcid("Part", "x");
    let x_ref = value_ref("Part", "x");
    let gt_expr = gt(x_ref.clone(), literal(mm(5.0)));
    let lt_expr = lt(x_ref.clone(), literal(mm(6.0)));
    let objective = ObjectiveSet::single(ObjectiveSense::Minimize, x_ref);

    let mut current_values = ValueMap::new();
    current_values.insert(x_id.clone(), mm(5.5));

    let problem = ResolutionProblem {
        dependent_cells: Vec::new(),
        auto_params: vec![AutoParam {
            id: x_id.clone(),
            param_type: Type::length(),
            free: false,
        }],
        constraints: vec![(cnid("Part", 0), gt_expr), (cnid("Part", 1), lt_expr)],
        current_values,
        objective: Some(objective),
        functions: vec![].into(),
    };

    // This fixture's real measured Solved result (the drift fallback
    // returning the exact seed) — see
    // `warm_start_falls_back_to_initial_when_optimizer_drifts_infeasible` in
    // `solver_integration.rs`.
    let mut solved: std::collections::HashMap<ValueCellId, Value> =
        std::collections::HashMap::new();
    solved.insert(
        x_id.clone(),
        Value::Scalar {
            si_value: 0.0055,
            dimension: DimensionVector::LENGTH,
        },
    );

    // ---- (a)+(c): the REAL verify_uniqueness call, under a
    // WARN-capturing subscriber. (a) the verdict is `true` both before
    // and after step-5 — NOT what distinguishes this test (the public
    // SolveResult reads Solved either way). (c) the WARN count IS what
    // distinguishes it: 0 today (inert `_ =>` arm, DEBUG-only), 1 after
    // step-5 (explicit IncumbentSuboptimal suppression warning).
    let (subscriber, capture) = warn_capturing_subscriber();
    let table = domain_table_of(&problem);
    let verdict = tracing::subscriber::with_default(subscriber, || {
        verify_uniqueness(&problem, &table, &solved, None, None)
    });
    assert!(
        matches!(verdict, Determinedness::Determined),
        "verify_uniqueness must report Determined for this incumbent both before and \
         after step-5 (the public verdict is unchanged — only the INTERNAL mechanism \
         differs); got {verdict:?}"
    );
    capture.assert_count_and_any_message_contains(1, "IncumbentSuboptimal");

    // ---- (b): pin the mechanism directly — recompute the #5618
    // constraint-derived box and this fixture's perturbation anchor, and
    // confirm the ACTUAL re-solve from that anchor is what step-5's
    // wired classifier will see as `IncumbentSuboptimal`.
    let derived_box = table.seed_boxes();
    let (anchor, missing) =
        build_perturbation_anchors(&problem.auto_params, &solved, &derived_box);
    assert!(missing.is_empty(), "x must not be missing from `solved`");
    assert!(
        anchor[0] > 0.005 && anchor[0] < 0.006,
        "the derived-box anchor must land INSIDE the (5mm, 6mm) bracket, proving the \
         mechanism is available once step-5 wires it in; got {anchor:?}"
    );

    let (perturbed_result, _meta) = solve_core(
        &problem,
        &table,
        &anchor,
        SolveRegime::RobustnessFloor,
        None,
        None,
    );
    let SolveResult::Solved {
        values: perturbed_values,
        ..
    } = perturbed_result
    else {
        panic!(
            "re-solving from the derived-box anchor must converge (Solved); got {:?}",
            perturbed_result
        );
    };

    let incumbent_scoring = build_scoring_values(
        &problem.current_values,
        &solved,
        &problem.dependent_cells,
        &problem.functions,
        None,
    );
    let perturbed_scoring = build_scoring_values(
        &problem.current_values,
        &perturbed_values,
        &problem.dependent_cells,
        &problem.functions,
        None,
    );
    let obj = problem
        .objective
        .as_ref()
        .expect("objective is Some in this fixture");
    let incumbent_score = eval_objective_set(obj, &incumbent_scoring, &problem.functions, None)
        .expect("numeric");
    let perturbed_score = eval_objective_set(obj, &perturbed_scoring, &problem.functions, None)
        .expect("numeric");
    assert!(
        perturbed_score < incumbent_score,
        "the re-solve must find a STRICTLY better point under minimize(x) \
         ({perturbed_score} should be < {incumbent_score}) — this is the premise that \
         makes the incumbent suboptimal rather than the constraints underdetermined"
    );

    let verdict = classify_uniqueness(&problem.auto_params, &solved, &perturbed_values, || {
        Some((incumbent_score, perturbed_score))
    });
    assert_eq!(
        verdict,
        UniquenessVerdict::IncumbentSuboptimal {
            incumbent: incumbent_score,
            perturbed: perturbed_score,
        },
        "params differ and the perturbed point scores strictly better — this MUST \
         classify as IncumbentSuboptimal, not NonUnique: the incumbent is not the \
         argmin, so this is an optimality finding, not evidence the constraints are \
         underdetermined"
    );
}

// ---- best_found_reason unit tests ----

/// Deterministic unit test for best_found_reason (B1 sub-test).
/// Tests the iteration-limit-vs-converged reason mapping without forcing
/// the solver to hit MaxIters from a fixture.
#[test]
fn best_found_reason_iteration_limit_vs_converged() {
    use super::best_found_reason;
    use reify_ir::BestFoundReason;
    assert_eq!(
        best_found_reason(true),
        BestFoundReason::IterationLimit,
        "best_found_reason(true) must be BestFoundReason::IterationLimit"
    );
    assert_eq!(
        best_found_reason(false),
        BestFoundReason::ConvergedWithinBudget,
        "best_found_reason(false) must be BestFoundReason::ConvergedWithinBudget"
    );
}
