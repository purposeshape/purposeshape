//! The measure of a constraint (PRD solve-on-the-core 5.6, leaf ε₁
//! #11838): its unit looked through `let`s by the terms' rule
//! (`let_frame`) down its connective spine (`and`, `or`, `implies`, `not`,
//! parentheses) to its comparisons.
//!
//! A constraint has a measure only when every leaf of that spine is one of
//! the six comparisons with numeric sides (`Int`, or a scalar of any
//! dimension, `Real` included, by the compiled type). Any other leaf, a
//! `Bool` member or literal, a call, a quantifier, an `if`, a comparison of
//! enums or of `Bool`s, leaves the whole constraint with none: a partial
//! measure would let a search read a cost that ignores part of the
//! constraint.

use reify_core::Type;
use reify_ir::{BinOp, CompiledExprKind, UnOp};

use crate::let_frame::{self, LetFrame};
use crate::located_term::{Located, TermUnits};
use crate::search_reads::{Comparing, MeasureShape};
use crate::unit_id::UnitId;

/// The measure shape of the constraint whose unit is `unit`, standing in
/// `frame`; `None` where it is no combination of numeric comparisons. Its
/// comparisons are numbered in written (pre-order) order.
pub(crate) fn split(unit: UnitId, frame: LetFrame<'_>) -> Option<MeasureShape> {
    Split {
        frame,
        lets: Vec::new(),
    }
    .shape(Located::root(frame.units_of_own_unit(), unit))
}

struct Split<'d> {
    frame: LetFrame<'d>,
    /// The `let`s being looked through, so a ring of them ends.
    lets: Vec<(TermUnits, UnitId)>,
}

impl Split<'_> {
    fn shape(&mut self, at: Located) -> Option<MeasureShape> {
        let expr = at.expr(self.frame);
        match &expr.kind {
            CompiledExprKind::BinOp {
                op: op @ (BinOp::And | BinOp::Or | BinOp::Implies),
                ..
            } => {
                let left = Box::new(self.shape(at.child(0))?);
                let right = Box::new(self.shape(at.child(1))?);
                Some(match op {
                    BinOp::And => MeasureShape::And(left, right),
                    BinOp::Or => MeasureShape::Or(left, right),
                    _ => MeasureShape::Implies(left, right),
                })
            }
            CompiledExprKind::UnOp { op: UnOp::Not, .. } => {
                Some(MeasureShape::Not(Box::new(self.shape(at.child(0))?)))
            }
            CompiledExprKind::BinOp { op, left, right } => {
                let op = Comparing::of(*op)?;
                (is_numeric(&left.result_type) && is_numeric(&right.result_type)).then(|| {
                    MeasureShape::Comparison {
                        op,
                        left: at.child(0),
                        right: at.child(1),
                    }
                })
            }
            CompiledExprKind::ValueRef(id) => {
                let value = let_frame::let_read(self.frame, &at, id)?;
                let key = (value.units, value.unit);
                if self.lets.contains(&key) {
                    return None;
                }
                self.lets.push(key);
                let shape = self.shape(value);
                self.lets.pop();
                shape
            }
            _ => None,
        }
    }
}

/// Whether a value of type `ty` is a number a comparison's difference is
/// taken of: an `Int`, or a scalar of any dimension.
fn is_numeric(ty: &Type) -> bool {
    matches!(ty, Type::Int | Type::Scalar { .. })
}

#[cfg(test)]
mod tests;
