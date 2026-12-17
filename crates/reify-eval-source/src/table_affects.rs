//! What each source of an instance can affect (PRD 5.3, leaf γ₁ #11836;
//! specification 1, "Affect" and "Counts"): for each source a member table
//! holds, the table's own constraints it can affect, and each instance one
//! level below the table's instance that it reaches, with the inputs it
//! reaches there and that instance's own constraints those inputs can
//! affect, or reached whole. Built by the pass of [`crate::can_affect`] from
//! source alone, never a value. The relation is compositional: a reader
//! goes deeper through each instance's own relation, so a collection or a
//! recursive definition stays finite.
//!
//! Where the pass cannot tell, the constraint counts: a constraint with no
//! unit is affected by every source of its table, and an instance whose
//! existence a source can affect (a guard, a count), or which a unit makes
//! through what the pass does not see into (a function value, a lambda, a
//! branch choosing between instances), is reached whole.

use reify_core::{AutoSite, PathName, PathStep};

use crate::table_reads::Names;

/// What the sources of one member table can affect. A definition's table
/// and a sub's or a keyed entry's braces carry their own; a group's branch
/// carries none, since its members are counted in the table holding the
/// group.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct TableAffects {
    /// Each source of the table, in the order the table's walk first meets
    /// it, with what it can affect; a source that can affect nothing is
    /// listed too.
    pub sources: Vec<SourceAffects>,
}

impl TableAffects {
    /// What `source` can affect, where the table holds it.
    pub fn of(&self, source: &Source) -> Option<&Reach> {
        self.sources
            .iter()
            .find(|held| &held.source == source)
            .map(|held| &held.reach)
    }
}

/// One source of a table and what it can affect.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SourceAffects {
    pub source: Source,
    pub reach: Reach,
}

/// Where a value can come into the table's instance that the source does
/// not fix: an unknown of the instance, an input a writer may give, or a
/// name of the braces' writer.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Source {
    /// A member of the instance: a named unknown (a typed `let` or a `param`
    /// written `auto`), or a parameter, whose argument a writer may give.
    Member(PathName),
    /// An unknown with no name of its own, at its rule-F site below the
    /// instance that wrote it: an `auto` written as an argument of a sub, a
    /// keyed entry or a connector, a sub's placement written `at auto`, or a
    /// constructor call's `auto` that rule F anchors.
    Auto(AutoSite),
    /// A name of the scope that wrote the braces the table is written in,
    /// read through `self`; only a braces table holds one.
    Writer(PathName),
}

/// What one source can affect.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Reach {
    /// The table's own constraints it can affect, by their number among the
    /// instance's constraints (a braces table's: among its braces'),
    /// ascending.
    pub constraints: Vec<u64>,
    /// Each instance one level below the table's instance that it reaches,
    /// in table order.
    pub below: Vec<BelowReach>,
}

/// An instance one level below, and how a source reaches it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BelowReach {
    /// The typed steps below the table's instance: a sub `[d]`, a keyed
    /// entry `[xs, ["k"]]`, a connector `[connect[k]]`, a made instance
    /// `[d, made[c]]`; or a member `[m]`, whole, for every instance at or
    /// below it (a list collection's elements, the instances a unit makes
    /// through what the pass does not see into). Several steps, so that a
    /// claim followed down a path (leaf ψ₄, #12087) can name a deeper one.
    pub steps: Vec<PathStep>,
    pub reached: Reached,
}

/// How a source reaches an instance below.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Reached {
    /// It can affect whether the instance exists, or what it is given in a
    /// way the pass cannot tell: every constraint inside it counts.
    Whole,
    /// It can affect what the instance's inputs are given.
    Inputs(InputsReached),
}

/// The inputs of an instance below that a source reaches, and what they
/// reach of the instance's own constraints.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct InputsReached {
    /// The instance's parameters whose arguments it can affect.
    pub inputs: Names,
    /// The instance's own constraints those inputs can affect, by their
    /// number among its constraints, ascending.
    pub constraints: Vec<u64>,
    /// The constraints written in the instance's braces it can affect, by
    /// their number among the braces', ascending.
    pub braces_constraints: Vec<u64>,
}
