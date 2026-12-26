//! What the solver's own pieces (reify-constraints) say of a flat problem,
//! and nothing of the engine: its value map at a point, each constraint's
//! comparisons there and whether the solver accepts it, the bounds the
//! domain derivation gives each auto, and the part's box contracted by the
//! problem's constraints through the public `hc4` module.
//!
//! The contraction is the one piece restated here: each constraint split
//! on `and` only, as the solver splits it into leaves, each leaf compiled
//! with `hc4::Relation::compile` under this module's classifier (an auto a
//! box variable, a dependent cell varying, anything else fixed and
//! evaluated over the problem's values), then contracted from the whole
//! line under the solver's acceptance slack.

use std::collections::{HashMap, HashSet};

use reify_constraints::hc4::{self, Contraction, OperandClassifier, RefClass, Relation, Slack};
use reify_constraints::interval::Interval;
use reify_constraints::{
    DomainTable, LeafVerdict, ProblemParts, Refuted, TrialModel, build_trial_values,
    derive_domains, fold_dependent_cells, leaf_verdicts,
};
use reify_core::{ConstraintNodeId, Type, ValueCellId};
use reify_eval_instances::Comparison;
use reify_eval_instances::flat_problem::FlatProblem;
use reify_eval_source::Comparing;
use reify_expr::EvalContext;
use reify_ir::{BinOp, CompiledExpr, CompiledExprKind, UnOp, Value, ValueMap};

/// The absolute slack by which the solver's refutation relaxes an order
/// row: reify-constraints' `FEASIBILITY_THRESHOLD`
/// (`solver/residual.rs`), crate-private there, so restated here.
pub const ORDER_SLACK: f64 = 1e-12;

/// One constraint of a flat problem at a point, as the solver reads it.
pub struct Read {
    /// Each comparison of its connective spine in pre-order, with both
    /// sides evaluated; none where a leaf of the spine is no comparison.
    pub comparisons: Option<Vec<Comparison>>,
    /// Every leaf the solver judges is satisfied.
    pub accepted: bool,
}

fn parts(problem: &FlatProblem) -> ProblemParts<'_> {
    ProblemParts {
        autos: problem.autos(),
        constraints: problem.constraints(),
        dependent_cells: problem.dependent_cells(),
        values: problem.values(),
        functions: problem.functions(),
    }
}

/// The solver's value map at `point`, a value per auto: the problem's
/// values with each auto's inserted, folded through the dependent cells in
/// stored order.
pub fn values_at(problem: &FlatProblem, point: &[Value]) -> ValueMap {
    let mut values = problem.values().clone();
    for (auto, value) in problem.autos().iter().zip(point) {
        values.insert(auto.id.clone(), value.clone());
    }
    let autos = problem.autos();
    fold_dependent_cells(
        &mut values,
        problem.dependent_cells(),
        problem.functions(),
        |id| autos.iter().any(|auto| &auto.id == id),
        None,
    );
    values
}

/// Where every auto is a scalar: how `build_trial_values` at `point`
/// disagrees with `values` at an auto or a dependent cell; none where it
/// agrees, or some auto is not a scalar.
pub fn trial_values_disagree(
    problem: &FlatProblem,
    point: &[Value],
    values: &ValueMap,
) -> Option<String> {
    let x: Vec<f64> = point
        .iter()
        .zip(problem.autos())
        .map(|(value, auto)| match (value, &auto.param_type) {
            (Value::Scalar { si_value, .. }, Type::Scalar { .. }) => Some(*si_value),
            _ => None,
        })
        .collect::<Option<_>>()?;
    let model = TrialModel {
        auto_params: problem.autos(),
        base_values: problem.values(),
        dependent_cells: problem.dependent_cells(),
        functions: problem.functions(),
        dispatch: None,
    };
    let built = build_trial_values(&model, &x);
    let ids = problem
        .autos()
        .iter()
        .map(|auto| &auto.id)
        .chain(problem.dependent_cells().iter().map(|(id, _)| id));
    for id in ids {
        let (folded, trial) = (value_of(values, id), value_of(&built, id));
        if !same_value(&folded, &trial) {
            return Some(format!(
                "build_trial_values gives {trial:?} at {id:?} where the fold gives {folded:?}"
            ));
        }
    }
    None
}

fn value_of(values: &ValueMap, id: &ValueCellId) -> Value {
    values.get(id).cloned().unwrap_or(Value::Undef)
}

/// The constraint `constraint` of `problem` read at the value map
/// `values`.
pub fn read(
    problem: &FlatProblem,
    constraint: &(ConstraintNodeId, CompiledExpr),
    values: &ValueMap,
) -> Read {
    let context = EvalContext::new(values, problem.functions());
    let mut sides = Vec::new();
    let comparisons = spine(&constraint.1, &mut sides).ok().map(|()| {
        sides
            .into_iter()
            .map(|(op, left, right)| Comparison {
                op,
                left: reify_expr::eval_expr(left, &context),
                right: reify_expr::eval_expr(right, &context),
            })
            .collect()
    });
    let accepted = leaf_verdicts(
        std::slice::from_ref(constraint),
        values,
        problem.functions(),
        None,
    )
    .iter()
    .all(|leaf| matches!(leaf, LeafVerdict::Satisfied { .. }));
    Read {
        comparisons,
        accepted,
    }
}

/// The comparisons of `expr`'s connective spine (`and`, `or`, `implies`,
/// `not`), in pre-order; the first leaf that is no comparison where there
/// is one.
fn spine<'e>(
    expr: &'e CompiledExpr,
    found: &mut Vec<(Comparing, &'e CompiledExpr, &'e CompiledExpr)>,
) -> Result<(), ()> {
    match &expr.kind {
        CompiledExprKind::BinOp {
            op: BinOp::And | BinOp::Or | BinOp::Implies,
            left,
            right,
        } => {
            spine(left, found)?;
            spine(right, found)
        }
        CompiledExprKind::UnOp {
            op: UnOp::Not,
            operand,
        } => spine(operand, found),
        CompiledExprKind::BinOp { op, left, right } => match Comparing::of(*op) {
            Some(comparing) => {
                found.push((comparing, left, right));
                Ok(())
            }
            None => Err(()),
        },
        _ => Err(()),
    }
}

/// Whether two values are the same, a real compared to the bit.
pub fn same_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (
            Value::Scalar {
                si_value: x,
                dimension: dx,
            },
            Value::Scalar {
                si_value: y,
                dimension: dy,
            },
        ) => x.to_bits() == y.to_bits() && dx == dy,
        (Value::Real(x), Value::Real(y)) => x.to_bits() == y.to_bits(),
        _ => a == b,
    }
}

/// The domains `derive_domains` gives the problem's autos, or its
/// refutation.
pub fn domains(problem: &FlatProblem) -> Result<DomainTable, Refuted> {
    derive_domains(parts(problem), None)
}

/// The part's box, an interval per auto, contracted from the whole line by
/// the problem's constraints; none where the contraction empties it.
pub fn contracted(problem: &FlatProblem) -> Option<Vec<Interval>> {
    let classifier = Classifier::of(problem);
    let mut relations = Vec::new();
    for (_, expr) in problem.constraints() {
        let mut leaves = Vec::new();
        conjuncts(expr, &mut leaves);
        relations.extend(
            leaves
                .into_iter()
                .filter_map(|leaf| Relation::compile(leaf, &classifier)),
        );
    }
    let mut bx = vec![Interval::ENTIRE; problem.autos().len()];
    match hc4::contract(
        &relations,
        &mut bx,
        Slack::Acceptance {
            inequality: ORDER_SLACK,
        },
    ) {
        Contraction::Consistent => Some(bx),
        Contraction::Empty { .. } => None,
    }
}

/// `expr` split on `and` only, as the solver splits a constraint into
/// leaves.
fn conjuncts<'e>(expr: &'e CompiledExpr, out: &mut Vec<&'e CompiledExpr>) {
    match &expr.kind {
        CompiledExprKind::BinOp {
            op: BinOp::And,
            left,
            right,
        } => {
            conjuncts(left, out);
            conjuncts(right, out);
        }
        _ => out.push(expr),
    }
}

/// What each reference of a flat problem is to its box: an auto a box
/// variable, a dependent cell varying, any other place fixed.
struct Classifier<'p> {
    problem: &'p FlatProblem,
    autos: HashMap<ValueCellId, usize>,
    cells: HashSet<ValueCellId>,
}

impl<'p> Classifier<'p> {
    fn of(problem: &'p FlatProblem) -> Self {
        Self {
            problem,
            autos: problem
                .autos()
                .iter()
                .enumerate()
                .map(|(index, auto)| (auto.id.clone(), index))
                .collect(),
            cells: problem
                .dependent_cells()
                .iter()
                .map(|(id, _)| id.clone())
                .collect(),
        }
    }
}

impl OperandClassifier for Classifier<'_> {
    fn classify(&self, id: &ValueCellId) -> RefClass {
        match self.autos.get(id) {
            Some(&index) => RefClass::Variable(index),
            None if self.cells.contains(id) => RefClass::Varying,
            None => RefClass::Fixed,
        }
    }

    fn evaluate(&self, expr: &CompiledExpr) -> Option<f64> {
        if expr
            .collect_value_refs()
            .iter()
            .any(|id| self.classify(id) != RefClass::Fixed)
        {
            return None;
        }
        let context = EvalContext::new(self.problem.values(), self.problem.functions());
        reify_expr::eval_expr(expr, &context)
            .as_f64()
            .filter(|value| value.is_finite())
    }
}
