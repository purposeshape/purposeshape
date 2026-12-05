//! The Nelder-Mead core.

#[cfg(test)]
mod tests {
    use reify_core::{DimensionVector, Type, ValueCellId};
    use reify_ir::{
        BinOp, CompiledExpr, ObjectiveSense, ObjectiveSet, ResolutionProblem, SolveResult, Value,
        ValueMap,
    };

    use super::SolveRegime;
    use crate::test_support::{
        as_constraints, cmp_ref_lit, domain_table_of, real_auto_param, real_ref,
    };

    #[test]
    fn build_solved_values_builds_correct_hashmap() {
        use super::build_solved_values;
        use reify_core::{DimensionVector, Type, ValueCellId};
        use reify_ir::{AutoParam, Value};

        let length_id = ValueCellId::new("Part", "length");
        let angle_id = ValueCellId::new("Part", "angle");

        let params = vec![
            AutoParam {
                id: length_id.clone(),
                param_type: Type::length(),
                free: false,
            },
            AutoParam {
                id: angle_id.clone(),
                param_type: Type::angle(),
                free: false,
            },
        ];

        let x = [0.025, std::f64::consts::FRAC_PI_2]; // 25mm, ~90°

        let result = build_solved_values(&params, &x);

        assert_eq!(result.len(), 2, "should contain exactly 2 entries");

        // Check length entry
        match result.get(&length_id) {
            Some(Value::Scalar {
                si_value,
                dimension,
            }) => {
                assert!(
                    (si_value - 0.025).abs() < 1e-15,
                    "length si_value should be 0.025, got {}",
                    si_value
                );
                assert_eq!(
                    *dimension,
                    DimensionVector::LENGTH,
                    "length dimension should be LENGTH"
                );
            }
            other => panic!("expected Scalar for length, got {:?}", other),
        }

        // Check angle entry
        match result.get(&angle_id) {
            Some(Value::Scalar {
                si_value,
                dimension,
            }) => {
                assert!(
                    (si_value - std::f64::consts::FRAC_PI_2).abs() < 1e-15,
                    "angle si_value should be FRAC_PI_2, got {}",
                    si_value
                );
                assert_eq!(
                    *dimension,
                    DimensionVector::ANGLE,
                    "angle dimension should be ANGLE"
                );
            }
            other => panic!("expected Scalar for angle, got {:?}", other),
        }
    }

    #[test]
    fn build_solved_values_empty_params_returns_empty_map() {
        use super::build_solved_values;

        let result = build_solved_values(&[], &[]);
        assert!(result.is_empty(), "empty params should produce empty map");
    }

    #[test]
    fn build_solved_values_dimensionless_type() {
        use super::build_solved_values;
        use reify_core::{DimensionVector, Type, ValueCellId};
        use reify_ir::{AutoParam, Value};

        let id = ValueCellId::new("Part", "ratio");
        let params = vec![AutoParam {
            id: id.clone(),
            param_type: Type::dimensionless_scalar(),
            free: false,
        }];
        let x = [3.125];

        let result = build_solved_values(&params, &x);
        assert_eq!(result.len(), 1);

        match result.get(&id) {
            Some(Value::Scalar {
                si_value,
                dimension,
            }) => {
                assert!(
                    (si_value - 3.125).abs() < 1e-15,
                    "si_value should be 3.125, got {}",
                    si_value
                );
                assert_eq!(
                    *dimension,
                    DimensionVector::DIMENSIONLESS,
                    "Type::dimensionless_scalar() should map to DIMENSIONLESS"
                );
            }
            other => panic!("expected Scalar for ratio, got {:?}", other),
        }
    }

    #[test]
    #[should_panic(expected = "params and x must have the same length")]
    fn build_solved_values_panics_on_length_mismatch() {
        use super::build_solved_values;
        use reify_core::{Type, ValueCellId};
        use reify_ir::AutoParam;

        let params = vec![AutoParam {
            id: ValueCellId::new("Part", "length"),
            param_type: Type::length(),
            free: false,
        }];
        // x has 2 elements but params has 1 — should panic
        let x = [0.025, 0.050];

        let _ = build_solved_values(&params, &x);
    }

    /// `solve_core`'s regime axis on the #5618 headline problem: Money
    /// `minimize 1 USD × q` over `q ∈ [1, 100]`, seeded over the table a solve
    /// derives, as `solve_with_table` seeds it.
    ///
    /// - `RobustnessFloor` synthesises the floor, so the argmin is the floored
    ///   bound `1.02`. That is the solve
    ///   `bracketed_money_auto_resolves_at_floored_argmin`
    ///   (tests/robustness_floor.rs) validates on the same problem, at the same
    ///   1.02 and 1e-3.
    /// - `TradeoffBlend` synthesises none, so the argmin is the bare boundary
    ///   `1.0`: the λ=1 floor-free boundary result that
    ///   `gamma_anchor_lambdas_are_seed_invariant_without_explicit_bounds`
    ///   (tests/cost_robustness_tradeoff_blend.rs) pins.
    ///
    /// The two expectations are 0.02 apart, 20× the tolerance, so the test tells
    /// the regimes apart.
    #[test]
    fn the_robustness_floor_is_synthesised_only_under_its_own_regime() {
        let q = ValueCellId::new("Bracketed", "q");
        let money = Type::Scalar {
            dimension: DimensionVector::MONEY,
        };
        let one_usd = CompiledExpr::literal(
            Value::Scalar {
                si_value: 1.0,
                dimension: DimensionVector::MONEY,
            },
            money.clone(),
        );
        let problem = ResolutionProblem {
            auto_params: vec![real_auto_param(q.clone())],
            constraints: as_constraints(vec![
                cmp_ref_lit(BinOp::Ge, &q, 1.0),
                cmp_ref_lit(BinOp::Le, &q, 100.0),
            ]),
            current_values: ValueMap::new(),
            objective: Some(ObjectiveSet::single(
                ObjectiveSense::Minimize,
                CompiledExpr::binop(BinOp::Mul, one_usd, real_ref(&q), money),
            )),
            functions: vec![].into(),
            dependent_cells: Vec::new(),
        };
        let table = domain_table_of(&problem);
        let initial = super::extract_initial_point(&problem, &table);

        for (regime, want) in [
            (SolveRegime::RobustnessFloor, 1.02),
            (SolveRegime::TradeoffBlend, 1.0),
        ] {
            match super::solve_core(&problem, &table, &initial, regime, None).0 {
                SolveResult::Solved { values, .. } => {
                    let got = values[&q].as_f64().expect("q solves to a number");
                    assert!(
                        (got - want).abs() < 1e-3,
                        "under {regime:?}, expected q ≈ {want}, got q = {got}"
                    );
                }
                other => panic!("under {regime:?}, expected Solved, got {other:?}"),
            }
        }
    }
}
