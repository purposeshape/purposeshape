//! What building a part's flat problem gives ([`super::of_part`]): the flat
//! problem ([`Flat`], [`FlatProblem`]), each constraint it leaves out and
//! why ([`NotPlain`], [`NotPlainBecause`]), or why none was built
//! ([`FlatFailed`]). A leaf of the flat-problem module: it imports nothing
//! of its siblings, which build these only through the constructors here,
//! where the parallel-vector invariants are checked.

use std::collections::HashMap;

use reify_core::{ConstraintNodeId, ValueCellId};
use reify_ir::{AutoParam, CompiledExpr, CompiledFunction, FnRef, ValueMap};

use crate::before_trial::ReadFailed;
use crate::constraint_name::{ConstraintName, PlaceName, UnknownName};

/// The flat problem of a part: which of its counting constraints it takes
/// and which it leaves out, and the problem of those it takes.
#[derive(Debug, Clone)]
pub struct Flat {
    plain: Vec<ConstraintName>,
    not_plain: Vec<NotPlain>,
    unentered: Vec<PlaceName>,
    problem: FlatProblem,
}

impl Flat {
    /// The flat problem of a part that takes the constraints `plain`,
    /// whose problem is `problem`, leaving out `not_plain`, with
    /// `unentered` the instances it could not list.
    ///
    /// # Panics
    ///
    /// If `plain` is not the problem's constraint names, in order.
    pub(super) fn new(
        plain: Vec<ConstraintName>,
        not_plain: Vec<NotPlain>,
        unentered: Vec<PlaceName>,
        problem: FlatProblem,
    ) -> Flat {
        assert_eq!(
            plain, problem.constraint_names,
            "a flat problem takes exactly the constraints its problem holds, in order"
        );
        Flat {
            plain,
            not_plain,
            unentered,
            problem,
        }
    }

    /// Whether it takes every counting constraint of the part: none is
    /// left out, and every instance the part reaches had its constraints
    /// listed. A part whose flat problem is not whole is solved by trials.
    // G-allow: solve-on-the-core κ₁'s flat problem, reached by scenario V6 (reify-eval-instances corpus runner) until the searches read it: κ₂ #11847, λ #11848, ο #11855
    pub fn is_whole(&self) -> bool {
        self.not_plain.is_empty() && self.unentered.is_empty()
    }

    /// The counting constraints it takes, in the order the part reaches
    /// them: the owner's, then each instance's below it. A link of the
    /// owner read absent before the first trial is not a counting
    /// constraint: it is neither taken nor left out.
    // G-allow: solve-on-the-core κ₁'s flat problem, reached by scenario V6 (reify-eval-instances corpus runner) until the searches read it: κ₂ #11847, λ #11848, ο #11855
    pub fn plain(&self) -> &[ConstraintName] {
        &self.plain
    }

    /// The counting constraints it leaves out, each with why and where.
    // G-allow: solve-on-the-core κ₁'s flat problem, reached by scenario V6 (reify-eval-instances corpus runner) until the searches read it: κ₂ #11847, λ #11848, ο #11855
    pub fn not_plain(&self) -> &[NotPlain] {
        &self.not_plain
    }

    /// Each instance the part reaches whose constraints it could not list
    /// before the first trial: a collection (its elements), an instance a
    /// formula makes, or a sub under a guard. Its constraints are neither
    /// taken nor named, so the flat problem is not whole.
    // G-allow: solve-on-the-core κ₁ made it public for the searches, to name the instances a part's trials must still enter; no caller outside the crate until κ₂ #11847, λ #11848, ο #11855
    pub fn unentered(&self) -> &[PlaceName] {
        &self.unentered
    }

    /// The problem of the constraints it takes, for the solver's pieces.
    // G-allow: solve-on-the-core κ₁'s flat problem, reached by scenario V6 (reify-eval-instances corpus runner) until the searches bound and judge a part by it: κ₂ #11847, λ #11848, ο #11855
    pub fn problem(&self) -> &FlatProblem {
        &self.problem
    }
}

/// The problem of a part's plain counting constraints, in the shape the
/// solver's pieces take: an auto per part unknown, one constraint per plain
/// counting constraint, each place it reaches the part can affect as a
/// dependent cell (each after the cells it reads), each place it cannot as
/// a value read before the first trial, and the functions its formulas
/// call. One `ValueCellId` per place, built from the place itself, so a
/// place read by several formulas is one cell.
#[derive(Debug, Clone)]
pub struct FlatProblem {
    autos: Vec<AutoParam>,
    /// Each auto's unknown, parallel to `autos`.
    unknowns: Vec<UnknownName>,
    constraints: Vec<(ConstraintNodeId, CompiledExpr)>,
    /// Each constraint's name, parallel to `constraints`.
    constraint_names: Vec<ConstraintName>,
    dependent_cells: Vec<(ValueCellId, CompiledExpr)>,
    values: ValueMap,
    functions: Vec<CompiledFunction>,
    /// The place of each dependent cell and value.
    places: HashMap<ValueCellId, PlaceName>,
}

impl FlatProblem {
    /// The problem of the autos `autos`, each of the unknown at its
    /// position in `unknowns`; of the constraints `constraints`, each named
    /// at its position in `constraint_names`; of the dependent cells and
    /// values, each with its place in `places`; and of the functions
    /// `functions`.
    ///
    /// # Panics
    ///
    /// If `unknowns` is not as long as `autos`, `constraint_names` not as
    /// long as `constraints`, or a dependent cell or value has no place:
    /// each names the lengths or the cell.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        autos: Vec<AutoParam>,
        unknowns: Vec<UnknownName>,
        constraints: Vec<(ConstraintNodeId, CompiledExpr)>,
        constraint_names: Vec<ConstraintName>,
        dependent_cells: Vec<(ValueCellId, CompiledExpr)>,
        values: ValueMap,
        functions: Vec<CompiledFunction>,
        places: HashMap<ValueCellId, PlaceName>,
    ) -> FlatProblem {
        assert_eq!(
            autos.len(),
            unknowns.len(),
            "a flat problem names one unknown per auto: {} autos, {} unknowns",
            autos.len(),
            unknowns.len()
        );
        assert_eq!(
            constraints.len(),
            constraint_names.len(),
            "a flat problem names each constraint: {} constraints, {} names",
            constraints.len(),
            constraint_names.len()
        );
        for (cell, _) in &dependent_cells {
            assert!(
                places.contains_key(cell),
                "the dependent cell {cell:?} of a flat problem has no place"
            );
        }
        for (cell, _) in values.iter() {
            assert!(
                places.contains_key(cell),
                "the value {cell:?} of a flat problem has no place"
            );
        }
        FlatProblem {
            autos,
            unknowns,
            constraints,
            constraint_names,
            dependent_cells,
            values,
            functions,
            places,
        }
    }

    /// An auto per part unknown, in the part's order, typed by the
    /// unknown's declared value type.
    // G-allow: solve-on-the-core κ₁'s flat problem, reached by scenario V6 (reify-eval-instances corpus runner) until the searches read it: κ₂ #11847, λ #11848, ο #11855
    pub fn autos(&self) -> &[AutoParam] {
        &self.autos
    }

    /// One per plain counting constraint, in the order the part reaches
    /// them: a measured one as its comparisons under the connectives as
    /// its measure writes them, any other as its own formula.
    // G-allow: solve-on-the-core κ₁'s flat problem, reached by scenario V6 (reify-eval-instances corpus runner) until the searches read it: κ₂ #11847, λ #11848, ο #11855
    pub fn constraints(&self) -> &[(ConstraintNodeId, CompiledExpr)] {
        &self.constraints
    }

    /// Each place the part can affect, through its formula, every cell
    /// after the cells it reads, as the solver folds them in stored order.
    // G-allow: solve-on-the-core κ₁'s flat problem, reached by scenario V6 (reify-eval-instances corpus runner) until the searches read it: κ₂ #11847, λ #11848, ο #11855
    pub fn dependent_cells(&self) -> &[(ValueCellId, CompiledExpr)] {
        &self.dependent_cells
    }

    /// Each place the part cannot affect, as read before the first trial;
    /// undefined where it was absent or of undetermined presence.
    // G-allow: solve-on-the-core κ₁'s flat problem, reached by scenario V6 (reify-eval-instances corpus runner) until the searches read it: κ₂ #11847, λ #11848, ο #11855
    pub fn values(&self) -> &ValueMap {
        &self.values
    }

    /// The functions the formulas call, each once.
    // G-allow: solve-on-the-core κ₁'s flat problem, reached by scenario V6 (reify-eval-instances corpus runner) until the searches read it: κ₂ #11847, λ #11848, ο #11855
    pub fn functions(&self) -> &[CompiledFunction] {
        &self.functions
    }

    /// The unknown of the auto at `index`.
    ///
    /// # Panics
    ///
    /// If there is no auto at `index`.
    // G-allow: solve-on-the-core κ₁ made it public for the searches, to name an auto's unknown; no caller outside the crate until κ₂ #11847, λ #11848, ο #11855
    pub fn unknown(&self, index: usize) -> &UnknownName {
        &self.unknowns[index]
    }

    /// The position among the autos of the unknown `name`; none where it
    /// is not of the part.
    // G-allow: solve-on-the-core κ₁'s flat problem, reached by scenario V6 (reify-eval-instances corpus runner) until the searches find an unknown's auto by it: κ₂ #11847, λ #11848, ο #11855
    pub fn auto_of(&self, name: &UnknownName) -> Option<usize> {
        self.unknowns.iter().position(|unknown| unknown == name)
    }

    /// The name of the constraint `id`, through which a refutation's
    /// narrowing constraint is named; none for an id it does not hold.
    // G-allow: solve-on-the-core κ₁'s flat problem, reached by scenario V6 (reify-eval-instances corpus runner) until the searches name a constraint by it: κ₂ #11847, λ #11848, ο #11855
    pub fn constraint_name(&self, id: &ConstraintNodeId) -> Option<&ConstraintName> {
        let index = self.constraints.iter().position(|(held, _)| held == id)?;
        self.constraint_names.get(index)
    }

    /// The place of the dependent cell or value `id`; none for an auto or
    /// an id it does not hold.
    // G-allow: solve-on-the-core κ₁ made it public for the searches, to name a cell; no caller outside the crate until κ₂ #11847, λ #11848, ο #11855
    pub fn cell_place(&self, id: &ValueCellId) -> Option<&PlaceName> {
        self.places.get(id)
    }
}

/// A counting constraint the flat problem leaves out: the first place it
/// reaches other than through a plain formula, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotPlain {
    pub constraint: ConstraintName,
    pub because: NotPlainBecause,
    pub at: PlaceName,
}

/// Why a counting constraint is not plain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NotPlainBecause {
    /// It reaches an unknown of an instance below, decided by that
    /// instance's own solve.
    InnerSolve,
    /// It reaches a collection's count, or an element read by index, where
    /// the part can affect the count or the collection's presence; or an
    /// entry read by key below a member that its instance does not declare
    /// as a keyed collection.
    Count,
    /// It reaches a formula that may make an instance (a call of a function
    /// written in source only where its callee may, looking into the
    /// reached functions' bodies:
    /// `reify_eval_source::Unit::may_make_instances_looking_into_functions`),
    /// a constructor's `auto`, or a member of an instance a formula the part
    /// can affect made or opened.
    MadeInstance,
    /// It reaches a member no formula evaluates (a sub, a collection or a
    /// port read as a value, a supplied kind, a geometry member, a member
    /// answering a failure, a parameter given nothing), a presence or
    /// structural-query read, an `/open` or `/as-value` read, a unit the
    /// engine does not build (a state test in a function's body, a compute
    /// call, a call it cannot resolve or tell apart), or a read the engine
    /// answers through kinds a plain evaluation never asks: a geometry read
    /// through a sub, placed by its placement, or a unit that may give a
    /// built-in call a shape.
    NotAnExpression,
    /// It reaches a formula chosen by a guard (several declarations under
    /// rule E, a braces argument under a guard, a member declared under a
    /// guard), or is itself listed under a guard that does not plainly hold
    /// for the part: one the part can affect, one whose sources are not
    /// recorded, any below the owner, or one read undefined before the
    /// first trial.
    Guarded,
    /// It is a forall block's constraint: its verdicts are per element,
    /// which a flat problem does not hold.
    OverElements,
    /// It reaches an unknown of the owner that is not of the part: one the
    /// solve leaves out of every part (not its own, or of undetermined
    /// presence), or another part's. The part's trials do not decide it,
    /// so the part does not read it as a value before the first trial.
    OtherUnknown,
}

/// Why no flat problem was built for a part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlatFailed {
    /// A read before the first trial failed: a refusal.
    Read(ReadFailed),
    /// A part unknown has no value type (a placement, an unknown declared
    /// a structure or text), so it cannot be an auto: a refusal.
    Untyped { unknown: UnknownName },
    /// A reference of `constraint` no binding placement or problem names,
    /// a unit `constraint` reached that gave no unit (its verdict's own
    /// included), or a cycle of formulas among places the part can affect:
    /// the module's own defect, never a guess.
    Unresolved {
        constraint: ConstraintName,
        reference: String,
    },
    /// Two units read call one callee (module, name and parameter types)
    /// that two different functions answer: the module's own defect, never
    /// a silent pick.
    ClashingFunctions { callee: FnRef },
}
