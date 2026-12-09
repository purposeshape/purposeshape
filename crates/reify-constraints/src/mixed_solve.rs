//! Answers a MIXED component — one holding both autos CP-SAT can enumerate and
//! autos it cannot — by enumerating the enumerable autos with the one CP-SAT
//! backtracker and, at each leaf, solving the remaining autos as a residual
//! sub-problem through `DimensionalSolver`, unchanged (PRD2 §4.3,
//! `docs/prds/v0_6/discrete-cost-minimisation.md`).

use crate::dependent_reads::{dependent_cell_auto_reads, reach_of, value_ref_ids_through_lambdas};
use reify_core::{ConstraintNodeId, ValueCellId};
use reify_ir::{AutoParam, CompiledExpr, ComputeDispatch, ResolutionProblem, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// How a mixed component's autos divide: the `residual` autos — those CP-SAT
/// cannot enumerate, in declaration order — are solved per leaf; every other
/// auto of the problem is enumerated.
pub(crate) struct MixedSplit {
    residual: Vec<AutoParam>,
}

impl MixedSplit {
    pub(crate) fn new(residual: Vec<AutoParam>) -> Self {
        Self { residual }
    }

    pub(crate) fn is_residual(&self, id: &ValueCellId) -> bool {
        self.residual.iter().any(|ap| &ap.id == id)
    }
}

/// The leaf-independent half of every leaf's residual sub-problem, computed
/// once per mixed solve: the residual autos, and the constraints that reach
/// one of them — directly, or transitively through dependent cells — in stored
/// order.
///
/// A constraint reading only enumerated autos is left out: the outer
/// enumeration's forward-check already decided it, and re-deciding it under the
/// inner solver's residual semantics could make the two layers disagree. What
/// remains is exactly the problem a standalone solve with the enumerated autos
/// pinned would see.
struct ResidualTemplate {
    autos: Vec<AutoParam>,
    constraints: Vec<(ConstraintNodeId, CompiledExpr)>,
}

impl ResidualTemplate {
    fn new(problem: &ResolutionProblem, split: &MixedSplit) -> Self {
        let reads = dependent_cell_auto_reads(&problem.dependent_cells, &problem.auto_params);
        let reaches_residual = |expr: &CompiledExpr| {
            let mut refs = HashSet::new();
            value_ref_ids_through_lambdas(expr, &mut refs);
            refs.iter().any(|id| split.is_residual(id))
                || reach_of(&refs, &reads)
                    .all()
                    .any(|id| split.is_residual(id))
        };
        Self {
            autos: split.residual.clone(),
            constraints: problem
                .constraints
                .iter()
                .filter(|(_, expr)| reaches_residual(expr))
                .cloned()
                .collect(),
        }
    }

    /// The residual sub-problem at one enumerated `leaf`.
    ///
    /// The leaf is fixed into `current_values` and folded through the
    /// dependent cells by `build_scoring_values`, the crate's one overlay. The
    /// objective, functions and dependent cells are the problem's own: the
    /// inner solve re-folds every listed cell per trial with the leaf fixed.
    ///
    /// Built field by field, never by spreading `problem`, so a new
    /// `ResolutionProblem` field is a compile error here rather than a value
    /// silently carried over.
    fn at_leaf(
        &self,
        problem: &ResolutionProblem,
        leaf: &HashMap<ValueCellId, Value>,
        dispatch: Option<&dyn ComputeDispatch>,
    ) -> ResolutionProblem {
        ResolutionProblem {
            auto_params: self.autos.clone(),
            constraints: self.constraints.clone(),
            current_values: crate::trial::build_scoring_values(
                &problem.current_values,
                leaf,
                &problem.dependent_cells,
                &problem.functions,
                dispatch,
            ),
            objective: problem.objective.clone(),
            functions: Arc::clone(&problem.functions),
            dependent_cells: problem.dependent_cells.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{MixedSplit, ResidualTemplate};
    use reify_core::{ConstraintNodeId, Type, ValueCellId};
    use reify_ir::{
        AutoParam, BinOp, CompiledExpr, ObjectiveSense, ObjectiveSet, ResolutionProblem, Value,
        ValueMap,
    };
    use reify_test_support::{
        binop, cnid, conditional_expr, eq, ge, le, literal, value_ref_typed, vcid,
    };
    use std::collections::HashMap;
    use std::sync::Arc;

    const ENTITY: &str = "S";

    fn auto(member: &str, param_type: Type, free: bool) -> AutoParam {
        AutoParam {
            id: vcid(ENTITY, member),
            param_type,
            free,
        }
    }

    fn bool_auto(member: &str) -> AutoParam {
        auto(member, Type::Bool, true)
    }

    fn real_auto(member: &str) -> AutoParam {
        auto(member, Type::dimensionless_scalar(), true)
    }

    fn bool_ref(member: &str) -> CompiledExpr {
        value_ref_typed(ENTITY, member, Type::Bool)
    }

    fn real_ref(member: &str) -> CompiledExpr {
        value_ref_typed(ENTITY, member, Type::dimensionless_scalar())
    }

    fn real(v: f64) -> CompiledExpr {
        literal(Value::Real(v))
    }

    /// `if <member> then <then_v> else <else_v>` over Real literals.
    fn real_if(member: &str, then_v: f64, else_v: f64) -> CompiledExpr {
        conditional_expr(bool_ref(member), real(then_v), real(else_v))
    }

    fn minimise(member: &str) -> ObjectiveSet {
        ObjectiveSet::single(ObjectiveSense::Minimize, real_ref(member))
    }

    /// A problem whose constraints are numbered `S#0, S#1, …` in the order
    /// given.
    fn problem(
        auto_params: Vec<AutoParam>,
        constraints: Vec<CompiledExpr>,
        dependent_cells: Vec<(ValueCellId, CompiledExpr)>,
        objective: Option<ObjectiveSet>,
    ) -> ResolutionProblem {
        ResolutionProblem {
            auto_params,
            constraints: (0u32..)
                .zip(constraints)
                .map(|(i, c)| (cnid(ENTITY, i), c))
                .collect(),
            current_values: ValueMap::new(),
            objective,
            functions: Vec::new().into(),
            dependent_cells,
        }
    }

    fn leaf(entries: &[(&str, Value)]) -> HashMap<ValueCellId, Value> {
        entries
            .iter()
            .map(|(member, v)| (vcid(ENTITY, member), v.clone()))
            .collect()
    }

    #[test]
    fn the_residual_problem_holds_the_unenumerated_autos_and_only_the_constraints_that_reach_them()
    {
        let p = problem(
            vec![bool_auto("up"), real_auto("t")],
            vec![
                // c0: discrete-only — decided by the outer enumeration.
                eq(bool_ref("up"), literal(Value::Bool(true))),
                // c1: reads t directly.
                ge(real_ref("t"), real_if("up", 3.0, 5.0)),
                // c2: reaches t only through the dependent cell s.
                le(
                    value_ref_typed(ENTITY, "s", Type::dimensionless_scalar()),
                    real(20.0),
                ),
                // c3: reaches only up, through the dependent cell u.
                ge(
                    value_ref_typed(ENTITY, "u", Type::dimensionless_scalar()),
                    real(0.0),
                ),
            ],
            vec![
                (vcid(ENTITY, "u"), real_if("up", 1.0, 2.0)),
                (
                    vcid(ENTITY, "s"),
                    binop(BinOp::Mul, real_ref("t"), real(2.0)),
                ),
            ],
            Some(minimise("t")),
        );
        let split = MixedSplit::new(vec![real_auto("t")]);
        let template = ResidualTemplate::new(&p, &split);

        let residual = template.at_leaf(&p, &leaf(&[("up", Value::Bool(true))]), None);

        assert_eq!(
            residual
                .auto_params
                .iter()
                .map(|ap| ap.id.clone())
                .collect::<Vec<_>>(),
            vec![vcid(ENTITY, "t")],
            "the residual solves only the autos CP-SAT cannot enumerate",
        );
        assert_eq!(
            residual
                .constraints
                .iter()
                .map(|(id, _)| id.clone())
                .collect::<Vec<ConstraintNodeId>>(),
            vec![cnid(ENTITY, 1), cnid(ENTITY, 2)],
            "only the constraints reaching t — directly or through a dependent cell — \
             belong to the residual, in stored order; c0 and c3 read only the fixed \
             discrete auto and were decided by the outer enumeration",
        );
        assert_eq!(
            residual.current_values.get(&vcid(ENTITY, "up")),
            Some(&Value::Bool(true)),
            "the leaf fixes up into the residual's base values",
        );
        assert_eq!(
            residual.current_values.get(&vcid(ENTITY, "u")),
            Some(&Value::Real(1.0)),
            "the leaf is folded through the dependent cells, so u = if up then 1 else 2 \
             holds the up = true branch",
        );
        assert_eq!(
            format!("{:?}", residual.objective),
            format!("{:?}", p.objective),
            "the residual keeps the problem's own objective",
        );
        assert!(
            Arc::ptr_eq(&residual.functions, &p.functions),
            "the residual shares the problem's function table",
        );
        assert_eq!(
            residual
                .dependent_cells
                .iter()
                .map(|(id, expr)| (id.clone(), expr.content_hash))
                .collect::<Vec<_>>(),
            p.dependent_cells
                .iter()
                .map(|(id, expr)| (id.clone(), expr.content_hash))
                .collect::<Vec<_>>(),
            "the inner solve re-folds every listed cell per trial, so the residual keeps \
             the problem's dependent cells whole",
        );
    }
}
