//! Constraint verdicts and violations at a value map: the acceptance verdict
//! and the penalty cost's violation sum.

use reify_core::ConstraintNodeId;
use reify_expr::EvalContext;
use reify_expr::kleene::{KBool, KleeneOp, kleene_not};
use reify_ir::{BinOp, CompiledExpr, CompiledExprKind, CompiledFunction, UnOp, Value, ValueMap};

use crate::inequality::{InequalityLeaf, for_each_inequality_leaf, for_each_leaf_conjunct};
use crate::trial::ctx_with;

/// The convergence bound on SATISFIED residuals: the early exit treats a seed
/// as already converged only when every leaf is satisfied with a residual at
/// most this (see [`LeafVerdict::Satisfied`]). Also the order-row relaxation
/// of the pre-solve refutation (`Walk::refute_by_contraction` in derive.rs).
/// It is no acceptance slack: an order row is accepted exactly, as the
/// checker compares, and an equality row by the toleranced `==` verdict
/// (`reify_expr::eval_comparison`, i.e. `reify_core::scalar_tolerance`; task #6653).
pub(super) const FEASIBILITY_THRESHOLD: f64 = 1e-12;

// `NM_SD_TOLERANCE` guarantees only that a converged residual reaches
// `FEASIBILITY_THRESHOLD`, so an equality floor below it could reject an
// equality the solver has converged on.
const _: () = assert!(
    FEASIBILITY_THRESHOLD <= reify_core::scalar_tolerance::DEFAULT_ABSOLUTE_FLOOR,
    "every dimension's equality floor must admit the solver's reachable residual"
);

/// One leaf conjunct's verdict at a candidate point, by the language's own
/// comparison semantics. Satisfied implies that the checker evaluates the
/// leaf true. The converse fails only for a NaN operand, which is Undecidable
/// even where the checker evaluates its comparison true (`x != 1mm` at
/// x = NaN).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LeafVerdict {
    /// The leaf holds. `residual` is `|l − r|` for an `==` leaf, which holds
    /// within the toleranced `==` verdict, and 0 for every other leaf: what
    /// convergence is judged on, never acceptance.
    Satisfied { residual: f64 },
    /// The leaf fails, missing by `magnitude`, which is never zero: `|l − r|`
    /// for a numeric order or `==` leaf, one floating-point step for a strict
    /// order leaf at its bound, and 1.0 where there is no distance (`!=`,
    /// non-numeric operands, a negated leaf, a false boolean row).
    Violated { magnitude: f64 },
    /// The leaf has no verdict: a NaN or Undef operand, or operands the
    /// comparison cannot judge. Never accepted.
    Undecidable,
}

impl LeafVerdict {
    fn of_truth(value: Value) -> Self {
        match value {
            Value::Bool(true) => Self::Satisfied { residual: 0.0 },
            Value::Bool(false) => Self::Violated { magnitude: 1.0 },
            _ => Self::Undecidable,
        }
    }

    fn truth(self) -> KBool {
        match self {
            Self::Satisfied { .. } => KBool::True,
            Self::Violated { .. } => KBool::False,
            Self::Undecidable => KBool::Undef,
        }
    }

    fn number(self) -> Option<f64> {
        match self {
            Self::Satisfied { residual } => Some(residual),
            Self::Violated { magnitude } => Some(magnitude),
            Self::Undecidable => None,
        }
    }

    /// `!self`, by the evaluator's own Kleene table.
    fn negate(self) -> Self {
        Self::of_truth(kleene_not(self.truth()).into())
    }

    /// `self op other` for a connective nested inside one leaf. The truth is
    /// the evaluator's own Kleene table; the number folds the sides that
    /// decide it: the closer of an `Or`'s sides, the worse of an `And`'s, and
    /// for `self implies other` the closer of `!self` and `other`.
    fn connect(self, op: KleeneOp, other: Self) -> Self {
        let truth = op.apply(self.truth(), other.truth());
        let (left, pick): (Self, fn(f64, f64) -> f64) = match op {
            KleeneOp::And => (self, f64::max),
            KleeneOp::Or => (self, f64::min),
            KleeneOp::Implies => (self.negate(), f64::min),
        };
        let deciding = [left, other]
            .into_iter()
            .filter(|side| side.truth() == truth)
            .filter_map(Self::number)
            .reduce(pick);
        match (truth, deciding) {
            (KBool::True, Some(residual)) => Self::Satisfied { residual },
            (KBool::False, Some(magnitude)) => Self::Violated { magnitude },
            _ => Self::Undecidable,
        }
    }
}

/// The verdict on the comparison `lv op rv`: THE comparison table, the
/// checker's own (`reify_expr::eval_comparison`). A NaN operand has no
/// verdict, and neither has a non-comparison `op`.
// G-allow: solve-on-the-core κ₁'s flat-problem arithmetic, reached by scenario V6 (reify-eval-instances corpus runner) until the real search's own arithmetic calls it: ο #11855
pub fn comparison_verdict(op: BinOp, lv: &Value, rv: &Value) -> LeafVerdict {
    let numeric = lv.as_f64().zip(rv.as_f64());
    if numeric.is_some_and(|(l, r)| l.is_nan() || r.is_nan()) {
        return LeafVerdict::Undecidable;
    }
    let distanced = numeric.filter(|_| op != BinOp::Ne);
    match reify_expr::eval_comparison(op, lv, rv) {
        Some(Value::Bool(true)) => LeafVerdict::Satisfied {
            residual: distanced
                .filter(|_| op == BinOp::Eq)
                .map_or(0.0, |(l, r)| if l == r { 0.0 } else { (l - r).abs() }),
        },
        Some(Value::Bool(false)) => LeafVerdict::Violated {
            magnitude: distanced.map_or(1.0, |(l, r)| miss(l, r)),
        },
        _ => LeafVerdict::Undecidable,
    }
}

/// How far a failing numeric comparison of `l` against `r` misses: `|l − r|`,
/// or, for a strict comparison failing at its bound (`l == r`), the one
/// floating-point step to the nearest value it accepts.
fn miss(l: f64, r: f64) -> f64 {
    if l == r {
        (l.next_up() - l).min(l - l.next_down())
    } else {
        (l - r).abs()
    }
}

/// The verdict on one leaf conjunct: a comparison by [`comparison_verdict`],
/// a `!` or a connective nested inside it by Kleene folding, anything else by
/// its evaluated truth. So a NaN operand leaves undecided every comparison it
/// reaches, however deeply nested.
fn leaf_verdict(expr: &CompiledExpr, ctx: &EvalContext) -> LeafVerdict {
    match &expr.kind {
        CompiledExprKind::UnOp {
            op: UnOp::Not,
            operand,
        } => leaf_verdict(operand, ctx).negate(),
        CompiledExprKind::BinOp { op, left, right } => match KleeneOp::try_from(*op) {
            Ok(connective) => leaf_verdict(left, ctx).connect(connective, leaf_verdict(right, ctx)),
            Err(op) => comparison_verdict(
                op,
                &reify_expr::eval_expr(left, ctx),
                &reify_expr::eval_expr(right, ctx),
            ),
        },
        _ => LeafVerdict::of_truth(reify_expr::eval_expr(expr, ctx)),
    }
}

/// One verdict per top-level leaf conjunct of `constraints`, in order: the
/// solver's acceptance predicate.
// G-allow: solve-on-the-core κ₁'s flat-problem arithmetic, reached by scenario V6 (reify-eval-instances corpus runner) until the real search's own arithmetic calls it: ο #11855
pub fn leaf_verdicts(
    constraints: &[(ConstraintNodeId, CompiledExpr)],
    values: &ValueMap,
    functions: &[CompiledFunction],
    dispatch: Option<&dyn reify_ir::ComputeDispatch>,
) -> Vec<LeafVerdict> {
    let ctx = ctx_with(values, functions, dispatch);
    let mut verdicts = Vec::new();
    for (_, expr) in constraints {
        for_each_leaf_conjunct(expr, &mut |leaf| verdicts.push(leaf_verdict(leaf, &ctx)));
    }
    verdicts
}

/// A constraint set's leaf verdicts, summarised for acceptance and
/// convergence.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConstraintSetVerdict {
    /// The worst residual among the satisfied leaves: what convergence is
    /// judged on.
    worst_satisfied_residual: f64,
    /// The worst miss among the rejected leaves, `None` when every leaf is
    /// satisfied: what an Infeasible report quotes. Never zero, since no
    /// Violated leaf misses by zero, and NaN when any leaf is Undecidable: a
    /// NaN is kept, never folded away.
    pub rejected: Option<f64>,
}

impl ConstraintSetVerdict {
    fn of(verdicts: &[LeafVerdict]) -> Self {
        let worst_satisfied_residual = verdicts
            .iter()
            .filter_map(|verdict| match verdict {
                LeafVerdict::Satisfied { residual } => Some(*residual),
                _ => None,
            })
            .fold(0.0, f64::max);
        let worst_miss = verdicts
            .iter()
            .filter_map(|verdict| match verdict {
                LeafVerdict::Violated { magnitude } => Some(*magnitude),
                _ => None,
            })
            .reduce(f64::max);
        let undecidable = verdicts.contains(&LeafVerdict::Undecidable);
        Self {
            worst_satisfied_residual,
            rejected: if undecidable {
                Some(f64::NAN)
            } else {
                worst_miss
            },
        }
    }

    // G-allow: solve-on-the-core κ₁ made it public for the real search's own arithmetic; no caller outside the crate until ο #11855
    pub fn is_accepted(&self) -> bool {
        self.rejected.is_none()
    }

    /// Accepted, with every satisfied residual within [`FEASIBILITY_THRESHOLD`].
    // G-allow: solve-on-the-core κ₁ made it public for the real search's own arithmetic; no caller outside the crate until ο #11855
    pub fn is_converged(&self) -> bool {
        self.is_accepted() && self.worst_satisfied_residual <= FEASIBILITY_THRESHOLD
    }
}

/// The penalty one comparison leaf adds to the Nelder-Mead cost: its
/// [`comparison_verdict`] mapped to a cost-shaping term, with no operator
/// semantics of its own.
///
/// - An Undecidable leaf costs a fixed 1.0, so a NaN or Undef row never
///   poisons the simplex.
/// - An `==` leaf with numeric operands costs `(l − r)²` (0 within 1e-15)
///   whether satisfied or not: the squared pull is cost shaping, not a
///   satisfaction claim, and it drives an equality tight enough for
///   `ConstraintSetVerdict::is_converged`.
/// - Any other satisfied leaf costs 0.
/// - A violated numeric order leaf costs `(magnitude + 1e-12)²`, and any
///   other violated leaf (`!=`, non-numeric operands) a fixed 1.0.
// G-allow: solve-on-the-core κ₁ made it public for the real search's own arithmetic; no caller outside the crate until ο #11855
pub fn comparison_violation(
    op: BinOp,
    left: &CompiledExpr,
    right: &CompiledExpr,
    values: &ValueMap,
    functions: &[CompiledFunction],
    dispatch: Option<&dyn reify_ir::ComputeDispatch>,
) -> f64 {
    let ctx = ctx_with(values, functions, dispatch);
    let lv = reify_expr::eval_expr(left, &ctx);
    let rv = reify_expr::eval_expr(right, &ctx);
    let numeric = lv.as_f64().zip(rv.as_f64());
    match (comparison_verdict(op, &lv, &rv), numeric) {
        (LeafVerdict::Undecidable, _) => 1.0,
        (_, Some((l, r))) if op == BinOp::Eq => {
            let d = l - r;
            if d.abs() < 1e-15 { 0.0 } else { d.powi(2) }
        }
        (LeafVerdict::Satisfied { .. }, _) => 0.0,
        (LeafVerdict::Violated { magnitude }, Some(_)) if op != BinOp::Ne => {
            (magnitude + 1e-12).powi(2)
        }
        (LeafVerdict::Violated { .. }, _) => 1.0,
    }
}

/// Which way the penalty walk drives an expression: to hold, or to fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Aim {
    Hold,
    Fail,
}

impl Aim {
    fn flipped(self) -> Self {
        match self {
            Self::Hold => Self::Fail,
            Self::Fail => Self::Hold,
        }
    }

    fn is_met_by(self, truth: bool) -> bool {
        truth == (self == Self::Hold)
    }
}

/// The penalty one constraint expression adds to the Nelder-Mead cost: how
/// far it is from holding, by [`violation`].
fn constraint_violation(
    expr: &CompiledExpr,
    values: &ValueMap,
    functions: &[CompiledFunction],
    dispatch: Option<&dyn reify_ir::ComputeDispatch>,
) -> f64 {
    violation(expr, Aim::Hold, values, functions, dispatch)
}

/// How far `expr` is from meeting `aim`, 0 once it does: a polarity walk.
/// `!` flips the aim, and the connectives follow De Morgan, so an implication
/// costs what `!guard or body` costs, the smaller of the guard's release and
/// the body's residual. A comparison is costed by [`comparison_violation`],
/// under Fail as its complement. Anything else costs its evaluated truth.
///
/// At a guard's flip the release falls to the `(miss + 1e-12)²` floor every
/// violated order leaf carries, and it is 0 on the false side: continuous up
/// to the 1e-24 step that the floor leaves at the bound (as for every order
/// leaf), and not differentiable (a one-sided quadratic, with a min kink
/// where the two exits cost the same). A guard with no distance (`==`, a
/// Bool cell) releases by a fixed 1.0. Nelder-Mead needs no derivatives and
/// follows the slope to the nearer exit. As for any inequality, an objective
/// pushing across the flip parks the penalty minimiser just past it, where
/// acceptance rejects it (#6678's class). No trust-region path reads this
/// cost: `trust_region::solve` serves relate rows only.
fn violation(
    expr: &CompiledExpr,
    aim: Aim,
    values: &ValueMap,
    functions: &[CompiledFunction],
    dispatch: Option<&dyn reify_ir::ComputeDispatch>,
) -> f64 {
    if let Some((op, left, right)) = aimed_comparison(expr, aim) {
        return comparison_violation(op, left, right, values, functions, dispatch);
    }
    match &expr.kind {
        CompiledExprKind::UnOp {
            op: UnOp::Not,
            operand,
        } => violation(operand, aim.flipped(), values, functions, dispatch),
        CompiledExprKind::BinOp { op, left, right } => match KleeneOp::try_from(*op) {
            Ok(connective) => {
                connective_violation(connective, aim, left, right, values, functions, dispatch)
            }
            Err(_) => truth_violation(expr, aim, values, functions, dispatch),
        },
        _ => truth_violation(expr, aim, values, functions, dispatch),
    }
}

/// `left op right` driven to `aim`, by De Morgan: to hold, a conjunction
/// needs both sides (their sum) and a disjunction one (their min); to fail,
/// the roles swap. `a implies b` is `!a or b`.
fn connective_violation(
    op: KleeneOp,
    aim: Aim,
    left: &CompiledExpr,
    right: &CompiledExpr,
    values: &ValueMap,
    functions: &[CompiledFunction],
    dispatch: Option<&dyn reify_ir::ComputeDispatch>,
) -> f64 {
    let side = |expr: &CompiledExpr, aim| violation(expr, aim, values, functions, dispatch);
    match (op, aim) {
        (KleeneOp::And, Aim::Hold) | (KleeneOp::Or, Aim::Fail) => {
            side(left, aim) + side(right, aim)
        }
        (KleeneOp::Or, Aim::Hold) | (KleeneOp::And, Aim::Fail) => {
            side(left, aim).min(side(right, aim))
        }
        (KleeneOp::Implies, Aim::Hold) => side(left, Aim::Fail).min(side(right, Aim::Hold)),
        (KleeneOp::Implies, Aim::Fail) => side(left, Aim::Hold) + side(right, Aim::Fail),
    }
}

/// For `expr` one of the six comparisons, the comparison that meets `aim`
/// exactly where `expr` does: itself under Hold; under Fail its complement,
/// `==` and `!=` swapped, an order leaf's by [`InequalityLeaf::negated`].
/// `None` for anything else.
fn aimed_comparison(
    expr: &CompiledExpr,
    aim: Aim,
) -> Option<(BinOp, &CompiledExpr, &CompiledExpr)> {
    let CompiledExprKind::BinOp { op, left, right } = &expr.kind else {
        return None;
    };
    let (left, right) = (&**left, &**right);
    match (aim, op) {
        (Aim::Hold, BinOp::Gt | BinOp::Ge | BinOp::Lt | BinOp::Le | BinOp::Eq | BinOp::Ne) => {
            Some((*op, left, right))
        }
        (Aim::Hold, _) => None,
        (Aim::Fail, BinOp::Eq) => Some((BinOp::Ne, left, right)),
        (Aim::Fail, BinOp::Ne) => Some((BinOp::Eq, left, right)),
        (Aim::Fail, _) => InequalityLeaf::of(expr).map(|leaf| leaf.negated()),
    }
}

/// An expression with no comparison or connective to measure, costed by its
/// evaluated truth: 0 when it meets `aim`, 10.0 when Undef, 1.0 otherwise.
fn truth_violation(
    expr: &CompiledExpr,
    aim: Aim,
    values: &ValueMap,
    functions: &[CompiledFunction],
    dispatch: Option<&dyn reify_ir::ComputeDispatch>,
) -> f64 {
    match reify_expr::eval_expr(expr, &ctx_with(values, functions, dispatch)) {
        Value::Bool(truth) if aim.is_met_by(truth) => 0.0,
        Value::Undef => 10.0,
        _ => 1.0,
    }
}

/// The constraint set's [`leaf_verdicts`] at `values`, summarised: the set is
/// accepted only when every leaf is Satisfied.
// G-allow: solve-on-the-core κ₁ made it public for the real search's own arithmetic; no caller outside the crate until ο #11855
pub fn judge_constraints(
    constraints: &[(ConstraintNodeId, CompiledExpr)],
    values: &ValueMap,
    functions: &[CompiledFunction],
    dispatch: Option<&dyn reify_ir::ComputeDispatch>,
) -> ConstraintSetVerdict {
    ConstraintSetVerdict::of(&leaf_verdicts(constraints, values, functions, dispatch))
}

/// Compute the total violation across all constraints.
///
/// Returns the sum of squared violations. Zero means all constraints
/// are satisfied.
// G-allow: solve-on-the-core κ₁ made it public for the real search's own arithmetic; no caller outside the crate until ο #11855
pub fn compute_total_violation(
    constraints: &[(ConstraintNodeId, CompiledExpr)],
    values: &ValueMap,
    functions: &[CompiledFunction],
    dispatch: Option<&dyn reify_ir::ComputeDispatch>,
) -> f64 {
    constraints
        .iter()
        .map(|(_, expr)| constraint_violation(expr, values, functions, dispatch))
        .sum()
}

/// Collect one signed-slack expression per inequality leaf of `expr`'s `And`
/// conjunction: positive when the leaf is interior (satisfied with margin),
/// negative when violated. `Eq`, `Ne`, `Or` and other ops have no well-defined
/// signed interior slack and contribute nothing. The orientation is
/// [`InequalityLeaf::of`](crate::inequality::InequalityLeaf::of)'s.
// G-allow: solve-on-the-core κ₁ made it public for the real search's own arithmetic; no caller outside the crate until ο #11855
pub fn collect_slack_terms(expr: &CompiledExpr, slacks: &mut Vec<CompiledExpr>) {
    for_each_inequality_leaf(expr, |leaf| slacks.push(leaf.slack()));
}

#[cfg(test)]
mod tests {
    use reify_ir::ValueMap;

    #[test]
    fn compute_violation_satisfied_constraint() {
        use super::compute_total_violation;
        use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId};
        use reify_ir::{BinOp, CompiledExpr, Value};

        // thickness > 2mm, thickness = 5mm → satisfied, violation = 0
        let thickness_ref =
            CompiledExpr::value_ref(ValueCellId::new("Bracket", "thickness"), Type::length());
        let two_mm = CompiledExpr::literal(
            Value::Scalar {
                si_value: 0.002,
                dimension: DimensionVector::LENGTH,
            },
            Type::length(),
        );
        let expr = CompiledExpr::binop(BinOp::Gt, thickness_ref, two_mm, Type::Bool);

        let mut values = ValueMap::new();
        values.insert(
            ValueCellId::new("Bracket", "thickness"),
            Value::Scalar {
                si_value: 0.005,
                dimension: DimensionVector::LENGTH,
            },
        );

        let constraints = vec![(ConstraintNodeId::new("Bracket", 0), expr)];
        let violation = compute_total_violation(&constraints, &values, &[], None);
        assert!(
            violation.abs() < 1e-15,
            "satisfied constraint should have zero violation, got {}",
            violation
        );
    }

    #[test]
    fn compute_violation_violated_constraint() {
        use super::compute_total_violation;
        use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId};
        use reify_ir::{BinOp, CompiledExpr, Value};

        // thickness > 2mm, thickness = 1mm → violated
        let thickness_ref =
            CompiledExpr::value_ref(ValueCellId::new("Bracket", "thickness"), Type::length());
        let two_mm = CompiledExpr::literal(
            Value::Scalar {
                si_value: 0.002,
                dimension: DimensionVector::LENGTH,
            },
            Type::length(),
        );
        let expr = CompiledExpr::binop(BinOp::Gt, thickness_ref, two_mm, Type::Bool);

        let mut values = ValueMap::new();
        values.insert(
            ValueCellId::new("Bracket", "thickness"),
            Value::Scalar {
                si_value: 0.001,
                dimension: DimensionVector::LENGTH,
            },
        );

        let constraints = vec![(ConstraintNodeId::new("Bracket", 0), expr)];
        let violation = compute_total_violation(&constraints, &values, &[], None);
        assert!(
            violation > 0.0,
            "violated constraint should have positive violation"
        );
    }

    #[test]
    fn compute_violation_multiple_constraints() {
        use super::compute_total_violation;
        use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId};
        use reify_ir::{BinOp, CompiledExpr, Value};

        // constraint 1: thickness > 2mm (satisfied, thickness=5mm)
        let thickness_ref =
            CompiledExpr::value_ref(ValueCellId::new("Bracket", "thickness"), Type::length());
        let two_mm = CompiledExpr::literal(
            Value::Scalar {
                si_value: 0.002,
                dimension: DimensionVector::LENGTH,
            },
            Type::length(),
        );
        let expr1 = CompiledExpr::binop(BinOp::Gt, thickness_ref, two_mm, Type::Bool);

        // constraint 2: width > 100mm (violated, width=80mm)
        let width_ref =
            CompiledExpr::value_ref(ValueCellId::new("Bracket", "width"), Type::length());
        let hundred_mm = CompiledExpr::literal(
            Value::Scalar {
                si_value: 0.100,
                dimension: DimensionVector::LENGTH,
            },
            Type::length(),
        );
        let expr2 = CompiledExpr::binop(BinOp::Gt, width_ref, hundred_mm, Type::Bool);

        let mut values = ValueMap::new();
        values.insert(
            ValueCellId::new("Bracket", "thickness"),
            Value::Scalar {
                si_value: 0.005,
                dimension: DimensionVector::LENGTH,
            },
        );
        values.insert(
            ValueCellId::new("Bracket", "width"),
            Value::Scalar {
                si_value: 0.080,
                dimension: DimensionVector::LENGTH,
            },
        );

        let constraints = vec![
            (ConstraintNodeId::new("Bracket", 0), expr1),
            (ConstraintNodeId::new("Bracket", 1), expr2),
        ];
        let violation = compute_total_violation(&constraints, &values, &[], None);
        // Only the violated constraint contributes
        assert!(
            violation > 0.0,
            "should have positive violation from width constraint"
        );
    }

    /// Expression and value builders shared by the verdict and the
    /// implication tests: Length cells of the entity `P`, one row per expr.
    mod build {
        use reify_core::{ConstraintNodeId, DimensionVector, Type, ValueCellId};
        use reify_ir::{BinOp, CompiledExpr, UnOp, Value, ValueMap};

        pub(super) fn length(si_value: f64) -> Value {
            Value::Scalar {
                si_value,
                dimension: DimensionVector::LENGTH,
            }
        }

        pub(super) fn lit(value: Value) -> CompiledExpr {
            let ty = value.infer_type();
            CompiledExpr::literal(value, ty)
        }

        pub(super) fn len_lit(si_value: f64) -> CompiledExpr {
            lit(length(si_value))
        }

        pub(super) fn cell(member: &str) -> CompiledExpr {
            CompiledExpr::value_ref(ValueCellId::new("P", member), Type::length())
        }

        pub(super) fn cmp(op: BinOp, left: CompiledExpr, right: CompiledExpr) -> CompiledExpr {
            CompiledExpr::binop(op, left, right, Type::Bool)
        }

        pub(super) fn or(left: CompiledExpr, right: CompiledExpr) -> CompiledExpr {
            cmp(BinOp::Or, left, right)
        }

        pub(super) fn and(left: CompiledExpr, right: CompiledExpr) -> CompiledExpr {
            cmp(BinOp::And, left, right)
        }

        pub(super) fn not(operand: CompiledExpr) -> CompiledExpr {
            CompiledExpr::unop(UnOp::Not, operand, Type::Bool)
        }

        pub(super) fn rows(exprs: Vec<CompiledExpr>) -> Vec<(ConstraintNodeId, CompiledExpr)> {
            exprs
                .into_iter()
                .zip(0..)
                .map(|(expr, index)| (ConstraintNodeId::new("P", index), expr))
                .collect()
        }

        pub(super) fn cells(entries: &[(&str, Value)]) -> ValueMap {
            let mut values = ValueMap::new();
            for (member, value) in entries {
                values.insert(ValueCellId::new("P", *member), value.clone());
            }
            values
        }
    }

    /// The penalty cost of an implication and of a negation, read through
    /// `compute_total_violation`: `x > 1m` guards `y >= 8m`.
    mod implication {
        use reify_ir::{BinOp, CompiledExpr, Value, ValueMap};

        use super::super::compute_total_violation;
        use super::build::{and, cell, cells, cmp, len_lit, length, lit, not, or, rows};

        fn implies(guard: CompiledExpr, body: CompiledExpr) -> CompiledExpr {
            cmp(BinOp::Implies, guard, body)
        }

        fn x_above_1m() -> CompiledExpr {
            cmp(BinOp::Gt, cell("x"), len_lit(1.0))
        }

        fn x_at_most_1m() -> CompiledExpr {
            cmp(BinOp::Le, cell("x"), len_lit(1.0))
        }

        fn y_at_least_8m() -> CompiledExpr {
            cmp(BinOp::Ge, cell("y"), len_lit(8.0))
        }

        fn at(x: f64, y: f64) -> ValueMap {
            cells(&[("x", length(x)), ("y", length(y))])
        }

        fn cost(expr: CompiledExpr, values: &ValueMap) -> f64 {
            compute_total_violation(&rows(vec![expr]), values, &[], None)
        }

        /// Guard false; guard true with the body met; guard true with the
        /// release nearer; guard true with the body nearer; a NaN guard.
        fn grid() -> Vec<(&'static str, ValueMap)> {
            vec![
                ("guard false", at(0.5, 5.0)),
                ("body met", at(3.0, 9.0)),
                ("release nearer", at(1.001, 5.0)),
                ("body nearer", at(100.0, 7.9)),
                ("NaN x", at(f64::NAN, 5.0)),
            ]
        }

        /// Exact: the release of `x > 1m` is `1m >= x`, which misses by the
        /// same `|l − r|` as `x <= 1m` and decides the same truth.
        #[test]
        fn an_implication_costs_what_its_disjunction_costs() {
            for (label, values) in grid() {
                assert_eq!(
                    cost(implies(x_above_1m(), y_at_least_8m()), &values),
                    cost(or(x_at_most_1m(), y_at_least_8m()), &values),
                    "{label}"
                );
            }
        }

        #[test]
        fn a_guard_far_from_flipping_leaves_the_body_residual() {
            let values = at(100.0, 5.0);
            assert_eq!(
                cost(implies(x_above_1m(), y_at_least_8m()), &values),
                cost(y_at_least_8m(), &values)
            );
        }

        #[test]
        fn the_residual_falls_continuously_to_zero_as_the_guard_flips() {
            let mut previous = f64::INFINITY;
            for delta in [1e-1, 1e-4, 1e-8] {
                let values = at(1.0 + delta, 5.0);
                let residual = cost(implies(x_above_1m(), y_at_least_8m()), &values);
                assert_eq!(
                    residual,
                    cost(x_at_most_1m(), &values),
                    "δ = {delta:e}: the release is the nearer exit"
                );
                assert!(
                    residual < previous,
                    "δ = {delta:e}: {residual:e} must fall below {previous:e}"
                );
                previous = residual;
            }
            assert!(previous < 1e-15, "δ = 1e-8: {previous:e}");
            assert_eq!(
                cost(implies(x_above_1m(), y_at_least_8m()), &at(1.0, 5.0)),
                0.0,
                "at x = 1m the guard is false"
            );
        }

        #[test]
        fn a_negation_costs_what_its_complement_costs() {
            let x_equals_1m = || cmp(BinOp::Eq, cell("x"), len_lit(1.0));
            let x_unequal_1m = || cmp(BinOp::Ne, cell("x"), len_lit(1.0));
            for x in [0.5, 1.0, 1.5] {
                let values = at(x, 5.0);
                assert_eq!(
                    cost(not(x_above_1m()), &values),
                    cost(x_at_most_1m(), &values),
                    "!(x > 1m) at x = {x} m"
                );
                assert_eq!(
                    cost(not(x_equals_1m()), &values),
                    cost(x_unequal_1m(), &values),
                    "!(x == 1m) at x = {x} m"
                );
                assert_eq!(
                    cost(not(x_unequal_1m()), &values),
                    cost(x_equals_1m(), &values),
                    "!(x != 1m) at x = {x} m"
                );
            }
            for (label, values) in grid() {
                assert_eq!(
                    cost(implies(not(x_above_1m()), y_at_least_8m()), &values),
                    cost(or(x_above_1m(), y_at_least_8m()), &values),
                    "the else-arm shape, {label}"
                );
            }
        }

        /// A negated connective costs what its De Morgan dual over the
        /// sides' complements costs: `and` becomes `or`, `or` becomes `and`,
        /// and `guard implies body` becomes `guard and !body`.
        #[test]
        fn a_negated_connective_costs_what_its_de_morgan_dual_costs() {
            let y_below_8m = || cmp(BinOp::Lt, cell("y"), len_lit(8.0));
            for (label, values) in grid() {
                assert_eq!(
                    cost(not(and(x_above_1m(), y_at_least_8m())), &values),
                    cost(or(x_at_most_1m(), y_below_8m()), &values),
                    "!(x > 1m and y >= 8m), {label}"
                );
                assert_eq!(
                    cost(not(or(x_above_1m(), y_at_least_8m())), &values),
                    cost(and(x_at_most_1m(), y_below_8m()), &values),
                    "!(x > 1m or y >= 8m), {label}"
                );
                assert_eq!(
                    cost(not(implies(x_above_1m(), y_at_least_8m())), &values),
                    cost(and(x_above_1m(), y_below_8m()), &values),
                    "!(x > 1m implies y >= 8m), {label}"
                );
            }
        }

        /// The shapes the cost handled before implications had a residual,
        /// each at its closed form: a violated order leaf `(|l − r| + 1e-12)²`,
        /// `==` `(l − r)²`, a violated `!=` 1.0, `and` the sum and `or` the
        /// min of their sides, a false row 1.0, an Undef row 10.0, a NaN
        /// comparison 1.0.
        #[test]
        fn unguarded_residuals_keep_their_closed_forms() {
            let values = at(0.5, 5.0);
            let x_short = ((0.5f64 - 1.0).abs() + 1e-12).powi(2);
            let y_short = ((5.0f64 - 8.0).abs() + 1e-12).powi(2);
            for (label, expr, values, expected) in [
                ("x > 1m violated", x_above_1m(), values.clone(), x_short),
                ("y >= 8m violated", y_at_least_8m(), values.clone(), y_short),
                ("x <= 1m satisfied", x_at_most_1m(), values.clone(), 0.0),
                (
                    "x == 1m at 1.5 m",
                    cmp(BinOp::Eq, cell("x"), len_lit(1.0)),
                    at(1.5, 5.0),
                    (1.5f64 - 1.0).powi(2),
                ),
                (
                    "x != 1m at 1 m",
                    cmp(BinOp::Ne, cell("x"), len_lit(1.0)),
                    at(1.0, 5.0),
                    1.0,
                ),
                (
                    "x > 1m and y >= 8m",
                    and(x_above_1m(), y_at_least_8m()),
                    values.clone(),
                    x_short + y_short,
                ),
                (
                    "x > 1m or y >= 8m",
                    or(x_above_1m(), y_at_least_8m()),
                    values.clone(),
                    x_short.min(y_short),
                ),
                ("a false row", lit(Value::Bool(false)), values.clone(), 1.0),
                ("an Undef row", lit(Value::Undef), values.clone(), 10.0),
                ("x > 1m at NaN", x_above_1m(), at(f64::NAN, 5.0), 1.0),
            ] {
                assert_eq!(cost(expr, &values), expected, "{label}");
            }
        }
    }

    mod verdicts {
        use reify_core::{DimensionVector, Type, ValueCellId};
        use reify_expr::kleene::{KleeneOp, kleene_not};
        use reify_ir::{BinOp, CompiledExpr, CompiledExprKind, Value, ValueMap};

        use super::super::{LeafVerdict, judge_constraints, leaf_verdicts};
        use super::build::{and, cell, cells, cmp, len_lit, length, lit, not, or, rows};
        use crate::trial::ctx_with;

        const ONE_MM: f64 = 1e-3;

        fn real(si_value: f64) -> Value {
            Value::Scalar {
                si_value,
                dimension: DimensionVector::DIMENSIONLESS,
            }
        }

        fn x() -> CompiledExpr {
            cell("x")
        }

        fn mode_type() -> Type {
            reify_test_support::test_enum_type("Mode")
        }

        fn mode() -> CompiledExpr {
            CompiledExpr::value_ref(ValueCellId::new("P", "mode"), mode_type())
        }

        fn mode_lit(variant: &str) -> CompiledExpr {
            CompiledExpr::literal(Value::enum_unit("Mode", variant), mode_type())
        }

        fn at_x(si_value: f64) -> ValueMap {
            cells(&[("x", length(si_value))])
        }

        fn verdicts_of(exprs: Vec<CompiledExpr>, values: &ValueMap) -> Vec<LeafVerdict> {
            leaf_verdicts(&rows(exprs), values, &[], None)
        }

        fn verdict_of(expr: CompiledExpr, values: &ValueMap) -> LeafVerdict {
            let verdicts = verdicts_of(vec![expr], values);
            assert_eq!(verdicts.len(), 1, "one leaf, one verdict: {verdicts:?}");
            verdicts[0]
        }

        fn is_accepted(expr: CompiledExpr, values: &ValueMap) -> bool {
            judge_constraints(&rows(vec![expr]), values, &[], None).is_accepted()
        }

        fn violated_by(verdict: LeafVerdict) -> f64 {
            match verdict {
                LeafVerdict::Violated { magnitude } => magnitude,
                other => panic!("expected Violated; got {other:?}"),
            }
        }

        /// Every comparison leaf the verdict tests below judge, with the
        /// values it is judged at.
        fn comparison_cases() -> Vec<(&'static str, CompiledExpr, ValueMap)> {
            let p_q = cells(&[("p", length(0.01)), ("q", length(0.0100005))]);
            vec![
                (
                    "x > 1mm at 1mm",
                    cmp(BinOp::Gt, x(), len_lit(ONE_MM)),
                    at_x(ONE_MM),
                ),
                (
                    "x >= 1mm at 1mm - 1e-15 m",
                    cmp(BinOp::Ge, x(), len_lit(ONE_MM)),
                    at_x(ONE_MM - 1e-15),
                ),
                (
                    "x >= 1mm at 1mm",
                    cmp(BinOp::Ge, x(), len_lit(ONE_MM)),
                    at_x(ONE_MM),
                ),
                (
                    "x > 1mm one ulp above 1mm",
                    cmp(BinOp::Gt, x(), len_lit(ONE_MM)),
                    at_x(ONE_MM.next_up()),
                ),
                (
                    "x > 1mm at NaN",
                    cmp(BinOp::Gt, x(), len_lit(ONE_MM)),
                    at_x(f64::NAN),
                ),
                (
                    "NaN m == 10mm",
                    cmp(BinOp::Eq, len_lit(f64::NAN), len_lit(0.01)),
                    ValueMap::new(),
                ),
                (
                    "undef > undef",
                    cmp(BinOp::Gt, lit(Value::Undef), lit(Value::Undef)),
                    ValueMap::new(),
                ),
                (
                    "x == 1mm with x undef",
                    cmp(BinOp::Eq, x(), len_lit(ONE_MM)),
                    cells(&[("x", Value::Undef)]),
                ),
                (
                    "1.9999999 m > 2 m",
                    cmp(BinOp::Gt, len_lit(1.9999999), len_lit(2.0)),
                    ValueMap::new(),
                ),
                (
                    "2 m >= 2 m",
                    cmp(BinOp::Ge, len_lit(2.0), len_lit(2.0)),
                    ValueMap::new(),
                ),
                (
                    "10mm < 5mm",
                    cmp(BinOp::Lt, len_lit(0.010), len_lit(0.005)),
                    ValueMap::new(),
                ),
                (
                    "3mm <= 5mm",
                    cmp(BinOp::Le, len_lit(0.003), len_lit(0.005)),
                    ValueMap::new(),
                ),
                (
                    "1 == 1.000001",
                    cmp(BinOp::Eq, lit(real(1.0)), lit(real(1.000001))),
                    ValueMap::new(),
                ),
                (
                    "p == q 5e-7 m apart",
                    cmp(BinOp::Eq, cell("p"), cell("q")),
                    p_q,
                ),
                (
                    "x != 1mm at 1mm",
                    cmp(BinOp::Ne, x(), len_lit(ONE_MM)),
                    at_x(ONE_MM),
                ),
                (
                    "x != 1mm at 2mm",
                    cmp(BinOp::Ne, x(), len_lit(ONE_MM)),
                    at_x(2.0 * ONE_MM),
                ),
                (
                    "x != 1mm at NaN",
                    cmp(BinOp::Ne, x(), len_lit(ONE_MM)),
                    at_x(f64::NAN),
                ),
                (
                    "\"a\" == \"b\"",
                    cmp(
                        BinOp::Eq,
                        lit(Value::String("a".into())),
                        lit(Value::String("b".into())),
                    ),
                    ValueMap::new(),
                ),
                (
                    "mode == Mode.A with mode undef",
                    cmp(BinOp::Eq, mode(), mode_lit("A")),
                    cells(&[("mode", Value::Undef)]),
                ),
                (
                    "mode != Mode.A with mode undef",
                    cmp(BinOp::Ne, mode(), mode_lit("A")),
                    cells(&[("mode", Value::Undef)]),
                ),
            ]
        }

        /// The nearest value `x > 1mm` accepts is one step above 1mm, so that
        /// step is the miss an Infeasible report quotes, never a zero.
        #[test]
        fn a_strict_leaf_at_its_bound_misses_by_one_step_and_is_rejected() {
            let one_step = ONE_MM.next_up() - ONE_MM;
            for (label, op) in [("x > 1mm", BinOp::Gt), ("x < 1mm", BinOp::Lt)] {
                let at_bound = || cmp(op, x(), len_lit(ONE_MM));
                assert_eq!(
                    verdict_of(at_bound(), &at_x(ONE_MM)),
                    LeafVerdict::Violated {
                        magnitude: one_step
                    },
                    "{label} at 1mm"
                );
                let verdict = judge_constraints(&rows(vec![at_bound()]), &at_x(ONE_MM), &[], None);
                assert_eq!(verdict.rejected, Some(one_step), "{label} at 1mm");
            }
        }

        #[test]
        fn an_order_leaf_has_no_acceptance_slack() {
            let ge = || cmp(BinOp::Ge, x(), len_lit(ONE_MM));
            let just_below = at_x(ONE_MM - 1e-15);
            assert!(matches!(
                verdict_of(ge(), &just_below),
                LeafVerdict::Violated { .. }
            ));
            assert!(!is_accepted(ge(), &just_below));
        }

        #[test]
        fn an_order_leaf_that_holds_exactly_is_satisfied() {
            for (label, expr, values) in [
                (
                    "x >= 1mm at 1mm",
                    cmp(BinOp::Ge, x(), len_lit(ONE_MM)),
                    at_x(ONE_MM),
                ),
                (
                    "x > 1mm one ulp above",
                    cmp(BinOp::Gt, x(), len_lit(ONE_MM)),
                    at_x(ONE_MM.next_up()),
                ),
                (
                    "2 m >= 2 m",
                    cmp(BinOp::Ge, len_lit(2.0), len_lit(2.0)),
                    ValueMap::new(),
                ),
                (
                    "3mm <= 5mm",
                    cmp(BinOp::Le, len_lit(0.003), len_lit(0.005)),
                    ValueMap::new(),
                ),
            ] {
                assert_eq!(
                    verdict_of(expr.clone(), &values),
                    LeafVerdict::Satisfied { residual: 0.0 },
                    "{label}"
                );
                let residual = judge_constraints(&rows(vec![expr]), &values, &[], None);
                assert!(residual.is_converged(), "{label}: {residual:?}");
            }
        }

        /// Gt violated 1e-7, read from literals and from a cell, and Lt 5e-3:
        /// a violated order leaf misses by `|l − r|`.
        #[test]
        fn a_violated_order_leaf_misses_by_its_distance() {
            let gt_literals = cmp(BinOp::Gt, len_lit(1.9999999), len_lit(2.0));
            let gt_cell = cmp(BinOp::Gt, cell("t"), len_lit(2.0));
            let t = cells(&[("t", length(1.9999999))]);
            let lt = cmp(BinOp::Lt, len_lit(0.010), len_lit(0.005));
            for (label, expr, values, expected, tol) in [
                (
                    "1.9999999 m > 2 m",
                    gt_literals,
                    ValueMap::new(),
                    1e-7,
                    1e-12,
                ),
                ("t > 2 m at 1.9999999 m", gt_cell, t, 1e-7, 1e-12),
                ("10mm < 5mm", lt, ValueMap::new(), 0.005, 1e-15),
            ] {
                let magnitude = violated_by(verdict_of(expr, &values));
                assert!(
                    (magnitude - expected).abs() < tol,
                    "{label}: violated by {magnitude:e}, expected {expected:e}"
                );
            }
        }

        /// An equality leaf follows the toleranced `==` verdict (#6653) and
        /// carries `|l − r|` either way: a satisfied near miss is accepted but
        /// not converged, so the early exit stays tight.
        #[test]
        fn an_equality_leaf_carries_its_distance_whether_satisfied_or_violated() {
            let miss = verdict_of(
                cmp(BinOp::Eq, lit(real(1.0)), lit(real(1.000001))),
                &ValueMap::new(),
            );
            assert!(
                (violated_by(miss) - 1e-6).abs() < 1e-12,
                "1 == 1.000001 misses by 1e-6; got {miss:?}"
            );

            let near = || cmp(BinOp::Eq, cell("p"), cell("q"));
            let p_q = cells(&[("p", length(0.01)), ("q", length(0.0100005))]);
            let LeafVerdict::Satisfied { residual } = verdict_of(near(), &p_q) else {
                panic!("p == q 5e-7 m apart is within the Length floor");
            };
            assert!((residual - 5e-7).abs() < 1e-12, "residual {residual:e}");
            let row = judge_constraints(&rows(vec![near()]), &p_q, &[], None);
            assert!(row.is_accepted() && !row.is_converged(), "{row:?}");
        }

        /// `!=` and comparisons of non-numeric operands have no distance: a
        /// false verdict is violated by a fixed 1.0.
        #[test]
        fn a_violated_leaf_without_a_distance_misses_by_one() {
            let strings = cmp(
                BinOp::Eq,
                lit(Value::String("a".into())),
                lit(Value::String("b".into())),
            );
            for (label, expr, values) in [
                (
                    "x != 1mm at 1mm",
                    cmp(BinOp::Ne, x(), len_lit(ONE_MM)),
                    at_x(ONE_MM),
                ),
                ("\"a\" == \"b\"", strings, ValueMap::new()),
            ] {
                assert_eq!(
                    verdict_of(expr, &values),
                    LeafVerdict::Violated { magnitude: 1.0 },
                    "{label}"
                );
            }
            assert_eq!(
                verdict_of(cmp(BinOp::Ne, x(), len_lit(ONE_MM)), &at_x(2.0 * ONE_MM)),
                LeafVerdict::Satisfied { residual: 0.0 }
            );
        }

        /// A NaN operand has no verdict: Undecidable, and rejected with a NaN
        /// residual that is kept, never folded away.
        #[test]
        fn a_nan_operand_is_undecidable_and_rejected() {
            let gt = || cmp(BinOp::Gt, x(), len_lit(ONE_MM));
            assert_eq!(verdict_of(gt(), &at_x(f64::NAN)), LeafVerdict::Undecidable);
            let residual = judge_constraints(&rows(vec![gt()]), &at_x(f64::NAN), &[], None);
            assert!(
                !residual.is_accepted() && residual.rejected.is_some_and(f64::is_nan),
                "{residual:?}"
            );
        }

        #[test]
        fn judge_constraints_keeps_a_nan_rejected_residual() {
            let nan_equality = cmp(BinOp::Eq, len_lit(f64::NAN), len_lit(0.01));
            let false_row = lit(Value::Bool(false));
            let values = ValueMap::new();
            assert_eq!(
                verdict_of(nan_equality.clone(), &values),
                LeafVerdict::Undecidable
            );
            for (label, constraints) in [
                ("NaN equality alone", vec![nan_equality.clone()]),
                (
                    "NaN equality beside a rejected row",
                    vec![nan_equality, false_row],
                ),
            ] {
                let res = judge_constraints(&rows(constraints), &values, &[], None);
                assert!(
                    res.rejected.is_some_and(f64::is_nan),
                    "{label}: the rejected residual must stay NaN, got {res:?}"
                );
            }
        }

        /// Deliberate change: an Undef row was rejected at 10.0 and a
        /// non-numeric comparison at 1.0; both are now Undecidable.
        #[test]
        fn undef_operands_and_an_undef_row_are_undecidable() {
            for (label, expr, values) in [
                (
                    "undef > undef",
                    cmp(BinOp::Gt, lit(Value::Undef), lit(Value::Undef)),
                    ValueMap::new(),
                ),
                (
                    "x == 1mm with x undef",
                    cmp(BinOp::Eq, x(), len_lit(ONE_MM)),
                    cells(&[("x", Value::Undef)]),
                ),
                (
                    "mode == Mode.A with mode undef",
                    cmp(BinOp::Eq, mode(), mode_lit("A")),
                    cells(&[("mode", Value::Undef)]),
                ),
                (
                    "mode != Mode.A with mode undef",
                    cmp(BinOp::Ne, mode(), mode_lit("A")),
                    cells(&[("mode", Value::Undef)]),
                ),
                ("an undef literal row", lit(Value::Undef), ValueMap::new()),
            ] {
                assert_eq!(
                    verdict_of(expr.clone(), &values),
                    LeafVerdict::Undecidable,
                    "{label}"
                );
                assert!(!is_accepted(expr, &values), "{label}");
            }
        }

        /// Defect explore:20261206T001352:1: an Undef Enum operand leaves
        /// undecided every leaf it reaches, as the checker leaves it Undef,
        /// so a connective around it cannot be accepted at an `x` that fails
        /// `x > 5mm`. At an `x` that passes it, Kleene absorption decides the
        /// connective true without the Enum side, for the checker and the
        /// solver alike: the Undef guard decides nothing on its own.
        #[test]
        fn an_undef_enum_operand_decides_no_leaf_it_reaches() {
            let x_above_5mm = || cmp(BinOp::Gt, x(), len_lit(5.0 * ONE_MM));
            let connectives = [
                (
                    "mode != Mode.Off or x > 5mm",
                    or(cmp(BinOp::Ne, mode(), mode_lit("Off")), x_above_5mm()),
                ),
                (
                    "mode == Mode.A implies x > 5mm",
                    cmp(
                        BinOp::Implies,
                        cmp(BinOp::Eq, mode(), mode_lit("A")),
                        x_above_5mm(),
                    ),
                ),
            ];
            for (x_mm, checker, verdict, accepted) in [
                (1.0, Value::Undef, LeafVerdict::Undecidable, false),
                (
                    6.0,
                    Value::Bool(true),
                    LeafVerdict::Satisfied { residual: 0.0 },
                    true,
                ),
            ] {
                let values = cells(&[("mode", Value::Undef), ("x", length(x_mm * ONE_MM))]);
                for (label, leaf) in &connectives {
                    let label = format!("{label} at x = {x_mm}mm");
                    assert_eq!(
                        reify_expr::eval_expr(leaf, &ctx_with(&values, &[], None)),
                        checker,
                        "{label}: the checker"
                    );
                    assert_eq!(verdict_of(leaf.clone(), &values), verdict, "{label}");
                    assert_eq!(is_accepted(leaf.clone(), &values), accepted, "{label}");
                }
            }
        }

        #[test]
        fn bool_literal_rows_are_judged_by_their_value() {
            let values = ValueMap::new();
            assert_eq!(
                verdict_of(lit(Value::Bool(true)), &values),
                LeafVerdict::Satisfied { residual: 0.0 }
            );
            assert_eq!(
                verdict_of(lit(Value::Bool(false)), &values),
                LeafVerdict::Violated { magnitude: 1.0 }
            );
            assert_eq!(
                verdict_of(lit(Value::Undef), &values),
                LeafVerdict::Undecidable
            );
        }

        /// Inside one leaf, `Or` and `And` fold with Kleene semantics: a
        /// Satisfied side decides an `Or`, a Violated side decides an `And`,
        /// and an Undecidable side otherwise leaves the leaf Undecidable.
        #[test]
        fn or_and_and_inside_a_leaf_fold_with_kleene_semantics() {
            let at = at_x(1.5 * ONE_MM);
            let above = |mm: f64| cmp(BinOp::Gt, x(), len_lit(mm * ONE_MM));
            let above_nan = || cmp(BinOp::Gt, x(), len_lit(f64::NAN));

            assert_eq!(
                verdict_of(or(above(2.0), above(1.0)), &at),
                LeafVerdict::Satisfied { residual: 0.0 },
                "Or(Violated, Satisfied)"
            );
            assert_eq!(
                verdict_of(or(above(2.0), above_nan()), &at),
                LeafVerdict::Undecidable,
                "Or(Violated, Undecidable)"
            );
            let magnitude = violated_by(verdict_of(
                or(and(above(2.0), above_nan()), above(3.0)),
                &at,
            ));
            assert!(
                (magnitude - 0.5 * ONE_MM).abs() < 1e-15,
                "Or(And(Violated 0.5mm, Undecidable), Violated 1.5mm) is Violated by the \
                 smaller miss; got {magnitude:e}"
            );
        }

        /// An `Or`'s miss is its closer side's: `r <= 10mm or r <= 9mm` at
        /// 10.000001 mm misses by 1e-9, the figure
        /// `infeasible_report_names_the_worst_rejected_row_not_an_accepted_near_miss`
        /// quotes.
        #[test]
        fn an_or_is_violated_by_its_smallest_miss() {
            let below = |mm: f64| cmp(BinOp::Le, cell("r"), len_lit(mm * ONE_MM));
            let r = cells(&[("r", length(0.010000001))]);
            let magnitude = violated_by(verdict_of(or(below(10.0), below(9.0)), &r));
            assert!((magnitude - 1e-9).abs() < 1e-15, "got {magnitude:e}");

            let x_y = cells(&[("x", length(1.999)), ("y", length(2.0))]);
            let either = or(
                cmp(BinOp::Gt, x(), len_lit(2.0)),
                cmp(BinOp::Gt, cell("y"), len_lit(1.0)),
            );
            assert_eq!(
                verdict_of(either, &x_y),
                LeafVerdict::Satisfied { residual: 0.0 },
                "an Or with one satisfied side"
            );
        }

        #[test]
        fn one_verdict_per_top_level_leaf_conjunct_in_order() {
            let a = cmp(BinOp::Ge, x(), len_lit(ONE_MM));
            let b = cmp(BinOp::Gt, x(), len_lit(2.0 * ONE_MM));
            let c = cmp(BinOp::Gt, x(), len_lit(f64::NAN));
            let verdicts = verdicts_of(vec![and(a, b), c], &at_x(1.5 * ONE_MM));
            assert_eq!(
                verdicts.len(),
                3,
                "`a ∧ b` then `c` is three leaves: {verdicts:?}"
            );
            assert_eq!(verdicts[0], LeafVerdict::Satisfied { residual: 0.0 });
            assert!(matches!(verdicts[1], LeafVerdict::Violated { .. }));
            assert_eq!(verdicts[2], LeafVerdict::Undecidable);
        }

        /// Ports the And-split worst (1e-5) and the per-row worst (1e-5).
        #[test]
        fn the_rejected_residual_is_the_worst_violated_leaf() {
            let x_y = cells(&[("x", length(1.9999999)), ("y", length(0.99999))]);
            let and_row = and(
                cmp(BinOp::Gt, x(), len_lit(2.0)),
                cmp(BinOp::Gt, cell("y"), len_lit(1.0)),
            );
            let three_rows = vec![
                cmp(BinOp::Gt, x(), len_lit(1.0)),
                cmp(BinOp::Gt, x(), len_lit(2.0000001)),
                cmp(BinOp::Gt, x(), len_lit(2.00001)),
            ];
            for (label, constraints, values) in [
                ("x > 2 ∧ y > 1", vec![and_row], x_y),
                ("three rows at x = 2", three_rows, at_x(2.0)),
            ] {
                let res = judge_constraints(&rows(constraints), &values, &[], None);
                let rejected = res.rejected.expect("a violated leaf is rejected");
                assert!(
                    (rejected - 1e-5).abs() < 1e-10,
                    "{label}: worst {rejected:e}"
                );
            }
        }

        #[test]
        fn a_satisfied_or_empty_set_is_accepted_and_converged() {
            for (label, constraints, values) in [
                (
                    "x > 1 m at 5 m",
                    vec![cmp(BinOp::Gt, x(), len_lit(1.0))],
                    at_x(5.0),
                ),
                ("no constraints", vec![], ValueMap::new()),
            ] {
                let res = judge_constraints(&rows(constraints), &values, &[], None);
                assert!(
                    res.is_accepted() && res.is_converged() && res.rejected.is_none(),
                    "{label}: {res:?}"
                );
            }
        }

        fn has_a_nan_operand(expr: &CompiledExpr, values: &ValueMap) -> bool {
            let CompiledExprKind::BinOp { left, right, .. } = &expr.kind else {
                panic!("a comparison case is a BinOp: {expr:?}");
            };
            let ctx = ctx_with(values, &[], None);
            [left, right].into_iter().any(|side| {
                reify_expr::eval_expr(side, &ctx)
                    .as_f64()
                    .is_some_and(f64::is_nan)
            })
        }

        /// The acceptance verdict IS the checker's, one way: a comparison leaf
        /// is Satisfied only where `reify_expr::eval_expr` evaluates it true.
        /// The converse holds except on a NaN operand, which is Undecidable
        /// even where the checker evaluates its comparison true.
        #[test]
        fn a_comparison_verdict_is_the_evaluators_except_on_a_nan_operand() {
            for (label, expr, values) in comparison_cases() {
                let verdict = verdict_of(expr.clone(), &values);
                let satisfied = matches!(verdict, LeafVerdict::Satisfied { .. });
                let checker = reify_expr::eval_expr(&expr, &ctx_with(&values, &[], None));
                if has_a_nan_operand(&expr, &values) {
                    assert_eq!(verdict, LeafVerdict::Undecidable, "{label}");
                } else {
                    assert_eq!(
                        satisfied,
                        checker == Value::Bool(true),
                        "{label}: the checker evaluates {checker:?}"
                    );
                }
            }
        }

        /// The one-way exception is real: the checker accepts `x != 1mm` at
        /// x = NaN, and the solver does not.
        #[test]
        fn a_nan_inequality_is_undecidable_though_the_evaluator_accepts_it() {
            let ne = cmp(BinOp::Ne, x(), len_lit(ONE_MM));
            let at_nan = at_x(f64::NAN);
            assert_eq!(
                reify_expr::eval_expr(&ne, &ctx_with(&at_nan, &[], None)),
                Value::Bool(true)
            );
            assert_eq!(verdict_of(ne.clone(), &at_nan), LeafVerdict::Undecidable);
            assert!(!is_accepted(ne, &at_nan));
        }

        /// `a implies b` and `!a` fold by the evaluator's own Kleene tables,
        /// so a NaN operand they wrap leaves them undecided where it decides
        /// them, though the checker evaluates them true.
        #[test]
        fn implies_and_not_inside_a_leaf_fold_with_kleene_semantics() {
            let at = at_x(1.5 * ONE_MM);
            let holds = || cmp(BinOp::Gt, x(), len_lit(ONE_MM));
            let fails = || cmp(BinOp::Gt, x(), len_lit(2.0 * ONE_MM));
            let undecided = || cmp(BinOp::Gt, x(), len_lit(f64::NAN));
            let sides = [holds, fails, undecided];
            for left in sides {
                for right in sides {
                    let expected = KleeneOp::Implies.apply(
                        verdict_of(left(), &at).truth(),
                        verdict_of(right(), &at).truth(),
                    );
                    let implication = cmp(BinOp::Implies, left(), right());
                    assert_eq!(
                        verdict_of(implication.clone(), &at).truth(),
                        expected,
                        "{implication:?}"
                    );
                }
                let negation = not(left());
                assert_eq!(
                    verdict_of(negation.clone(), &at).truth(),
                    kleene_not(verdict_of(left(), &at).truth()),
                    "{negation:?}"
                );
            }

            let checker =
                |expr: &CompiledExpr| reify_expr::eval_expr(expr, &ctx_with(&at, &[], None));
            for (label, expr) in [
                (
                    "(x > NaN m) implies (x > 2mm)",
                    cmp(BinOp::Implies, undecided(), fails()),
                ),
                ("!(x > NaN m)", not(undecided())),
            ] {
                assert_eq!(checker(&expr), Value::Bool(true), "{label}");
                assert_eq!(
                    verdict_of(expr.clone(), &at),
                    LeafVerdict::Undecidable,
                    "{label}"
                );
                assert!(!is_accepted(expr, &at), "{label}");
            }
        }

        /// An implication's number is that of `!a or b`: a held `==`
        /// consequent carries its residual, a failed one its miss.
        #[test]
        fn an_implication_carries_the_number_of_its_deciding_side() {
            let p_q = cells(&[
                ("x", length(1.5 * ONE_MM)),
                ("p", length(0.01)),
                ("q", length(0.0100005)),
            ]);
            let holds = || cmp(BinOp::Gt, x(), len_lit(ONE_MM));
            let near = || cmp(BinOp::Eq, cell("p"), cell("q"));
            let LeafVerdict::Satisfied { residual } =
                verdict_of(cmp(BinOp::Implies, holds(), near()), &p_q)
            else {
                panic!("a held antecedent and a held consequent");
            };
            assert!((residual - 5e-7).abs() < 1e-12, "residual {residual:e}");

            let below = cmp(BinOp::Lt, x(), len_lit(ONE_MM));
            let magnitude = violated_by(verdict_of(cmp(BinOp::Implies, holds(), below), &p_q));
            assert!(
                (magnitude - 0.5 * ONE_MM).abs() < 1e-15,
                "x < 1mm at 1.5mm misses by 0.5mm; got {magnitude:e}"
            );
        }
    }
}
