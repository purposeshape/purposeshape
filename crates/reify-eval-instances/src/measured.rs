//! What a constraint's measure answers (PRD solve-on-the-core 5.6 and
//! section 15 point 6, leaf ε₁ #11838): none, where the constraint is no
//! combination of numeric comparisons, or each comparison with both of its
//! sides, under the connectives exactly as written, with no fold.
//!
//! A comparison's difference and whether it holds follow from its sides:
//! whether it holds by the language's own comparison table
//! ([`reify_expr::eval_comparison`]), so an `==` holds within its tolerance
//! exactly as the verdict's does; and the state the whole measure implies
//! by the Kleene connectives ([`reify_expr::kleene`]), which is the
//! verdict's state on the same sides. How `or` or an implication folds
//! into a cost is each consumer's choice, so the tree keeps them.

use reify_core::DimensionVector;
use reify_eval_core::Hash128;
use reify_eval_source::{Comparing, MeasureShape};
use reify_expr::kleene::{KBool, kleene_and, kleene_implies, kleene_not, kleene_or};
use reify_ir::Value;

use crate::content::content_of;

/// A constraint's measure.
#[derive(Debug, Clone, PartialEq)]
pub enum Measured {
    /// The constraint is no combination of numeric comparisons.
    None,
    Of(MeasureTree),
}

/// A measure's comparisons under the connectives as written.
#[derive(Debug, Clone, PartialEq)]
pub enum MeasureTree {
    Comparison(Box<Comparison>),
    Not(Box<MeasureTree>),
    And(Box<MeasureTree>, Box<MeasureTree>),
    Or(Box<MeasureTree>, Box<MeasureTree>),
    Implies(Box<MeasureTree>, Box<MeasureTree>),
}

/// One comparison of a measure, with both of its sides as evaluated; a
/// side that has no value is undefined.
#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    pub op: Comparing,
    pub left: Value,
    pub right: Value,
}

impl Comparison {
    /// Its left side less its right: an `Int` of two `Int`s, a scalar of
    /// the sides' dimension, a `Real` of two `Real`s; undefined where a
    /// side is, or the sides are of different dimensions.
    pub fn difference(&self) -> Value {
        match (&self.left, &self.right) {
            (Value::Int(left), Value::Int(right)) => {
                left.checked_sub(*right).map_or(Value::Undef, Value::Int)
            }
            (
                Value::Scalar {
                    si_value: left,
                    dimension: of_left,
                },
                Value::Scalar {
                    si_value: right,
                    dimension: of_right,
                },
            ) if of_left == of_right => Value::Scalar {
                si_value: left - right,
                dimension: *of_left,
            },
            (Value::Scalar { dimension, .. }, other) | (other, Value::Scalar { dimension, .. })
                if dimension.is_dimensionless() && !matches!(other, Value::Scalar { .. }) =>
            {
                match (self.left.as_f64(), self.right.as_f64()) {
                    (Some(left), Some(right)) => Value::Scalar {
                        si_value: left - right,
                        dimension: DimensionVector::DIMENSIONLESS,
                    },
                    _ => Value::Undef,
                }
            }
            (Value::Int(_) | Value::Real(_), Value::Int(_) | Value::Real(_)) => {
                match (self.left.as_f64(), self.right.as_f64()) {
                    (Some(left), Some(right)) => Value::Real(left - right),
                    _ => Value::Undef,
                }
            }
            _ => Value::Undef,
        }
    }

    /// Whether it holds, by the language's comparison table.
    pub fn holds(&self) -> KBool {
        match reify_expr::eval_comparison(self.op.op(), &self.left, &self.right) {
            Some(Value::Bool(true)) => KBool::True,
            Some(Value::Bool(false)) => KBool::False,
            _ => KBool::Undef,
        }
    }
}

/// One part of a measure tree as its content hashes it: a tag, and for a
/// comparison its op and its sides' contents.
type HashedPart = (u8, Option<(Comparing, [u128; 2])>);

impl MeasureTree {
    /// The state its comparisons imply under its connectives: the Kleene
    /// fold of whether each holds.
    pub fn state(&self) -> KBool {
        match self {
            Self::Comparison(comparison) => comparison.holds(),
            Self::Not(operand) => kleene_not(operand.state()),
            Self::And(left, right) => kleene_and(left.state(), right.state()),
            Self::Or(left, right) => kleene_or(left.state(), right.state()),
            Self::Implies(left, right) => kleene_implies(left.state(), right.state()),
        }
    }

    /// Its comparisons, in written order.
    pub fn comparisons(&self) -> Vec<&Comparison> {
        let mut found = Vec::new();
        self.each_comparison(&mut found);
        found
    }

    fn each_comparison<'t>(&'t self, found: &mut Vec<&'t Comparison>) {
        match self {
            Self::Comparison(comparison) => found.push(comparison.as_ref()),
            Self::Not(operand) => operand.each_comparison(found),
            Self::And(left, right) | Self::Or(left, right) | Self::Implies(left, right) => {
                left.each_comparison(found);
                right.each_comparison(found);
            }
        }
    }

    /// The tree of `shape`, each comparison given the next two of `sides`,
    /// its left then its right.
    fn of(shape: &MeasureShape, sides: &mut impl Iterator<Item = Value>) -> Self {
        let mut side = || sides.next().unwrap_or(Value::Undef);
        match shape {
            MeasureShape::Comparison { op, .. } => {
                let left = side();
                let right = side();
                Self::Comparison(Box::new(Comparison {
                    op: *op,
                    left,
                    right,
                }))
            }
            MeasureShape::Not(operand) => Self::Not(Box::new(Self::of(operand, sides))),
            MeasureShape::And(left, right) => Self::And(
                Box::new(Self::of(left, sides)),
                Box::new(Self::of(right, sides)),
            ),
            MeasureShape::Or(left, right) => Self::Or(
                Box::new(Self::of(left, sides)),
                Box::new(Self::of(right, sides)),
            ),
            MeasureShape::Implies(left, right) => Self::Implies(
                Box::new(Self::of(left, sides)),
                Box::new(Self::of(right, sides)),
            ),
        }
    }

    /// Its parts in pre-order, hashable: a tag per connective, and each
    /// comparison's op and its sides' contents.
    fn hashed(&self, into: &mut Vec<HashedPart>) {
        match self {
            Self::Comparison(comparison) => into.push((
                0,
                Some((
                    comparison.op,
                    [
                        comparison.left.content_hash().0,
                        comparison.right.content_hash().0,
                    ],
                )),
            )),
            Self::Not(operand) => {
                into.push((1, None));
                operand.hashed(into);
            }
            Self::And(left, right) | Self::Or(left, right) | Self::Implies(left, right) => {
                let tag = match self {
                    Self::And(..) => 2,
                    Self::Or(..) => 3,
                    _ => 4,
                };
                into.push((tag, None));
                left.hashed(into);
                right.hashed(into);
            }
        }
    }
}

impl Measured {
    /// The measure of `shape` whose unit evaluated to `sides`, the list of
    /// its comparisons' sides in the shape's order; an undefined list
    /// leaves every side undefined.
    ///
    /// # Panics
    ///
    /// If `sides` is no list of two sides per comparison of `shape`: the
    /// second output built the unit and the shape together, so a mismatch
    /// is its defect.
    pub(crate) fn of(shape: &MeasureShape, sides: &Value) -> Self {
        let comparisons = shape.comparisons().len();
        let sides = match sides {
            Value::List(sides) if sides.len() == 2 * comparisons => sides.clone(),
            Value::Undef => vec![Value::Undef; 2 * comparisons],
            other => panic!(
                "a measure unit is the list of the sides of its {comparisons} comparisons, but it \
                 evaluated to {other:?}"
            ),
        };
        Self::Of(MeasureTree::of(shape, &mut sides.into_iter()))
    }

    pub(crate) fn content(&self) -> Hash128 {
        let mut parts = Vec::new();
        if let Self::Of(tree) = self {
            tree.hashed(&mut parts);
        }
        content_of(&parts)
    }
}
