//! What a search reads under a trial, as data (PRD solve-on-the-core 5.6,
//! leaf ε₁ #11838): the shape of a constraint's measure, its comparisons
//! under the connectives exactly as written. A leaf module, so the record
//! holds a shape without importing the function that splits a constraint,
//! which reads the member tables (INV-ARCH-1).
//!
//! A measure holds, for each comparison, both of its sides; its difference
//! and whether it holds follow from them by the language's own comparison
//! table. The connectives are kept, never folded: how `or` or an
//! implication folds into a cost is a consumer's choice.

use reify_ir::BinOp;

use crate::located_term::Located;

/// The connective structure of a constraint's measure over its
/// comparisons, the comparisons numbered in written (pre-order) order.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MeasureShape {
    /// One comparison of two numeric sides.
    Comparison {
        op: Comparing,
        left: Located,
        right: Located,
    },
    Not(Box<MeasureShape>),
    And(Box<MeasureShape>, Box<MeasureShape>),
    Or(Box<MeasureShape>, Box<MeasureShape>),
    Implies(Box<MeasureShape>, Box<MeasureShape>),
}

impl MeasureShape {
    /// Its comparisons, in written order: the order their sides stand in a
    /// measure's unit.
    pub fn comparisons(&self) -> Vec<(Comparing, &Located, &Located)> {
        let mut found = Vec::new();
        self.each_comparison(&mut found);
        found
    }

    fn each_comparison<'s>(&'s self, found: &mut Vec<(Comparing, &'s Located, &'s Located)>) {
        match self {
            Self::Comparison { op, left, right } => found.push((*op, left, right)),
            Self::Not(operand) => operand.each_comparison(found),
            Self::And(left, right) | Self::Or(left, right) | Self::Implies(left, right) => {
                left.each_comparison(found);
                right.each_comparison(found);
            }
        }
    }
}

/// The six comparisons a measure is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Comparing {
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
}

impl Comparing {
    /// The comparison `op` is, where it is one.
    pub fn of(op: BinOp) -> Option<Self> {
        match op {
            BinOp::Lt => Some(Self::Lt),
            BinOp::Le => Some(Self::Le),
            BinOp::Gt => Some(Self::Gt),
            BinOp::Ge => Some(Self::Ge),
            BinOp::Eq => Some(Self::Eq),
            BinOp::Ne => Some(Self::Ne),
            _ => None,
        }
    }

    /// The operator the language writes it as.
    pub fn op(self) -> BinOp {
        match self {
            Self::Lt => BinOp::Lt,
            Self::Le => BinOp::Le,
            Self::Gt => BinOp::Gt,
            Self::Ge => BinOp::Ge,
            Self::Eq => BinOp::Eq,
            Self::Ne => BinOp::Ne,
        }
    }
}
