//! Robustness floor (task #4789 α — PRD docs/prds/v0_6/continuous-cost-minimisation.md §2.2/§8.1)
//!
//! When the objective is Money-dimensioned and at least one inequality constraint
//! is present, the solver synthesises a per-constraint margin floor:
//!   slack_i(x) ≥ m_i  where  m_i = max(REL_MARGIN × |bound_i|, ABS_FLOOR_SI)
//!
//! This parks auto values OFF the constraint boundary instead of on it.
//!
//! v1 design notes (recorded here per §2.2 breadcrumb requirement):
//!   - Rejected: an opt-in `robust` keyword on `minimize` — needs grammar changes.
//!   - Rejected: applying the floor to ALL objectives — breaks non-cost objectives
//!     like objective_set_weighted.ri (both could be future extensions).
//!   - Tolerance-scope finding: the per-purpose tolerance scope CANNOT supply a
//!     per-constraint margin; it is entity-keyed only (active_tolerance_for(entity_ref)),
//!     with no ConstraintNodeId lookup or margin field on ConstraintInput. Task δ
//!     defers per-constraint sourcing to a follow-up; this v1 configurable default
//!     (REL_MARGIN / ABS_FLOOR_SI) remains the source.

use reify_core::{ConstraintNodeId, Type};
use reify_ir::{
    BinOp, CompiledExpr, CompiledExprKind, CompiledFunction, Value, ValueMap, dimension_of,
};

use crate::inequality::for_each_inequality_leaf;
use crate::trial::ctx_with;

/// Relative margin: 2% of the constraint bound magnitude.
///
/// Per-constraint m_i = max(REL_MARGIN × |bound_operand_at_seed|, ABS_FLOOR_SI).
/// Example: `x > 1mm` → scale = 1mm → m = 20µm → floor: x ≥ 1.02mm.
pub(super) const REL_MARGIN: f64 = 0.02;

/// Absolute floor for the margin (strict-positivity / degeneracy guard).
///
/// Ensures m > 0 even when the bound operand is ~0 (e.g. `x > 0`).
const ABS_FLOOR_SI: f64 = 1e-9;

/// Collect `(slack_expr, bound_expr, slack_type)` per inequality leaf of
/// `expr`'s `And` conjunction, oriented by [`InequalityLeaf::of`](crate::inequality::InequalityLeaf::of).
///
/// `bound_expr` is the "far operand" of the inequality — the lesser side, the
/// value we compare against — so `robustness_margin_for` can evaluate it at the
/// seed to derive `scale_i = |eval(bound)|`.
fn collect_floor_terms(expr: &CompiledExpr, out: &mut Vec<(CompiledExpr, CompiledExpr, Type)>) {
    for_each_inequality_leaf(expr, |leaf| {
        out.push((leaf.slack(), leaf.lesser.clone(), leaf.slack_type().clone()));
    });
}

/// Compute the robustness margin for one inequality constraint.
///
/// `m_i = max(REL_MARGIN × |eval(bound_expr)|, ABS_FLOOR_SI)`
///
/// `bound_expr` is the "far operand" collected by `collect_floor_terms`.
/// If it cannot be evaluated (Undef), fall back to ABS_FLOOR_SI only.
fn robustness_margin_for(
    bound_expr: &CompiledExpr,
    values: &ValueMap,
    functions: &[CompiledFunction],
    dispatch: Option<&dyn reify_ir::ComputeDispatch>,
) -> f64 {
    let ctx = ctx_with(values, functions, dispatch);
    let scale = reify_expr::eval_expr(bound_expr, &ctx)
        .as_f64()
        .map_or(0.0, |v| v.abs());
    (REL_MARGIN * scale).max(ABS_FLOOR_SI)
}

/// Synthesise robustness floor constraints for a Money-dimensioned objective.
///
/// For each inequality slack collected from `constraints`, appends a synthetic
/// `Ge(slack_i, literal(m_i, dim_i))` constraint to `effective_constraints`.
///
/// Called only when [`robustness_floor_applies`](crate::predicates::robustness_floor_applies) holds, which guarantees at
/// least one constraint and at least one inequality slack.  Any other solve
/// → no call → `effective_constraints` equals `problem.constraints` verbatim
/// → bit-identical solve (invariant ii).
///
/// Emits a SIGKILL-safe breadcrumb into the constraint ID space by cloning
/// the FIRST original ConstraintNodeId for every synthetic floor entry.  The
/// ID is not used for diagnostics (the Infeasible diagnostic is emitted by the
/// caller); any stable ID avoids a panic in the consumption code.
pub(super) fn synthesise_floor_constraints(
    constraints: &[(ConstraintNodeId, CompiledExpr)],
    values: &ValueMap,
    functions: &[CompiledFunction],
    effective_constraints: &mut Vec<(ConstraintNodeId, CompiledExpr)>,
    dispatch: Option<&dyn reify_ir::ComputeDispatch>,
) {
    let mut floor_terms: Vec<(CompiledExpr, CompiledExpr, Type)> = Vec::new();
    for (_, expr) in constraints {
        collect_floor_terms(expr, &mut floor_terms);
    }
    debug_assert!(
        !floor_terms.is_empty(),
        "synthesise_floor_constraints: called without robustness_floor_applies"
    );

    // Use the first original constraint's ID as a stable anchor for all floor
    // constraints (the ID is not diagnostic-significant here). No constraint
    // means no floor term, so there is nothing to append.
    let Some((anchor_id, _)) = constraints.first() else {
        return;
    };

    for (slack_expr, bound_expr, slack_type) in floor_terms {
        let margin = robustness_margin_for(&bound_expr, values, functions, dispatch);
        let margin_literal = CompiledExpr::literal(
            Value::Scalar {
                si_value: margin,
                dimension: dimension_of(&slack_type),
            },
            Type::Scalar {
                dimension: dimension_of(&slack_type),
            },
        );
        let floor_constraint =
            CompiledExpr::binop(BinOp::Ge, slack_expr, margin_literal, Type::Bool);
        effective_constraints.push((anchor_id.clone(), floor_constraint));
    }
}

/// The worst UNMET robustness-floor term at `values`, as `(achieved, required)`.
///
/// Input is the floor tail of `effective_constraints` — the entries
/// `synthesise_floor_constraints` appended, each of the form
/// `Ge(slack_expr, margin_literal)`. Evaluating both operands at `values` gives the
/// slack the returned point actually achieves and the margin it needed; "worst" is
/// the largest shortfall (`required − achieved`).
///
/// Returns `None` when every term is met, when the tail is empty, or when a term does
/// not evaluate numerically — all cases where the caller simply omits the detail
/// clause rather than reporting a number it cannot stand behind (task #5618 step-10).
///
/// Non-`Ge` entries are skipped defensively; `synthesise_floor_constraints` emits only
/// `Ge`, so this is a guard against a future shape change, not a live path.
pub(super) fn worst_unmet_floor_term(
    floor_constraints: &[(ConstraintNodeId, CompiledExpr)],
    values: &ValueMap,
    functions: &[CompiledFunction],
    dispatch: Option<&dyn reify_ir::ComputeDispatch>,
) -> Option<(f64, f64)> {
    let ctx = ctx_with(values, functions, dispatch);
    floor_constraints
        .iter()
        .filter_map(|(_, expr)| match &expr.kind {
            CompiledExprKind::BinOp {
                op: BinOp::Ge,
                left,
                right,
            } => {
                let achieved = reify_expr::eval_expr(left, &ctx).as_f64()?;
                let required = reify_expr::eval_expr(right, &ctx).as_f64()?;
                (required > achieved).then_some((achieved, required))
            }
            _ => None,
        })
        .max_by(|(a_got, a_need), (b_got, b_need)| (a_need - a_got).total_cmp(&(b_need - b_got)))
}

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
