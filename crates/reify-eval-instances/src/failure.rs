//! This crate's failures, in its own terms (contract 9): a code, and a
//! description the host reads back by its type.
//!
//! The first code is `no-kind-supplied` (PRD 5.4): a member that no kind
//! evaluates, because its row of the table of member kinds is empty, or
//! because it is written under a guard of a port's body, where no guard
//! cell is built; a kernel child or a call whose kind the kernel slot does
//! not name ([`KernelKind`], docs/prds/geometry-on-the-core.md 5.5); or
//! what this crate does not build ([`Unbuilt`]): a cell
//! whose unit asks something no kind of this crate evaluates yet, which
//! names it (PRD 5.5), something a sub's declarer wrote for it with no
//! unit, or several declarations of a name, or several guarded arguments
//! for a parameter, that no rule built yet chooses among. A member whose
//! presence is undetermined answers the code of [`crate::presence`], and
//! one two of whose declarations hold that of
//! [`crate::ambiguous_declaration`], each a description of its own. The
//! second is
//! `type-argument-unresolved`: a sub whose target is generic and one of
//! whose type arguments gives no definition, so it instantiates nothing.
//!
//! A list collection's count answers a code of its own where the collection
//! is present but its count is not given (`count-not-given`), is given by
//! more than one count constraint (`count-given-more-than-once`), or is
//! negative (`count-negative`): D13 item 2.

use reify_eval_core::Hash128;
use reify_eval_source::{MemberKind, UnresolvedTypeArgument};

use crate::content::content_of;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum InstanceFailure {
    NoKindSupplied {
        member: MemberKind,
        /// Written under a guard of a port's body, where no guard cell is
        /// built (PRD 5.4, ports).
        under_guard: bool,
    },
    NotBuilt(Unbuilt),
    /// A kernel child of a geometry member's description, or a call a
    /// unit asks a child kind to answer, whose kind the kernel slot does
    /// not name (docs/prds/geometry-on-the-core.md 5.5).
    NoKernelKind {
        kernel: KernelKind,
    },
    TypeArgumentUnresolved(UnresolvedTypeArgument),
    Count(CountFailure),
}

impl InstanceFailure {
    pub fn code(&self) -> &'static str {
        match self {
            InstanceFailure::NoKindSupplied { .. }
            | InstanceFailure::NotBuilt(_)
            | InstanceFailure::NoKernelKind { .. } => "no-kind-supplied",
            InstanceFailure::TypeArgumentUnresolved(_) => "type-argument-unresolved",
            InstanceFailure::Count(CountFailure::NotGiven) => "count-not-given",
            InstanceFailure::Count(CountFailure::GivenMoreThanOnce) => "count-given-more-than-once",
            InstanceFailure::Count(CountFailure::Negative) => "count-negative",
        }
    }

    pub(crate) fn content(&self) -> Hash128 {
        content_of(self)
    }
}

/// What the kernel slot names no kind for: a geometry member's `brep` or
/// `mesh`, or a call, by the called function's name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum KernelKind {
    Brep,
    Mesh,
    Call(String),
}

/// Why a present list collection has no count of its elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CountFailure {
    /// Its one count constraint is absent: the guard it is under is false.
    NotGiven,
    /// More than one count constraint is written for it.
    GivenMoreThanOnce,
    /// Its count is negative.
    Negative,
}

/// What a cell's unit may ask that no kind of this crate evaluates yet, and
/// what a sub's declarer wrote that the second output built no unit for.
/// Each variant names the task that builds it, or says why it stays
/// refused.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Unbuilt {
    /// Any state test, `determined` included, in the body of a function
    /// written in source, where no determinacy map is; or `undetermined`,
    /// `constrained` or `partially_determined` of what is no value read of a
    /// member of an instance, which declares no `constrained` node: an
    /// instance read as a value, a structural query or presence test of one,
    /// or a `let` of a sub's braces. Whether each is built or refused for
    /// good is #12572's.
    StateTest,
    /// What only geometry leaf θ (#12302) routes: an ad-hoc selector, a
    /// selector resolved to its sub-shapes, `single` of a selector, a
    /// selector call other than a composition taken over another selector,
    /// and any node typed `Feature`; and a selector held in a geometry value
    /// read through, or handed down to, a sub written with `at`, which
    /// would need placing. A shape, a selector call over one, a read of
    /// another instance's geometry member and a geometry parameter read into
    /// a value are built (geometry-on-the-core 5.5).
    SelectorOrGeometry,
    /// A value that is neither a shape nor a selector, held in a geometry
    /// value read through, or handed down to, a sub written with `at`: a
    /// geometry value under a placement is placed throughout or refused, so
    /// nothing in it passes through unplaced (`crate::placing`). Only a
    /// value a geometry member's type does not admit is one.
    NotAShapeUnderPlacement,
    /// A parameter read into its instance's value whose node answers no
    /// cell's result: no row this crate builds is one, since a geometry
    /// parameter is its geometry member's cell result, and only a member
    /// kind supplied from outside this crate could be.
    ParameterAnswersNoCell,
    /// A purpose's reflective query on its subject, or the reflective list
    /// of cells the old engine expands one to: what either means on this
    /// core, where a subject is a place, is not designed yet (#11510).
    PurposeReflection,
    /// A meta access, which the evaluator cannot answer without the meta
    /// blocks no cell is given (#10865).
    MetaAccess,
    /// A read of a module-level `field def` by name, which the second output
    /// lowers as the existing compile does but which no reference names and
    /// no cell supplies (#11899).
    FieldRead,
    /// An instance read as a value where no `as-value` is read: a read the
    /// second output's walk did not type as an instance, such as a bare
    /// read of a cluster that the walk types opaque; an argument the
    /// arguments verdict
    /// judges whose member is an instance; or a member read of a value met
    /// in mid-expression whose member, in the instance opened from that
    /// value, is an instance or a collection. Whether each is built or
    /// refused for good is #12571's.
    InstanceAsValue,
    /// A structure value that carries the values decided at or below its
    /// instance, opened as an instance: the opened instance takes those
    /// values in place of its unknowns and runs no solve, which is #11465's
    /// to build.
    OpeningDecidedValues,
    /// A structure value no instance can be opened from: its type text
    /// names no definition, or it carries a field that is no parameter's
    /// name. Only a value a built-in minted can be one; how such a value
    /// names its definition is #11460's.
    UnopenableValue,
    /// An unknown the member table marks unlisted
    /// ([`reify_eval_source::UnlistedUnknown`]), so no instance declares a
    /// cell for it: a `problem` holding one is refused, and a cell reading
    /// one answers this. A constructor's `auto` argument that rule F gives
    /// no anchor is one (reify-eval-source's `auto_anchors`), as is an
    /// applied constraint's or a purpose application's `auto` argument. A
    /// sub's `at auto` and a connector's `auto` argument are not: each is
    /// listed, an unknown of the declarer. Rule F anchors only a member's own
    /// unit and a sub's call-form argument (PRD instances-on-the-core 5.4,
    /// "The anchored forms"), so a constructor's `auto` anywhere else stays
    /// refused, and a per-element unknown in a quantifier's predicate would
    /// be new language. A purpose application's `auto` value argument waits
    /// on a ruling (#11509). An `auto` written by path, a claim, is listed
    /// and declared at its writer (leaf ψ₄, introduced by #12087); one whose
    /// path the second output resolves to no parameter, a compile error,
    /// answers this.
    Unknown,
    /// The solve's node at `/solves`, whose row of the table of member
    /// kinds is empty: the solve crate supplies its kind (its solve
    /// introduced by #11840).
    Solve,
    /// Something a sub's declarer wrote for it that the second output built
    /// no unit for: an argument, or a member or guard written in its
    /// braces, where no one scope binds the names written there, a bare name
    /// of the braces binding two definitions. Giving such a unit a
    /// constructor view of its own, apart from the one registry its hops
    /// read, is #10811's. A braces constraint whose expression is not `Bool`
    /// is already a compile error (PRD instances-on-the-core, "As built
    /// (#10891)"), so there this answers the runtime side of a reported
    /// error.
    WrittenWithNoUnit,
    /// A name declared more than once whose declarations rule E's
    /// evaluation does not build: several collections, unknowns, ports or
    /// geometry members, a sub written with `at`, or declarations writing
    /// an `auto`. Answered under the choice of its declarations, by the
    /// name and by a sub's placement, and by the problem of the instance
    /// that lists the name. Building their evaluation, or ruling them
    /// compile errors, is #11758's.
    SeveralDeclarations,
    /// A parameter given several braces assignments, any of them guarded,
    /// in one braces body or across several, an argument handed down by path
    /// among them: no rule yet says which is given (#10885).
    SeveralGuardedArguments,
    /// A problem a path argument can bear on (leaf ψ₃ #12085,
    /// [`crate::handed_arguments`]). The γ₁ relations (can-read, can-affect,
    /// what an argument reads) are computed per definition and do not follow
    /// a path, so a path argument written in or below an instance with an
    /// unknown of its own, or one passing through it, could make them
    /// over- or under-count; and an `auto` parameter handed a guarded
    /// argument by path would list its unknown under a guard of an instance
    /// above its own, which a problem cannot name. Rather than an
    /// approximation, the problem is refused: one listing an unknown of its
    /// instance's own whose table or braces reach a path argument
    /// (reify-eval-source's `TableReads::reaches_path_argument`), or whose
    /// instance is given a path continuing below it, and one whose `auto`
    /// parameter is handed a guarded argument. The final receiver of an
    /// unguarded handed value is not refused: its parameter is given.
    /// Teaching the relations to follow a path is #12087's.
    PathArgumentRelation,
    /// A parameter whose own default is `auto`, handed an argument by path
    /// under a braces guard, plain or `auto`. While the guard is false the
    /// parameter keeps its own unknown, which its instance's problem would
    /// list given under that guard; but the guard is a cell of the instance
    /// the line's braces are written on, above the parameter's instance,
    /// and a problem names guards only by steps down from its instance. So
    /// the problem is refused rather than listing the unknown under no
    /// guard. Naming such a guard is #13092's.
    GuardedHandedArgumentToAutoParameter,
    /// A constructor call the walk reaches through an evaluation that no
    /// call site numbers, so its instance would have no name (contract
    /// 7.1): in the lambda a field holds, applied by `sample`, by a composed
    /// field's call, by a calculus operator or by a bounded reduction
    /// (#11382).
    UnnumberedMake,
    /// A member read that opens a value met in mid-expression, reached as
    /// an unnumbered make is, so the opened instance would have no name
    /// (#11382).
    UnnumberedOpen,
    /// `constrained` of a member that a unit of its holder's own text that
    /// may make instances can read, where no other constraint counts:
    /// whether the made instance's own constraints can read it is not built
    /// (#11501).
    ConstrainedThroughMake,
    /// A call of a function written in source that the unit's function
    /// table does not hold: the body of a lambda another cell made calls a
    /// function only that cell's unit reaches (#11399).
    UnreachedFunction,
    /// A call of a function written in source whose name the unit's
    /// function table holds, but none of whose functions of that name is the
    /// call's callee (module, name and parameter types; PRD
    /// cross-module-lexical-scoping C-I8). Introduced by #11358 for a call
    /// relying on a parameter default of `undef`, which evaluation no longer
    /// misses since it stopped re-resolving calls by argument types.
    NoMatchingOverload,
    /// A call the existing compile left a built-in's call although it names
    /// a function written in source, not a built-in: in a function's body, a
    /// call of the function itself or of one declared after it, which the
    /// compile does not resolve and the evaluator answers undefined (#7686).
    UnresolvedCall,
    /// Two functions written in source that the unit reaches, with one name
    /// and the same parameter types, declared by different modules (two
    /// library modules' private `helper`s, say). The evaluator now looks a
    /// call up by its callee's module too (C-I8), so this refusal
    /// over-approximates; its removal is owned by #11206. The second output
    /// finds them
    /// ([`reify_eval_source::Unit::indistinguishable_functions`]).
    IndistinguishableFunctions,
    /// A call of a function with an optimized target, a compute call
    /// (docs/prds/fea-on-the-core.md 5.3), naming that target. Evaluated, it
    /// would answer the function's body in place of its compute target: a
    /// placeholder for the FEA targets, and for some others
    /// (`inverse_dynamics`, `input_shape`) a lowering written in source,
    /// refused all the same, since no compute call evaluates its body. A
    /// call of `solve_load_cases` is one. Leaf β₁ (#12311) builds the compute
    /// slot that answers it instead.
    ComputeCall { target: String },
    /// A built-in call given a shape, which a child kind answers
    /// (geometry-on-the-core 5.5), reached as an unnumbered make is, so its
    /// call child would have no name (#11382).
    UnnumberedCall,
    /// A member `/bodies` lists whose value is defined and no shape
    /// description. `bodies.rs` admits only a member whose table type is a
    /// shape, so this is a defect of that rule: the export set answers it
    /// rather than export a value that is no shape.
    BodyIsNoShape,
}
