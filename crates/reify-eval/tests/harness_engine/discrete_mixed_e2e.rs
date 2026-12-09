//! Task #5472 (PRD2 ζ): the user-observable leaf for the mixed outer loop. A
//! component holding a `Bool` auto beside a `Real` auto resolves by
//! enumerating the `Bool` and solving the `Real` per leaf: B9 on the PRD's
//! `discrete_mixed.ri`, B10 on its Money twin (the robustness floor composing
//! inside each leaf), B11 run to run.
//!
//! Registered from `harness_engine.rs` with an explicit `#[path]` — see the
//! anti-re-accretion rationale there. Both fixtures are read FROM DISK, as in
//! `discrete_default_on_e2e`. The ranking order and `BestFound` verdict are
//! asserted by reify-constraints' `mixed_solve` unit tests: `EvalResult`
//! carries no optimality status.

use reify_core::{DiagnosticCode, ValueCellId};
use reify_eval::EvalResult;
use reify_ir::Value;

use crate::underdetermined_support::{eval_through_production_registry, workspace_root};

/// Repo-relative path of the PRD2 B9 fixture.
const MIXED_FIXTURE_PATH: &str = "tests/prd-gate/fixtures/discrete_mixed.ri";

/// Repo-relative path of the PRD2 B10 fixture, `discrete_mixed.ri`'s Money twin.
const MONEY_FIXTURE_PATH: &str = "tests/prd-gate/fixtures/discrete_mixed_money.ri";

fn fixture_source(repo_relative: &str) -> String {
    let path = workspace_root().join(repo_relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "the PRD2 fixture must be readable at {} ({e}). It is read from disk \
             on purpose. Restore the path, or update the path const, keeping it a \
             full `tests/prd-gate/fixtures/<name>.ri` path so the verify planner \
             still derives the coupling — do not inline a copy.",
            path.display()
        )
    })
}

/// `<structure>.up`, required to be an exact `Value::Bool`.
fn resolved_up(result: &EvalResult, structure: &str) -> bool {
    let id = ValueCellId::new(structure, "up");
    match result.values.get(&id) {
        Some(Value::Bool(up)) => *up,
        other => panic!("{id:?} must resolve to an exact Bool; got {other:?}"),
    }
}

/// `<structure>.t`, required to have resolved to a finite number.
fn resolved_t(result: &EvalResult, structure: &str) -> f64 {
    let id = ValueCellId::new(structure, "t");
    let value = result.values.get(&id);
    value
        .and_then(Value::as_f64)
        .filter(|t| t.is_finite())
        .unwrap_or_else(|| panic!("{id:?} must resolve to a finite number; got {value:?}"))
}

/// B9. `t`'s exact value is not asserted: the inner continuous solve owns it.
#[test]
fn discrete_mixed_resolves_up_true_with_t_resolved() {
    let result =
        eval_through_production_registry(&fixture_source(MIXED_FIXTURE_PATH), "discrete_mixed");

    assert!(
        resolved_up(&result, "DCM4"),
        "minimising t prefers the up = true leaf, whose floor is lower"
    );
    let t = resolved_t(&result, "DCM4");
    assert!(
        (3.0..=10.0).contains(&t),
        "t must satisfy the up = true leaf's bounds [3, 10]; got {t}"
    );
}

/// B11 end to end (PRD2 D4): the engine adds no run-to-run variation to the
/// mixed loop.
#[test]
fn discrete_mixed_resolves_identically_across_evals() {
    let source = fixture_source(MIXED_FIXTURE_PATH);
    let [first, second] = [(); 2].map(|()| {
        let result = eval_through_production_registry(&source, "discrete_mixed");
        (
            resolved_up(&result, "DCM4"),
            resolved_t(&result, "DCM4").to_bits(),
        )
    });

    assert_eq!(first, second, "two evals must resolve bit-identically");
}

/// B10. The floor holds t off the up = true leaf's bound by its default 2%
/// relative margin, 3 × 1.02 = 3.06, as a standalone solve with up pinned
/// does; the engine reports the floor once for the structure.
#[test]
fn discrete_mixed_money_twin_composes_the_robustness_floor() {
    let result = eval_through_production_registry(
        &fixture_source(MONEY_FIXTURE_PATH),
        "discrete_mixed_money",
    );

    assert!(resolved_up(&result, "DCM4Money"));
    let t = resolved_t(&result, "DCM4Money");
    assert!(
        (t - 3.06).abs() <= 1e-6,
        "the robustness floor must compose inside the up = true leaf; got t = {t}"
    );
    let floor_applied: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::RobustnessFloorApplied))
        .collect();
    assert_eq!(
        floor_applied.len(),
        1,
        "exactly one RobustnessFloorApplied info; got {floor_applied:#?}"
    );
}
