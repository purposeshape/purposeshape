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
