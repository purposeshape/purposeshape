//! The terms of an objective as data (PRD 5.3, leaf γ₁ #11836): where each
//! term stands, its sign and the constant factors that scale it, as
//! `objective_terms::terms` returns them and the second output's relation
//! (`table_affects.rs`) records them. A leaf module, so the relation holds
//! terms without importing the function that splits an objective, which
//! reads the member tables (INV-ARCH-1). Reading a located subexpression
//! back is `objective_terms`'s.

use crate::unit_id::UnitId;

/// Whose units a located unit is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TermUnits {
    /// The instance's definition's.
    Instance,
    /// The writer's, for a unit written in the braces.
    Writer,
}

/// A subexpression: a unit of the frame, and its place in that unit's tree,
/// the child indices from the root in `CompiledExpr::for_each_child` order,
/// as [`crate::ConstructorSite::place`] is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Located {
    pub units: TermUnits,
    pub unit: UnitId,
    pub place: Vec<usize>,
}

/// One term of an objective.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Term {
    pub at: Located,
    /// Whether its sign is turned.
    pub negated: bool,
    /// The constant factors that scale it, outermost first.
    pub factors: Vec<Factor>,
}

/// A constant factor that scales a term.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Factor {
    pub at: Located,
    /// Whether the term is divided by it, not multiplied.
    pub divides: bool,
}
