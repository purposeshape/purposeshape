//! The robustness floor's synthesis.

#[cfg(test)]
mod tests {
    use reify_core::{ConstraintNodeId, DimensionVector, ValueCellId};
    use reify_ir::{BinOp, CompiledExpr, CompiledExprKind, Value, ValueMap};

    use super::{ABS_FLOOR_SI, REL_MARGIN};
    use crate::test_support::{as_constraints, cmp_ref_lit};

    /// The dimensionless auto every fixture here constrains.
    fn q() -> ValueCellId {
        ValueCellId::new("Derive", "q")
    }

    /// `{q: v}`, dimensionless.
    fn at_q(v: f64) -> ValueMap {
        let mut values = ValueMap::new();
        values.insert(
            q(),
            Value::Scalar {
                si_value: v,
                dimension: DimensionVector::DIMENSIONLESS,
            },
        );
        values
    }

    /// The floor rows `synthesise_floor_constraints` appends for `constraints`
    /// at `values`, after checking it left the originals unchanged and in order.
    fn floor_rows(
        constraints: &[(ConstraintNodeId, CompiledExpr)],
        values: &ValueMap,
    ) -> Vec<(ConstraintNodeId, CompiledExpr)> {
        let mut effective = constraints.to_vec();
        super::synthesise_floor_constraints(constraints, values, &[], &mut effective, None);
        let (originals, rows) = effective.split_at(constraints.len());
        for ((got_id, got), (want_id, want)) in originals.iter().zip(constraints) {
            assert_eq!(got_id, want_id, "an original row's id moved");
            assert_eq!(
                got.content_hash, want.content_hash,
                "an original row's expression changed"
            );
        }
        rows.to_vec()
    }

    /// A floor row's `(slack, margin)` operands.
    fn operands(row: &CompiledExpr) -> (&CompiledExpr, &CompiledExpr) {
        match &row.kind {
            CompiledExprKind::BinOp {
                op: BinOp::Ge,
                left,
                right,
            } => (left, right),
            other => panic!("a floor row is `Ge(slack, margin)`, got {other:?}"),
        }
    }

    fn eval_at(expr: &CompiledExpr, values: &ValueMap) -> Option<f64> {
        reify_expr::eval_expr(expr, &crate::trial::ctx_with(values, &[], None)).as_f64()
    }

    /// A floor row evaluated at `values`, as `(slack, margin)`.
    fn evaluated(row: &CompiledExpr, values: &ValueMap) -> (f64, f64) {
        let (slack, margin) = operands(row);
        (
            eval_at(slack, values).expect("the slack evaluates"),
            eval_at(margin, values).expect("the margin is a literal"),
        )
    }

    /// `q ≥ 1` is read `q − 1 ≥ m` with the margin scaled by the bound `|1|`;
    /// `q ≤ 100` is read `100 − q ≥ m` with the margin scaled by `|q|` at the
    /// synthesis point — the lesser side, as `InequalityLeaf::of` orients it.
    #[test]
    fn each_inequality_leaf_gets_one_floor_row_anchored_at_the_first_constraint() {
        let q = q();
        let constraints = as_constraints(vec![
            cmp_ref_lit(BinOp::Ge, &q, 1.0),
            cmp_ref_lit(BinOp::Le, &q, 100.0),
        ]);
        let values = at_q(50.0);

        let rows = floor_rows(&constraints, &values);

        assert_eq!(rows.len(), 2, "one floor row per inequality leaf");
        for (id, _) in &rows {
            assert_eq!(id, &constraints[0].0, "every floor row takes the first id");
        }
        assert_eq!(evaluated(&rows[0].1, &values), (49.0, REL_MARGIN * 1.0));
        assert_eq!(evaluated(&rows[1].1, &values), (50.0, REL_MARGIN * 50.0));
    }

    #[test]
    fn a_zero_bound_takes_the_absolute_floor() {
        let q = q();
        let constraints = as_constraints(vec![cmp_ref_lit(BinOp::Ge, &q, 0.0)]);
        let values = at_q(5.0);

        let rows = floor_rows(&constraints, &values);

        assert_eq!(rows.len(), 1);
        assert_eq!(evaluated(&rows[0].1, &values), (5.0, ABS_FLOOR_SI));
    }

    /// `q ≤ 100` scales its margin by `|q|`, which an empty value map cannot
    /// evaluate, so the margin falls back to the absolute floor.
    #[test]
    fn an_unevaluable_bound_takes_the_absolute_floor() {
        let q = q();
        let constraints = as_constraints(vec![cmp_ref_lit(BinOp::Le, &q, 100.0)]);
        let values = ValueMap::new();

        let rows = floor_rows(&constraints, &values);

        assert_eq!(rows.len(), 1);
        let (_, margin) = operands(&rows[0].1);
        assert_eq!(eval_at(margin, &values), Some(ABS_FLOOR_SI));
    }

    #[test]
    fn a_row_without_an_inequality_leaf_adds_no_floor_row() {
        let q = q();
        let constraints = as_constraints(vec![
            cmp_ref_lit(BinOp::Eq, &q, 5.0),
            cmp_ref_lit(BinOp::Ge, &q, 1.0),
        ]);

        let rows = floor_rows(&constraints, &at_q(5.0));

        assert_eq!(rows.len(), 1, "only the `≥` row is floored");
        assert_eq!(rows[0].0, constraints[0].0, "anchored at the `==` row's id");
    }

    /// At q = 1 the `q ≥ 1` row falls short by its margin, 0.02, and the
    /// `q ≥ 2` row by 1 + 0.04: the second is the worst.
    #[test]
    fn worst_unmet_floor_term_reports_the_largest_shortfall() {
        let q = q();
        let constraints = as_constraints(vec![
            cmp_ref_lit(BinOp::Ge, &q, 1.0),
            cmp_ref_lit(BinOp::Ge, &q, 2.0),
        ]);
        let values = at_q(1.0);
        let rows = floor_rows(&constraints, &values);

        assert_eq!(
            super::worst_unmet_floor_term(&rows, &values, &[], None),
            Some((-1.0, REL_MARGIN * 2.0))
        );
    }

    #[test]
    fn worst_unmet_floor_term_is_none_when_every_row_is_met_or_none_exist() {
        let q = q();
        let constraints = as_constraints(vec![
            cmp_ref_lit(BinOp::Ge, &q, 1.0),
            cmp_ref_lit(BinOp::Ge, &q, 2.0),
        ]);
        let rows = floor_rows(&constraints, &at_q(1.0));

        assert_eq!(
            super::worst_unmet_floor_term(&rows, &at_q(3.0), &[], None),
            None,
            "at q = 3 both rows hold with room to spare"
        );
        assert_eq!(
            super::worst_unmet_floor_term(&[], &at_q(3.0), &[], None),
            None,
            "no floor rows, nothing unmet"
        );
    }
}
