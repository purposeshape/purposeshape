//! What a search reads under a trial, as data (PRD solve-on-the-core 5.6,
//! leaf ε₁ #11838): the shape of a constraint's measure, its comparisons
//! under the connectives exactly as written, and the record of the units
//! the second output builds for each measure and each objective term. A
//! leaf module, so the record holds a shape without importing the function
//! that splits a constraint, which reads the member tables (INV-ARCH-1).
//!
//! A measure holds, for each comparison, both of its sides; its difference
//! and whether it holds follow from them by the language's own comparison
//! table. The connectives are kept, never folded: how `or` or an
//! implication folds into a cost is a consumer's choice.

use reify_ir::BinOp;

use crate::located_term::Located;
use crate::unit_id::UnitId;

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

/// The units a search reads under a trial, of one member table (a
/// definition's own, or a sub's braces): recorded after the affect pass,
/// whose record it never changes, each keyed by the unit of the constraint
/// or objective it is built from. The units are the definition's whose
/// units the table's units are: the definition's own for its table, the
/// writer's for braces.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct SearchReads {
    /// Each constraint with a measure, by its own unit, with its measure.
    pub measures: Vec<(UnitId, MeasureUnit)>,
    /// Each objective, by its own unit, with a unit per term, in the order
    /// of the affect pass's `ObjectiveAffects::terms`.
    pub terms: Vec<(UnitId, Vec<UnitId>)>,
}

impl SearchReads {
    /// The measure of the constraint whose own unit is `constraint`; `None`
    /// where it has none.
    pub fn measure_of(&self, constraint: UnitId) -> Option<&MeasureUnit> {
        self.measures
            .iter()
            .find(|(unit, _)| *unit == constraint)
            .map(|(_, measure)| measure)
    }

    /// The term units of the objective whose own unit is `objective`.
    pub fn terms_of(&self, objective: UnitId) -> Option<&[UnitId]> {
        self.terms
            .iter()
            .find(|(unit, _)| *unit == objective)
            .map(|(_, terms)| terms.as_slice())
    }
}

/// A constraint's measure: the unit whose value is the list of its
/// comparisons' sides, left then right of each in the shape's order, and
/// the shape that says what each pair is and how they combine.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MeasureUnit {
    pub unit: UnitId,
    pub shape: MeasureShape,
}
