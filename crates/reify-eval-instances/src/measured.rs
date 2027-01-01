//! What a constraint's measure answers (PRD solve-on-the-core 5.6 and
//! section 15 point 6, leaf ε₁ #11838): none, where the constraint is no
//! combination of numeric comparisons, or each comparison with both of its
//! sides, under the connectives exactly as written, with no fold.
//!
//! A comparison's difference and whether it holds follow from its sides,
//! each by the language's own rule: its difference by the language's
//! subtraction, evaluated by [`reify_expr::eval_expr`]; whether it holds by
//! its comparison table ([`reify_expr::eval_comparison`]), so an `==` holds
//! within its tolerance exactly as the verdict's does; and the state the
//! whole measure implies
//! by the Kleene connectives ([`reify_expr::kleene`]), which is the
//! verdict's state on the same sides. How `or` or an implication folds
//! into a cost is each consumer's choice, so the tree keeps them.

use reify_core::Type;
use reify_eval_core::Hash128;
use reify_eval_source::{Comparing, MeasureShape};
use reify_expr::EvalContext;
use reify_expr::kleene::{KBool, kleene_and, kleene_implies, kleene_not, kleene_or};
use reify_ir::{BinOp, CompiledExpr, Value, ValueMap};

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
    /// Its left side less its right, by the language's own subtraction
    /// (`reify_expr`'s evaluation of `left - right`): an `Int` of two
    /// `Int`s, undefined where that overflows; a `Real` of an `Int` and a
    /// `Real`, or of two dimensionless sides; a scalar of the sides'
    /// dimension; undefined where a side is, or the sides are of different
    /// dimensions.
    pub fn difference(&self) -> Value {
        let subtraction = CompiledExpr::binop(
            BinOp::Sub,
            literal(&self.left),
            literal(&self.right),
            side_type(&self.left),
        );
        reify_expr::eval_expr(&subtraction, &EvalContext::new(&ValueMap::new(), &[]))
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

/// `value` as an expression of its [`side_type`].
fn literal(value: &Value) -> CompiledExpr {
    CompiledExpr::literal(value.clone(), side_type(value))
}

/// The type of a comparison's side in its [`Comparison::difference`], which
/// subtraction never reads: the type `value` infers, and `Real` for a value
/// that infers none (an `==` may compare enum values).
fn side_type(value: &Value) -> Type {
    value
        .try_infer_type()
        .unwrap_or_else(Type::dimensionless_scalar)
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
        let mut side = || {
            sides
                .next()
                .expect("`Measured::of` checked two sides per comparison of the shape")
        };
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

#[cfg(test)]
mod tests {
    use reify_core::DimensionVector;
    use reify_eval_source::Comparing;
    use reify_expr::kleene::KBool;
    use reify_ir::Value;

    use super::{Comparison, MeasureTree};

    fn comparison(op: Comparing, left: Value, right: Value) -> Comparison {
        Comparison { op, left, right }
    }

    fn leaf(op: Comparing, left: Value, right: Value) -> MeasureTree {
        MeasureTree::Comparison(Box::new(comparison(op, left, right)))
    }

    /// A comparison that holds, one that does not, and one with an
    /// undefined side.
    fn holding() -> MeasureTree {
        leaf(Comparing::Ge, Value::length(0.005), Value::length(0.003))
    }

    fn failing() -> MeasureTree {
        leaf(Comparing::Le, Value::length(0.005), Value::length(0.003))
    }

    fn undefined() -> MeasureTree {
        leaf(Comparing::Lt, Value::Undef, Value::length(0.003))
    }

    fn not(operand: MeasureTree) -> MeasureTree {
        MeasureTree::Not(Box::new(operand))
    }

    fn and(left: MeasureTree, right: MeasureTree) -> MeasureTree {
        MeasureTree::And(Box::new(left), Box::new(right))
    }

    fn or(left: MeasureTree, right: MeasureTree) -> MeasureTree {
        MeasureTree::Or(Box::new(left), Box::new(right))
    }

    fn implies(left: MeasureTree, right: MeasureTree) -> MeasureTree {
        MeasureTree::Implies(Box::new(left), Box::new(right))
    }

    #[test]
    fn each_leaf_holds_by_the_comparison_table() {
        assert_eq!(holding().state(), KBool::True);
        assert_eq!(failing().state(), KBool::False);
        assert_eq!(undefined().state(), KBool::Undef);
        let mismatched = leaf(Comparing::Lt, Value::length(0.001), Value::Real(2.0));
        assert_eq!(
            mismatched.state(),
            KBool::Undef,
            "a length against a number"
        );
        let within = leaf(
            Comparing::Eq,
            Value::length(0.001),
            Value::length(0.001 + 1e-15),
        );
        assert_eq!(
            within.state(),
            KBool::True,
            "an `==` holds within its tolerance"
        );
    }

    #[test]
    fn the_connectives_fold_by_kleene_with_an_undefined_side() {
        for (tree, expected, what) in [
            (not(holding()), KBool::False, "not true"),
            (not(undefined()), KBool::Undef, "not undef"),
            (and(failing(), undefined()), KBool::False, "false and undef"),
            (and(holding(), undefined()), KBool::Undef, "true and undef"),
            (or(failing(), undefined()), KBool::Undef, "false or undef"),
            (or(undefined(), holding()), KBool::True, "undef or true"),
            (or(failing(), failing()), KBool::False, "false or false"),
            (
                implies(failing(), undefined()),
                KBool::True,
                "false implies undef",
            ),
            (
                implies(holding(), undefined()),
                KBool::Undef,
                "true implies undef",
            ),
            (
                implies(undefined(), holding()),
                KBool::True,
                "undef implies true",
            ),
            (
                implies(holding(), failing()),
                KBool::False,
                "true implies false",
            ),
        ] {
            assert_eq!(tree.state(), expected, "{what}");
        }
    }

    #[test]
    fn the_comparisons_are_listed_in_written_order() {
        let tree = implies(not(failing()), or(holding(), undefined()));
        let lefts: Vec<&Value> = tree
            .comparisons()
            .iter()
            .map(|comparison| &comparison.left)
            .collect();
        assert_eq!(
            lefts,
            [&Value::length(0.005), &Value::length(0.005), &Value::Undef]
        );
        let ops: Vec<Comparing> = tree.comparisons().iter().map(|c| c.op).collect();
        assert_eq!(ops, [Comparing::Le, Comparing::Ge, Comparing::Lt]);
    }

    #[test]
    fn a_difference_is_the_languages_subtraction_on_each_kind_of_side() {
        let difference =
            |left: Value, right: Value| comparison(Comparing::Ge, left, right).difference();
        assert_eq!(difference(Value::Int(7), Value::Int(3)), Value::Int(4));
        assert_eq!(
            difference(Value::Int(i64::MIN), Value::Int(1)),
            Value::Undef,
            "an Int difference that overflows"
        );
        assert_eq!(
            difference(Value::Int(3), Value::Real(0.5)),
            Value::Real(2.5)
        );
        assert_eq!(
            difference(Value::Real(0.5), Value::Int(3)),
            Value::Real(-2.5)
        );
        assert_eq!(
            difference(Value::Real(2.0), Value::Real(0.5)),
            Value::Real(1.5)
        );
        match difference(Value::length(0.005), Value::length(0.003)) {
            Value::Scalar {
                si_value,
                dimension,
            } => {
                assert_eq!(dimension, DimensionVector::LENGTH);
                assert!((si_value - 0.002).abs() < 1e-15, "{si_value}");
            }
            other => panic!("a length, not {other:?}"),
        }
        assert_eq!(
            difference(Value::length(0.005), Value::Real(1.0)),
            Value::Undef,
            "a length less a number"
        );
        let mass = Value::Scalar {
            si_value: 1.0,
            dimension: DimensionVector::MASS,
        };
        assert_eq!(
            difference(Value::length(0.005), mass),
            Value::Undef,
            "sides of different dimensions"
        );
        let dimensionless = |si_value| Value::Scalar {
            si_value,
            dimension: DimensionVector::DIMENSIONLESS,
        };
        assert_eq!(
            difference(dimensionless(3.0), dimensionless(1.0)),
            Value::Real(2.0),
            "a dimensionless difference is a Real (Invariant V)"
        );
        assert_eq!(
            difference(dimensionless(3.0), Value::Int(1)),
            Value::Real(2.0)
        );
        assert_eq!(difference(Value::Undef, Value::Int(1)), Value::Undef);
        assert_eq!(difference(Value::Int(1), Value::Undef), Value::Undef);
    }

    /// An `==` of two enum values is a comparison too, and neither side's
    /// type can be inferred from the value.
    #[test]
    fn a_difference_of_enum_values_is_undefined() {
        let compared = comparison(
            Comparing::Eq,
            Value::enum_unit("Mode", "A"),
            Value::enum_unit("Mode", "B"),
        );
        assert_eq!(compared.difference(), Value::Undef);
    }
}
