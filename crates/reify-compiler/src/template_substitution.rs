//! A template or a type with its type parameters replaced: the substitution
//! the auto phase applies to a monomorph, in one place, so that a
//! specialisation the second output lowers is substituted exactly as the
//! existing compile substitutes one (docs/prds/instances-on-the-core.md
//! section 5.2).

use std::collections::HashMap;

use reify_core::Type;

use crate::type_args::substitute_type_params;
use crate::type_resolution::substitute_expr_result_types;
use crate::types::{CompiledConstraint, TopologyTemplate, ValueCellDecl};

/// `target`, renamed `name`, with no type parameters left: each one is
/// replaced as `substitution` gives it in its top-level value cells and
/// constraints, its guarded groups (guard, members, constraints, else
/// members and else constraints), its ports (members, constraints and
/// frame) and its sub-components' type arguments, so a nested generic
/// instantiation like `sub inner = Inner<T>()` becomes `Inner<C>`.
///
/// α partial coverage (M-013): these collections are NOT substituted, and
/// are known gaps. They matter only when a generic body carries a type
/// parameter in these positions, which is uncommon in current practice;
/// β/γ tasks (constraint-aware selection, value population) can extend
/// coverage as needed:
///   - sub_components[*].args  (CompiledExpr call-site values)
///   - realizations, connections, objective (geometry/eval exprs)
///   - match_arm_groups, forall_templates, assoc_fns, assoc_types
pub fn substituted_template(
    target: &TopologyTemplate,
    name: String,
    substitution: &HashMap<String, Type>,
) -> TopologyTemplate {
    let mut substituted = target.clone();
    substituted.name = name;
    substituted.type_params.clear();
    substitute_value_cell_collection(&mut substituted.value_cells, substitution);
    substitute_constraint_collection(&mut substituted.constraints, substitution);
    for group in &mut substituted.guarded_groups {
        substitute_expr_result_types(&mut group.guard_expr, substitution);
        substitute_value_cell_collection(&mut group.members, substitution);
        substitute_constraint_collection(&mut group.constraints, substitution);
        substitute_value_cell_collection(&mut group.else_members, substitution);
        substitute_constraint_collection(&mut group.else_constraints, substitution);
    }
    for port in &mut substituted.ports {
        substitute_value_cell_collection(&mut port.members, substitution);
        substitute_constraint_collection(&mut port.constraints, substitution);
        if let Some(expr) = &mut port.frame_expr {
            substitute_expr_result_types(expr, substitution);
        }
    }
    for sub in &mut substituted.sub_components {
        for arg in &mut sub.type_args {
            *arg = substitute_type_params(arg, substitution);
        }
    }
    substituted
}

/// What a monomorph was made from: the value-cell types its generic WROTE,
/// and the substitution [`substituted_template`] applied to them.
///
/// The bound checker reads it to judge, in a monomorph cell, only the type
/// arguments the generic wrote as a forwarded type parameter, now substituted:
/// every other argument keeps the verdict the generic's own sweep reported,
/// and a node inside a substituted value was written at the use site, or as
/// the generic's declared type-parameter default, and is judged there. That
/// holds because a substituted value is always concrete: an argument or
/// default that still carries a type parameter (`T = Pair<A>`) is never
/// seeded (`classify_non_auto_type_args` rejects it, #6854), so no default's
/// node depends on the substitution.
pub(crate) struct MonomorphOrigin {
    written_cell_types: Vec<Type>,
    substitution: HashMap<String, Type>,
}

impl MonomorphOrigin {
    /// The origin of `substituted_template(target, _, substitution)`. That
    /// clones `target.value_cells` one to one, so entry `i` here is the
    /// written type of the monomorph's cell `i`.
    pub(crate) fn new(target: &TopologyTemplate, substitution: &HashMap<String, Type>) -> Self {
        Self {
            written_cell_types: target
                .value_cells
                .iter()
                .map(|cell| cell.cell_type.clone())
                .collect(),
            substitution: substitution.clone(),
        }
    }

    /// The type the generic wrote for the monomorph's value cell `index`, or
    /// `None` for a cell added to the monomorph after it was made.
    pub(crate) fn written_cell_type(&self, index: usize) -> Option<&Type> {
        self.written_cell_types.get(index)
    }

    /// The type-parameter substitution that made the monomorph.
    pub(crate) fn substitution(&self) -> &HashMap<String, Type> {
        &self.substitution
    }
}

/// `ty` with each type parameter replaced as `substitution` gives it.
// G-allow: reify-eval-source's specialisations type a braces let's written type with this, reached in production from the session layer (#10551)
pub fn substituted_type(ty: &Type, substitution: &HashMap<String, Type>) -> Type {
    substitute_type_params(ty, substitution)
}

/// Apply `substitute_type_params` and `substitute_expr_result_types` to every
/// `ValueCellDecl` in a collection: rewrites `cell_type` and, when present,
/// the root expr and all descendant nodes' `result_type` in `default_expr`.
fn substitute_value_cell_collection(
    cells: &mut Vec<ValueCellDecl>,
    substitution: &HashMap<String, Type>,
) {
    for cell in cells {
        cell.cell_type = substitute_type_params(&cell.cell_type, substitution);
        if let Some(expr) = &mut cell.default_expr {
            substitute_expr_result_types(expr, substitution);
        }
    }
}

/// Apply `substitute_expr_result_types` to every `CompiledConstraint.expr` in
/// a collection.
fn substitute_constraint_collection(
    constraints: &mut Vec<CompiledConstraint>,
    substitution: &HashMap<String, Type>,
) {
    for constraint in constraints {
        substitute_expr_result_types(&mut constraint.expr, substitution);
    }
}
