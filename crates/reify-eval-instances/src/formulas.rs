//! What a problem records of how its instance computes each member and each
//! constraint (PRD solve-on-the-core 15 point 7): the key of the unit it
//! runs, or why it runs no unit. Where a cell's unit reads its names is not
//! recorded here: the problem's `read_at_writer` is its one record, which
//! the binding placement reads (`cause_follow::placed`). Data only: [`crate::problem_formulas`] computes it by the rules the instance
//! declares its members and constraints with, so the problem and the
//! instance cannot disagree on which unit runs where. Carrying keys, not
//! units, keeps a problem free of unit content: a literal edit changes no
//! problem.

use reify_core::AutoSite;
use reify_eval_core::{InputKey, Step};

use crate::declarations::ConstraintSource;

/// Each member's formula and each constraint's, of both tables the problem
/// lists: its definition's, then its braces'.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub(crate) struct Formulas {
    /// One per named member, at the member's step below the instance.
    pub(crate) cells: Vec<CellFormula>,
    /// One per member that gives a verdict, parallel to the problem's
    /// constraints by step.
    pub(crate) constraints: Vec<ConstraintFormula>,
}

/// How the member at `at` is computed.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct CellFormula {
    pub(crate) at: Step,
    pub(crate) formula: Formula,
}

/// How a member is computed, as the instance declares it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Formula {
    /// By the cell kind from the unit at `unit`. Where its names are read
    /// is the problem's `read_at_writer`, as the binding placement reads it.
    Unit { unit: InputKey },
    /// By the unknown kind: the member is a named unknown of the instance.
    OwnUnknown,
    /// The unknown of the instance's writer at this site, which the cell
    /// reads and passes on: an `auto` argument.
    WritersUnknown(AutoSite),
    /// The unknown at `site` of the writer `writers_up` writers above the
    /// instance, which the cell reads and passes on: an `auto` handed down
    /// by path, a claim (leaf ψ₄, introduced by #12087), whose line's
    /// braces were written `writers_up - 1` instances above.
    HandedUnknown { writers_up: u32, site: AutoSite },
    /// The instance's own unknown at this site, read and passed on: a sub's
    /// placement written `at auto`.
    OwnSiteUnknown(AutoSite),
    /// No value: a parameter with no default and no argument.
    Nothing,
    /// The argument an instance made by an expression was made with.
    Made,
    /// Chosen by a guard: several own defaults chosen by rule E, a braces
    /// argument written under a guard, or a member declared under a guard,
    /// whose presence the guard decides.
    Guarded,
    /// By a kind that runs no formula of a cell: a sub, a collection, a
    /// port, a kind supplied from outside this crate, a geometry member, a
    /// port body's cell, or a member answering a failure.
    NotAnExpression,
}

/// How the constraint at `at` gives its verdict.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ConstraintFormula {
    pub(crate) at: Step,
    pub(crate) formula: VerdictFormula,
}

/// How a constraint gives its verdict, as the instance declares it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum VerdictFormula {
    /// By the constraint kind, from the unit (and measure) `source` names.
    Constraint(ConstraintSource),
    /// A forall block: a verdict per element, from its body.
    OverElements,
    /// By no kind: the constraint answers a failure.
    NotAnExpression,
}
