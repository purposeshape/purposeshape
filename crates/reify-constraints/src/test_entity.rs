//! Builders over the members of ONE test entity, `S`: typed autos, typed refs,
//! a dimensionless literal, and a problem whose constraints are numbered
//! `S#0, S#1, …` in the order given.
//!
//! Shared by the unit tests of the routing, the CP-SAT subset search and the
//! mixed solve, which all describe their models as `S.<member>` cells.
//! Test-only: the crate root declares this module under `#[cfg(test)]`.

use reify_core::{Type, ValueCellId};
use reify_ir::{AutoParam, CompiledExpr, ObjectiveSet, ResolutionProblem, Value, ValueMap};
use reify_test_support::{cnid, literal, value_ref_typed, vcid};

pub(crate) const ENTITY: &str = "S";

pub(crate) fn auto(member: &str, param_type: Type, free: bool) -> AutoParam {
    AutoParam {
        id: vcid(ENTITY, member),
        param_type,
        free,
    }
}

pub(crate) fn bool_auto(member: &str) -> AutoParam {
    auto(member, Type::Bool, true)
}

pub(crate) fn strict_bool_auto(member: &str) -> AutoParam {
    auto(member, Type::Bool, false)
}

pub(crate) fn real_auto(member: &str) -> AutoParam {
    auto(member, Type::dimensionless_scalar(), true)
}

pub(crate) fn strict_real_auto(member: &str) -> AutoParam {
    auto(member, Type::dimensionless_scalar(), false)
}

pub(crate) fn bool_ref(member: &str) -> CompiledExpr {
    value_ref_typed(ENTITY, member, Type::Bool)
}

pub(crate) fn real_ref(member: &str) -> CompiledExpr {
    value_ref_typed(ENTITY, member, Type::dimensionless_scalar())
}

pub(crate) fn real(v: f64) -> CompiledExpr {
    literal(Value::Real(v))
}

pub(crate) fn problem(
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
