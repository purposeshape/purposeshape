//! What each kind of this crate is declared with: the names of its
//! bindings, the snapshot inputs and places they name, and the marker a
//! root's declaration alone binds (PRD instances-on-the-core 5.1, layer 2,
//! "The seam to the core", for the kinds of its 5.4). One function builds
//! each input key, and nothing parses one back.
//!
//! Each builder below states in its own doc what the declaration it builds
//! binds, and each binding name's const what that binding holds.

use reify_core::{AutoSite, DefinitionName, PathKey, PathName};
use reify_eval_core::{Binding, Declaration, Hash128, Input, InputKey, KindId, Ref, Step};
use reify_eval_source::{BranchCondition, HandedIn, HandedPath, MeasureShape, ReadPlace};
use reify_ir::GeometryDescription;

use crate::auto_sites::AutosAt;
use crate::cell_result::CellResult;
use crate::content::content_of;
use crate::failure::{InstanceFailure, Unbuilt};
use crate::guards::GuardTest;
use crate::handed_arguments::LineFrom;
use crate::handed_placements::HandedPlacement;
use crate::kernel_slot::{CALL_NAME, DESCRIPTION, KernelChildren, call_argument};
use crate::kind_ids;
use crate::made_arguments::{MadeArgument, MadeArguments};
use crate::member_lists::MemberValues;
use crate::step_map;
use crate::subject_bindings::{self, SubjectNames};
use crate::tolerance_class::{OWN_TOLERANCE, TOLERANCE, ToleranceClass};
use crate::written_arguments::WrittenArguments;
use crate::written_braces::WrittenBraces;
use crate::written_port::WrittenPort;

/// A definition's member table.
pub(crate) const TABLE: &str = "table";
/// The definition table, `defs`.
pub(crate) const DEFS: &str = "defs";
/// The table of member kinds.
pub(crate) const MEMBER_KINDS: &str = "member_kinds";
/// The root marker: bound on a root's instance alone.
pub(crate) const AT_ROOT: &str = "at_root";
/// The program's definition names.
pub(crate) const NAMES: &str = "names";
/// The failure an unsupplied member answers.
pub(crate) const FAILURE: &str = "failure";
/// The instance a cell's unit reads its own names through.
pub(crate) const INSTANCE: &str = "instance";
/// The instance that wrote a sub's arguments, which a unit's `self` names
/// in braces.
pub(crate) const WRITER: &str = "writer";
/// The instance the braces of a line of arguments handed down by path are
/// written on, which a bare name in the line's units names; bound per line
/// ([`handed_binding`]) on an instance handed lines
/// ([`crate::handed_arguments`]).
pub(crate) const HANDED_INSTANCE: &str = "handed_instance";
/// The writer of the instance a handed line's braces are written on, which
/// `self` in the line's units names; bound per line beside
/// [`HANDED_INSTANCE`].
pub(crate) const HANDED_WRITER: &str = "handed_writer";
/// The instance a guarded argument handed down by path is read at, its
/// line's [`HANDED_INSTANCE`] passed on: bound only on a cell given one,
/// whose own default still reads its own [`INSTANCE`]
/// ([`crate::adapter::roots::Roots`]).
pub(crate) const ARGUMENT_INSTANCE: &str = "argument_instance";
/// The writer a guarded argument handed down by path reads `self` at, its
/// line's [`HANDED_WRITER`] passed on, beside [`ARGUMENT_INSTANCE`].
pub(crate) const ARGUMENT_WRITER: &str = "argument_writer";
/// Whether a cell is given a guarded argument handed down by path: a `()`
/// constant bound only on such a cell, which then reads its argument's
/// guard and unit through [`ARGUMENT_INSTANCE`] and [`ARGUMENT_WRITER`].
/// Its presence is all it says; which line the argument came from is in
/// those two bindings.
pub(crate) const ARGUMENT_HANDED: &str = "argument_handed";
/// The element a forall block's constraint is about, which its unit's
/// variable names.
pub(crate) const ELEMENT: &str = "element";
/// The unit of source a cell or a constraint evaluates.
pub(crate) const UNIT: &str = "unit";
/// The kinds of a geometry member's kernel children, a constant.
pub(crate) const KERNEL: &str = "kernel";
/// The placements a geometry member's argument is re-expressed by, outermost
/// first, a constant bound only on one with any
/// ([`crate::handed_placements`]): what it reads each sub's placement cell
/// by, below the places the argument is read through
/// ([`crate::handed_down`]).
pub(crate) const PLACEMENTS: &str = "placements";
/// The unit of a constraint's measure, the list of its comparisons' sides;
/// bound only on a constraint the second output gave a measure.
pub(crate) const MEASURE_UNIT: &str = "measure_unit";
/// The shape of a constraint's measure, a constant beside its unit.
pub(crate) const MEASURE_SHAPE: &str = "measure_shape";
/// The unit of a braces argument written under a guard, which the cell it
/// is given evaluates where that guard holds.
pub(crate) const GUARDED_ARGUMENT: &str = "guarded_argument";
/// A cell's own default unit, which a parameter given a guarded braces
/// argument evaluates where the argument's guard is false.
pub(crate) const DEFAULT: &str = "default";
/// The `k` of the braces guard of the argument a cell is given, a cell of
/// the cell's own instance; bound only on a cell given such an argument.
pub(crate) const ARGUMENT_GUARD: &str = "argument_guard";
/// The definition an instance is of.
pub(crate) const DEFINITION: &str = "definition";
/// The arguments a sub's declarer wrote.
pub(crate) const ARGUMENTS: &str = "arguments";
/// The members an instance's declarer wrote in its braces; bound only on
/// a sub written with braces and on an element of a keyed collection.
pub(crate) const BRACES: &str = "braces";
/// The parameters an instance's declarer wrote an argument for.
pub(crate) const GIVEN: &str = "given";
/// What a summary reads.
pub(crate) const READS: &str = "reads";
/// What an instance's value reads: its definition and its parameters.
pub(crate) const PARAMETERS: &str = "parameters";
/// What a list of member values reads, below its declarer.
pub(crate) const LISTED: &str = "listed";
/// The instance that declares a guarded member, whose guard cells it reads.
pub(crate) const DECLARER: &str = "declarer";
/// The guard tests of each declaration of a member's name, in table order,
/// each outermost first.
pub(crate) const DECLARATIONS: &str = "declarations";
/// A list collection's count cell, a cell of the collection's declarer.
pub(crate) const COUNT: &str = "count";
/// A keyed collection's entries: each key, with what its braces write.
pub(crate) const KEYS: &str = "keys";
/// The collection a forall block ranges over.
pub(crate) const COLLECTION: &str = "collection";
/// The unit of what a forall block over values ranges over: a range of
/// `Int`, or a list.
pub(crate) const VALUES: &str = "values";
/// The own place of a node that runs a unit, below which it declares the
/// instances its unit makes.
pub(crate) const PLACE: &str = "place";
/// The arguments an instance made by an expression was made with.
pub(crate) const MADE_ARGUMENTS: &str = "made_arguments";
/// The argument a cell of a made instance was made with.
pub(crate) const MADE_ARGUMENT: &str = "made_argument";
/// What a node's unit made, as a list of steps below the node.
pub(crate) const MADE: &str = "made";
/// The solve of the instance's declarer, which the instance's own solve is
/// passed; bound on a sub, a collection and a collection's element.
pub(crate) const DECLARER_SOLVES: &str = "declarer_solves";
/// The marker that an instance's declarer bound its solve, read in place of
/// that solve.
pub(crate) const GIVEN_SOLVES: &str = "given_solves";
/// What a solve decided for an unknown, below its instance's solve.
pub(crate) const DECISION: &str = "decision";
/// The guard tests an unknown written as an argument is present under
/// beyond its member's, outermost first, each the steps below its
/// declarer to a guard cell and the condition under which it holds: its
/// braces guard, a cell of the instance it is written for, and for a
/// claim each hop's guard tests, cells of the instances declaring the hops
/// ([`crate::argument_unknowns::ArgumentUnknown::written_under_tests`]).
pub(crate) const WRITTEN_UNDER: &str = "written_under";
/// The site of the unknown of the writer that a parameter given an `auto`
/// argument reads, below its writer.
pub(crate) const WRITERS_UNKNOWN: &str = "writers_unknown";
/// Where the constructor `auto`s of the cell's own unit are named, below
/// the instance its names are read through: for a cell under a braces
/// argument's guard, of its own default. Bound only on a cell whose unit
/// writes one that rule F anchors; the guarded argument's own unit is a
/// braces assignment, which is unanchored, and is evaluated with none.
pub(crate) const AUTOS_AT: &str = "autos_at";
/// The place of its instance a `constrained` node answers for: a member, or
/// a path handed on through the instance.
pub(crate) const SUBJECT: &str = "subject";
/// The paths the declaring instance is handed that tell the records of its
/// table apart ([`reify_eval_source::ByHanded::telling_apart`]).
pub(crate) const HANDED_IN: &str = "handed_in";
/// What a port's body writes ([`WrittenPort`]).
pub(crate) const PORT: &str = "port";

pub(crate) fn member_kinds_key() -> InputKey {
    InputKey::named("instances.member-kinds")
}

pub(crate) fn at_root_key() -> InputKey {
    InputKey::named("instances.at-root")
}

pub(crate) fn definition_names_key() -> InputKey {
    InputKey::named("instances.definition-names")
}

pub(crate) fn member_table_key(definition: &DefinitionName) -> InputKey {
    InputKey::named(format!(
        "instances.member-table[{}]",
        step_map::definition_text(definition)
    ))
}

/// The key of the class `definition`'s own body writes
/// ([`crate::tolerance_class::OwnClass`]).
pub(crate) fn own_tolerance_key(definition: &DefinitionName) -> InputKey {
    InputKey::named(format!(
        "instances.own-tolerance[{}]",
        step_map::definition_text(definition)
    ))
}

/// The value of the root marker input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct AtRoot;

/// The marker that an instance's declarer bound its solve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct GivenSolves;

/// `declaration`, of an instance its declarer gives its solve, at `solve`,
/// beside a constant marking it given ([`GivenSolves`]), which the
/// instance reads in place of that solve, so it never demands its
/// declarer's solve. A sub and a collection are given their declarer's
/// solve ([`member`]), and a collection passes it on to each element
/// ([`element`]); a root, a made instance, an opened one and a purpose
/// instance are given none.
fn given_solves(declaration: Declaration, solve: Binding) -> Declaration {
    declaration.bind(DECLARER_SOLVES, solve).bind(
        GIVEN_SOLVES,
        Binding::Constant(Input::of(GivenSolves, content_of(&GivenSolves))),
    )
}

/// The solve of its declarer's unknowns: of the kind `kind` the `solves`
/// row gives, bound its declarer as its instance and the declarer's writer
/// passed on, whose names a braces constraint reads and whose children the
/// report for a loop looks among for the solve's own place; and where
/// `given`, the declarer's own declarer's solve passed on. Where the
/// declarer has no writer (a root, a made or an opened instance), the
/// passed writer names nothing, and a read through it answers absent.
/// Unsupplied, naming the solve, where the row is empty.
pub(crate) fn solves(kind: Option<KindId>, given: bool) -> Declaration {
    let Some(kind) = kind else {
        return unsupplied(&InstanceFailure::NotBuilt(Unbuilt::Solve));
    };
    let passed = |name: &str| Binding::Passed(Ref::binding(name));
    let declaration = Declaration::new(kind)
        .bind(INSTANCE, Binding::Declarer(Vec::new()))
        .bind(WRITER, passed(WRITER));
    if given {
        return declaration.bind(DECLARER_SOLVES, passed(DECLARER_SOLVES));
    }
    declaration
}

/// An unknown, declared at `place` by its instance: a cell of the unknown
/// kind, bound the decision at its own step below its instance's solve,
/// and what an instance opened from its value is passed, as a cell holding
/// a value is ([`holding_a_value`]); one written as an argument under
/// guard tests beyond its member's, a braces guard or a claim's hop
/// guards, is bound them, `written_under`, each the steps below its
/// instance to a guard cell and its condition, outermost first. One under
/// none binds none, so its declaration is the same as before any was
/// written.
pub(crate) fn unknown(
    place: &UnitPlace<'_>,
    written_under: &[(Vec<Step>, BranchCondition)],
) -> Declaration {
    let declaration = holding_a_value(Declaration::new(kind_ids::UNKNOWN), place).bind(
        DECISION,
        Binding::Declarer(vec![step_map::solves(), place.step.clone()]),
    );
    if written_under.is_empty() {
        return declaration;
    }
    let tests = written_under.to_vec();
    let content = content_of(&tests);
    declaration
        .bind(DECLARER, Binding::Declarer(Vec::new()))
        .bind(WRITTEN_UNDER, Binding::Constant(Input::of(tests, content)))
}

/// The instance at the root of `definition`: its table, the table of
/// member kinds and the root marker, each a snapshot input; its definition,
/// as a constant; and `class`, its module's tolerance class or the default,
/// as a constant. No other declaration binds the root marker.
pub(crate) fn root_instance(definition: &DefinitionName, class: ToleranceClass) -> Declaration {
    Declaration::new(kind_ids::INSTANCE)
        .bind(TABLE, Binding::Input(member_table_key(definition)))
        .bind(MEMBER_KINDS, Binding::Input(member_kinds_key()))
        .bind(AT_ROOT, Binding::Input(at_root_key()))
        .bind(DEFINITION, definition_constant(definition))
        .bind(
            TOLERANCE,
            Binding::Constant(Input::of(class, class.content())),
        )
}

/// The tolerance class of its declarer, an instance of `definition`: its
/// definition's own, a snapshot input, else the class the instance is
/// given, passed on.
pub(crate) fn tolerance_class(definition: &DefinitionName) -> Declaration {
    Declaration::new(kind_ids::TOLERANCE_CLASS)
        .bind(OWN_TOLERANCE, Binding::Input(own_tolerance_key(definition)))
        .bind(TOLERANCE, Binding::Passed(Ref::binding(TOLERANCE)))
}

/// The class of the instance that declares a node: the place of its
/// `/tolerance`.
fn declarers_class() -> Binding {
    Binding::Declarer(vec![step_map::tolerance()])
}

/// The definition an instance is of, as a constant its declaration holds.
fn definition_constant(definition: &DefinitionName) -> Binding {
    Binding::Constant(Input::of(definition.clone(), content_of(definition)))
}

/// Where a cell's value comes from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum CellSource {
    /// Its own default, as the declaration of its name that rule E chooses
    /// gives it: one per declaration, in table order.
    Own(Vec<OwnDefault>),
    /// A call-form argument: the writer's unit at `unit`, the caller's
    /// expression, its names read at the writer, and where the constructor
    /// `auto`s it writes are named, if any.
    Call {
        unit: InputKey,
        autos_at: Option<AutosAt>,
    },
    /// A braces assignment: the writer's unit at `unit`, a bare name read at
    /// the cell's own instance and `self` at the writer.
    Braces { unit: InputKey },
    /// An argument handed down by path on the instance's line `line`
    /// ([`crate::handed_arguments`]): the line's writer's unit at `unit`, a
    /// bare name read at the instance the line's braces are written on and
    /// `self` at that instance's writer, both the instance's bindings for
    /// the line passed on.
    Handed { line: usize, unit: InputKey },
    /// An `auto` handed down by path on the instance's line `line`, a claim
    /// (leaf ψ₄, introduced by #12087): the unknown of the line's writer at
    /// `site`, read and passed on as `WritersUnknown` reads its writer's,
    /// the writer the instance's binding for the line.
    HandedUnknown { line: usize, site: AutoSite },
    /// A braces assignment under the braces guard `guard`, of the cell's
    /// instance: `argument` where the guard holds, else the default of the
    /// declaration rule E chooses among `defaults`, one per declaration of
    /// its name in table order. It binds no `unit`, since the guard decides
    /// which it evaluates: it binds the guard's `k` ([`ARGUMENT_GUARD`]) and
    /// what is on either side of it, a unit, its writer's unknown, its own
    /// decision or nothing, in its place.
    GuardedBraces {
        argument: GuardedArgument,
        guard: u64,
        defaults: Vec<GuardedDefault>,
    },
    /// An `auto` argument: the unknown of the writer at `site`, below the
    /// writer, which the cell reads and passes on. The cell binds the site
    /// and its writer.
    WritersUnknown { site: AutoSite },
    /// A sub's placement written `at auto`: the cell's own instance's
    /// unknown at `site`, read and passed on as `WritersUnknown` reads its
    /// writer's.
    OwnUnknown { site: AutoSite },
    /// A cell of a port's body: the unit at `unit`, its names read at the
    /// instance the port is passed, its declarer, where it was compiled.
    InPort { unit: InputKey },
    /// A parameter of an instance made by an expression: the argument it
    /// was made with, held as a constant ([`MADE_ARGUMENT`]).
    Made(MadeArgument),
}

/// What a cell evaluates where it is given no argument, as one declaration
/// of its name gives it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum OwnDefault {
    /// The unit at `unit` of the text of the instance's own definition, its
    /// names read at the cell's own instance, and where the constructor
    /// `auto`s it writes are named, if any.
    InDefinition {
        unit: InputKey,
        autos_at: Option<AutosAt>,
    },
    /// The unit at `unit` written in the instance's braces: a bare name
    /// read at the cell's own instance and `self` at the writer.
    InBraces { unit: InputKey },
    /// No unit: no value is given.
    Nothing,
}

/// What a parameter given an argument under a braces guard evaluates where
/// that guard holds.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum GuardedArgument {
    /// The writer's unit at this key, read as `Braces` reads it.
    Unit(InputKey),
    /// An argument handed down by path on the instance's line `line`: the
    /// line's writer's unit at `unit`, read as `Handed` reads it, under a
    /// guard of the instance the line's braces are written on.
    Handed { line: usize, unit: InputKey },
    /// The unknown of the writer at this site, as `WritersUnknown` reads it.
    WritersUnknown(AutoSite),
    /// An `auto` handed down by path on the instance's line `line`: the
    /// unknown of the line's writer at `site`, as `HandedUnknown` reads it,
    /// under a guard of the instance the line's braces are written on.
    HandedUnknown { line: usize, site: AutoSite },
}

/// What a parameter given an argument under a braces guard evaluates where
/// that guard is false.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum GuardedDefault {
    /// Its own default, the unit at `unit`, and where the constructor
    /// `auto`s it writes are named, if any.
    Unit {
        unit: InputKey,
        autos_at: Option<AutosAt>,
    },
    /// Its own default `auto`: the decision its instance's solve made for
    /// it, at its own step below that solve.
    Decision,
    /// Nothing: no value is given.
    Nothing,
}

/// Where a node that runs a unit is: whether the instance that declares it
/// is a root, its step below its declarer, the subjects its unit may read,
/// those of the purpose instance it is declared in, if any, and whether its
/// declarer is an instance, whose `/tolerance` is the node's class, or a
/// node that passes its own class on. Every node that runs a unit or holds
/// a value, and a geometry member, binds that class as a place, never a
/// value, so only the kinds that read the class are keyed by it.
pub(crate) struct UnitPlace<'s> {
    pub(crate) at_root: bool,
    pub(crate) step: &'s Step,
    pub(crate) subjects: &'s SubjectNames,
    pub(crate) by_an_instance: bool,
}

impl<'s> UnitPlace<'s> {
    /// The place of a node declared by a node that is no instance, which
    /// passes on what it was bound, `subjects` and its class among it.
    pub(crate) fn below_a_node(step: &'s Step, subjects: &'s SubjectNames) -> UnitPlace<'s> {
        UnitPlace {
            at_root: false,
            step,
            subjects,
            by_an_instance: false,
        }
    }

    /// The node's tolerance class: its declaring instance's `/tolerance`,
    /// or its declaring node's class passed on.
    fn class(&self) -> Binding {
        if self.by_an_instance {
            declarers_class()
        } else {
            Binding::Passed(Ref::binding(TOLERANCE))
        }
    }
}

/// `declaration`, of a node that runs a unit at `place`: bound the
/// definition table and the table of member kinds, as a sub binds them
/// ([`member`]), which an instance its unit makes is passed, its own place,
/// below which it declares that instance, and, inside a purpose instance,
/// each subject its unit may read passed on. The nodes that run a unit are
/// a cell, a constraint, a forall block over values and each constraint a
/// forall block declares; a forall block over a collection is bound so
/// too, and its constraints pass it all on.
pub(crate) fn running_a_unit(declaration: Declaration, place: &UnitPlace<'_>) -> Declaration {
    let declaration = holding_a_value(declaration, place)
        .bind(PLACE, Binding::Declarer(vec![place.step.clone()]));
    subject_bindings::pass_on(declaration, place.subjects)
}

/// `declaration`, of a node at `place` that may open a structure value it
/// holds: bound the definition table, the table of member kinds and its
/// tolerance class, which the instance it opens is passed.
fn holding_a_value(declaration: Declaration, place: &UnitPlace<'_>) -> Declaration {
    declaration
        .bind(DEFS, definition_table_binding(place.at_root))
        .bind(MEMBER_KINDS, Binding::Passed(Ref::binding(MEMBER_KINDS)))
        .bind(TOLERANCE, place.class())
}

/// The definition table as a node declared by an instance that is a root
/// or not binds it: a place below the root, or passed on.
fn definition_table_binding(at_root: bool) -> Binding {
    if at_root {
        Binding::Declarer(vec![step_map::defs()])
    } else {
        Binding::Passed(Ref::binding(DEFS))
    }
}

/// The instance a unit made below its maker: the instance kind, passed its
/// maker's definition table and table of member kinds, its table read
/// through that definition table, holding `definition` and the
/// `arguments` it was made with as constants, and given its maker's
/// tolerance class, passed on. It binds no writer, no root marker, no
/// guards and no solve of its maker's.
pub(crate) fn made_instance(definition: &DefinitionName, arguments: &MadeArguments) -> Declaration {
    let passed = |name: &str| Binding::Passed(Ref::binding(name));
    Declaration::new(kind_ids::INSTANCE)
        .bind(DEFS, passed(DEFS))
        .bind(MEMBER_KINDS, passed(MEMBER_KINDS))
        .bind(TOLERANCE, passed(TOLERANCE))
        .bind(
            TABLE,
            Binding::Passed(Ref::binding(DEFS).step(step_map::definition(definition))),
        )
        .bind(DEFINITION, definition_constant(definition))
        .bind(
            MADE_ARGUMENTS,
            Binding::Constant(Input::of(arguments.clone(), arguments.content())),
        )
}

/// The instance opened from a structure value of `definition`, made with
/// the value's fields as `arguments`: bound as a made instance is, so its
/// guards, member lists and verdict on its arguments follow the parameters
/// the value carries.
pub(crate) fn opened_instance(
    definition: &DefinitionName,
    arguments: &MadeArguments,
) -> Declaration {
    made_instance(definition, arguments)
}

/// The step of each instance a node's unit made, below that node, in the
/// order made: what the node's list of what it made is handed, and what
/// that list answers.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct MadeList(pub(crate) Vec<Step>);

impl MadeList {
    pub(crate) fn content(&self) -> Hash128 {
        content_of(self)
    }
}

/// The list of what its declarer's unit made, holding the made instances'
/// steps, `made`, as a constant.
pub(crate) fn made_list(made: &MadeList) -> Declaration {
    Declaration::new(kind_ids::MADE_LIST).bind(
        MADE,
        Binding::Constant(Input::of(made.clone(), made.content())),
    )
}

/// A cell, declared at `place` by its instance, as `source` says.
pub(crate) fn cell(source: &CellSource, place: &UnitPlace<'_>) -> Declaration {
    bound_like_a_cell(Declaration::new(kind_ids::CELL), source, place)
}

/// A geometry member, declared at `place` by its instance, bound as a cell
/// from `source` is, and, as a constant, the kinds of its kernel children
/// the kernel slot names, `kernel`. One given an argument re-expressed by
/// `placements` is bound them too, as one constant, and reads each from the
/// instance the argument's braces are written on or from its writer, as
/// [`HandedPlacement`] says. Of the two, what reading the argument itself
/// does not need is bound here: a call-form argument is read at its writer,
/// bound as its instance, and a claim at its writer alone.
pub(crate) fn geometry_member(
    source: &CellSource,
    kernel: KernelChildren,
    placements: &[HandedPlacement],
    place: &UnitPlace<'_>,
) -> Declaration {
    let declaration = bound_like_a_cell(Declaration::new(kind_ids::GEOMETRY_MEMBER), source, place)
        .bind(
            KERNEL,
            Binding::Constant(Input::of(kernel, kernel.content())),
        )
        .bind(TOLERANCE, place.class());
    if placements.is_empty() {
        return declaration;
    }
    let placements = placements.to_vec();
    let content = content_of(&placements);
    let declaration = declaration.bind(
        PLACEMENTS,
        Binding::Constant(Input::of(placements, content)),
    );
    match source {
        CellSource::Call { .. } => declaration.bind(WRITER, Binding::Passed(Ref::binding(WRITER))),
        CellSource::HandedUnknown { line, .. } => declaration.bind(
            INSTANCE,
            Binding::Passed(Ref::binding(handed_binding(HANDED_INSTANCE, *line))),
        ),
        CellSource::Braces { .. }
        | CellSource::GuardedBraces { .. }
        | CellSource::Handed { .. }
        | CellSource::WritersUnknown { .. }
        | CellSource::Own(_)
        | CellSource::OwnUnknown { .. }
        | CellSource::InPort { .. }
        | CellSource::Made(_) => declaration,
    }
}

/// A kernel child of a geometry member, of the kind `kind` the kernel slot
/// names, bound the member's `description` as a constant.
pub(crate) fn kernel_child(kind: KindId, description: &GeometryDescription) -> Declaration {
    Declaration::new(kind).bind(
        DESCRIPTION,
        Binding::Constant(Input::of(
            description.clone(),
            content_of(&description.content()),
        )),
    )
}

/// A geometry member's `mesh`, of the kind `kind` the kernel slot names:
/// bound as [`kernel_child`] binds, and passed the member's tolerance
/// class, which it tessellates at and the member never reads.
pub(crate) fn mesh_child(kind: KindId, description: &GeometryDescription) -> Declaration {
    kernel_child(kind, description).bind(TOLERANCE, Binding::Passed(Ref::binding(TOLERANCE)))
}

/// A call child of the kind `kind` the kernel slot names for the built-in
/// `name`, declared below the node whose unit asks it to answer the call,
/// bound the name and each of `arguments`, in order, as constants
/// ([`crate::kernel_slot::call_argument`]): what the call is given alone,
/// so equal calls at two places are declared alike.
pub(crate) fn call_child(kind: KindId, name: &str, arguments: &[reify_ir::Value]) -> Declaration {
    let named = Declaration::new(kind).bind(
        CALL_NAME,
        Binding::Constant(Input::of(name.to_string(), content_of(&name))),
    );
    arguments
        .iter()
        .enumerate()
        .fold(named, |declaration, (index, argument)| {
            declaration.bind(
                call_argument(index),
                Binding::Constant(Input::of(
                    argument.clone(),
                    content_of(&argument.content_hash()),
                )),
            )
        })
}

/// A member of `kind`, a kind supplied from outside this crate, such as a
/// geometry member whose row names one, declared at `place` by its
/// instance with exactly the bindings a cell from `source` has, its own
/// unit, instance and writer as the place it is written in says, so it
/// reads what a cell reads.
pub(crate) fn supplied(kind: KindId, source: &CellSource, place: &UnitPlace<'_>) -> Declaration {
    bound_like_a_cell(Declaration::new(kind), source, place)
}

/// `declaration`, of a node declared at `place` by its instance, bound what
/// a cell from `source` is bound.
fn bound_like_a_cell(
    declaration: Declaration,
    source: &CellSource,
    place: &UnitPlace<'_>,
) -> Declaration {
    let runs = |declaration| running_a_unit(declaration, place);
    let own_instance = Binding::Declarer(Vec::new());
    let writer = Binding::Passed(Ref::binding(WRITER));
    match source {
        CellSource::Own(defaults) => defaults
            .iter()
            .zip(Position::each(defaults.len()))
            .fold(declaration, |declaration, (default, position)| {
                defaulting(declaration, default, position, place)
            }),
        CellSource::Call { unit, autos_at } => writing_autos(
            runs(declaration)
                .bind(UNIT, Binding::Input(unit.clone()))
                .bind(INSTANCE, writer),
            autos_at.as_ref(),
            Position::Only,
        ),
        CellSource::Braces { unit } => defaulting(
            declaration,
            &OwnDefault::InBraces { unit: unit.clone() },
            Position::Only,
            place,
        ),
        CellSource::InPort { unit } => runs(declaration)
            .bind(UNIT, Binding::Input(unit.clone()))
            .bind(INSTANCE, Binding::Passed(Ref::binding(INSTANCE))),
        CellSource::Handed { line, unit } => runs(declaration)
            .bind(UNIT, Binding::Input(unit.clone()))
            .bind(
                INSTANCE,
                Binding::Passed(Ref::binding(handed_binding(HANDED_INSTANCE, *line))),
            )
            .bind(
                WRITER,
                Binding::Passed(Ref::binding(handed_binding(HANDED_WRITER, *line))),
            ),
        CellSource::GuardedBraces {
            argument,
            guard,
            defaults,
        } => {
            let guarded = runs(declaration)
                .bind(INSTANCE, own_instance)
                .bind(WRITER, writer)
                .bind(
                    ARGUMENT_GUARD,
                    Binding::Constant(Input::of(*guard, content_of(guard))),
                )
                .bind(AT_ROOT, Binding::Passed(Ref::binding(AT_ROOT)));
            let guarded = match argument {
                GuardedArgument::Unit(unit) => {
                    guarded.bind(GUARDED_ARGUMENT, Binding::Input(unit.clone()))
                }
                GuardedArgument::Handed { line, unit } => handed_argument(guarded, *line)
                    .bind(GUARDED_ARGUMENT, Binding::Input(unit.clone())),
                GuardedArgument::WritersUnknown(site) => writers_unknown(guarded, site),
                GuardedArgument::HandedUnknown { line, site } => {
                    writers_unknown(handed_argument(guarded, *line), site)
                }
            };
            defaults.iter().zip(Position::each(defaults.len())).fold(
                guarded,
                |guarded, (default, position)| match default {
                    GuardedDefault::Unit { unit, autos_at } => writing_autos(
                        guarded.bind(at_position(DEFAULT, position), Binding::Input(unit.clone())),
                        autos_at.as_ref(),
                        position,
                    ),
                    GuardedDefault::Decision => guarded.bind(
                        at_position(DECISION, position),
                        Binding::Declarer(vec![step_map::solves(), place.step.clone()]),
                    ),
                    GuardedDefault::Nothing => guarded,
                },
            )
        }
        CellSource::WritersUnknown { site } => {
            writers_unknown(holding_a_value(declaration, place), site).bind(WRITER, writer)
        }
        CellSource::HandedUnknown { line, site } => {
            writers_unknown(holding_a_value(declaration, place), site).bind(
                WRITER,
                Binding::Passed(Ref::binding(handed_binding(HANDED_WRITER, *line))),
            )
        }
        CellSource::OwnUnknown { site } => {
            writers_unknown(holding_a_value(declaration, place), site).bind(WRITER, own_instance)
        }
        CellSource::Made(argument) => holding_a_value(declaration, place).bind(
            MADE_ARGUMENT,
            Binding::Constant(Input::of(argument.clone(), content_of(argument))),
        ),
    }
}

/// `declaration`, of a cell declared at `place` by its instance, bound the
/// own default `default` of the declaration at `position` of its name: its
/// unit and what that unit's names are read through, or, with no unit, the
/// root marker passed from its instance.
fn defaulting(
    declaration: Declaration,
    default: &OwnDefault,
    position: Position,
    place: &UnitPlace<'_>,
) -> Declaration {
    let runs = |declaration| running_a_unit(declaration, place);
    let unit = |declaration: Declaration, unit: &InputKey| {
        runs(declaration)
            .bind(at_position(UNIT, position), Binding::Input(unit.clone()))
            .bind(INSTANCE, Binding::Declarer(Vec::new()))
    };
    match default {
        OwnDefault::InDefinition {
            unit: default,
            autos_at,
        } => writing_autos(unit(declaration, default), autos_at.as_ref(), position),
        OwnDefault::InBraces { unit: default } => {
            unit(declaration, default).bind(WRITER, Binding::Passed(Ref::binding(WRITER)))
        }
        OwnDefault::Nothing => declaration.bind(AT_ROOT, Binding::Passed(Ref::binding(AT_ROOT))),
    }
}

/// `declaration`, of a cell whose unit, of the declaration at `position` of
/// its name, writes constructor `auto`s named at `autos_at`, where it writes
/// any: bound only there, so that cells of equal units writing none stay
/// equal in content.
fn writing_autos(
    declaration: Declaration,
    autos_at: Option<&AutosAt>,
    position: Position,
) -> Declaration {
    match autos_at {
        Some(autos_at) => declaration.bind(
            at_position(AUTOS_AT, position),
            Binding::Constant(Input::of(autos_at.clone(), content_of(autos_at))),
        ),
        None => declaration,
    }
}

/// `declaration`, of a cell under a guard of the instance its handed line
/// `line`'s braces are written on, bound that instance and its writer, the
/// instance's bindings for the line passed on, as what the guarded argument
/// is read through.
fn handed_argument(declaration: Declaration, line: usize) -> Declaration {
    declaration
        .bind(
            ARGUMENT_HANDED,
            Binding::Constant(Input::of((), content_of(&()))),
        )
        .bind(
            ARGUMENT_INSTANCE,
            Binding::Passed(Ref::binding(handed_binding(HANDED_INSTANCE, line))),
        )
        .bind(
            ARGUMENT_WRITER,
            Binding::Passed(Ref::binding(handed_binding(HANDED_WRITER, line))),
        )
}

/// `declaration`, of a cell that reads the unknown of its writer at `site`.
fn writers_unknown(declaration: Declaration, site: &AutoSite) -> Declaration {
    declaration.bind(
        WRITERS_UNKNOWN,
        Binding::Constant(Input::of(site.clone(), content_of(site))),
    )
}

/// Where a constraint's verdict, or a forall block's body, comes from,
/// with its measure where the second output gave it one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum ConstraintSource {
    /// The unit at `unit`, its names read at the constraint's own instance.
    Own {
        unit: InputKey,
        measure: Option<MeasureSource>,
    },
    /// A constraint written in a sub's braces: the writer's unit at `unit`,
    /// a bare name read at the constraint's own instance and `self` at the
    /// writer.
    Braces {
        unit: InputKey,
        measure: Option<MeasureSource>,
    },
}

/// A constraint's measure as the second output built it: the unit at
/// `unit`, of the same definition's units as the constraint's own, and
/// the shape that pairs its list of sides with the comparisons. A
/// constraint that has one, its own, written in braces or a forall
/// block's, binds its unit and, as a constant, its shape ([`measured`]); a
/// forall block passes both on to its constraints.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct MeasureSource {
    pub(crate) unit: InputKey,
    pub(crate) shape: MeasureShape,
}

/// A constraint, declared at `place` by its instance, as `source` says:
/// bound its unit and its own instance, as a cell of its own unit is, and,
/// written in a sub's braces, the writer passed on, as a braces cell is;
/// and what a node that runs a unit is bound ([`running_a_unit`]).
pub(crate) fn constraint(source: &ConstraintSource, place: &UnitPlace<'_>) -> Declaration {
    running_a_unit(
        of_source(Declaration::new(kind_ids::CONSTRAINT), source),
        place,
    )
}

/// `declaration` evaluating the unit `source` names, its names read as
/// `source` says, bound its measure where it has one.
fn of_source(declaration: Declaration, source: &ConstraintSource) -> Declaration {
    match source {
        ConstraintSource::Own { unit, measure } => {
            measured(own_unit(declaration, unit), measure.as_ref())
        }
        ConstraintSource::Braces { unit, measure } => measured(
            own_unit(declaration, unit).bind(WRITER, Binding::Passed(Ref::binding(WRITER))),
            measure.as_ref(),
        ),
    }
}

/// `declaration` bound the unit and shape of `measure`, where there is
/// one.
fn measured(declaration: Declaration, measure: Option<&MeasureSource>) -> Declaration {
    let Some(MeasureSource { unit, shape }) = measure else {
        return declaration;
    };
    declaration
        .bind(MEASURE_UNIT, Binding::Input(unit.clone()))
        .bind(
            MEASURE_SHAPE,
            Binding::Constant(Input::of(shape.clone(), content_of(shape))),
        )
}

/// The measure of its declarer, a constraint that gave a verdict (PRD
/// solve-on-the-core 5.6, leaf ε₁ #11838): passed the constraint's measure
/// unit and shape, the instance, writer and element its names are read
/// through, the definition table, the table of member kinds and each of
/// `subjects`, so it reads every name where its constraint does; and its
/// own place, below which it declares each instance its unit makes. So
/// own, braces and element constraints share one rule.
pub(crate) fn measure(subjects: &SubjectNames) -> Declaration {
    let passed = |name: &str| Binding::Passed(Ref::binding(name));
    let declaration = Declaration::new(kind_ids::MEASURE)
        .bind(MEASURE_UNIT, passed(MEASURE_UNIT))
        .bind(MEASURE_SHAPE, passed(MEASURE_SHAPE))
        .bind(INSTANCE, passed(INSTANCE))
        .bind(WRITER, passed(WRITER))
        .bind(ELEMENT, passed(ELEMENT))
        .bind(DEFS, passed(DEFS))
        .bind(MEMBER_KINDS, passed(MEMBER_KINDS))
        .bind(TOLERANCE, passed(TOLERANCE))
        .bind(PLACE, Binding::Declarer(vec![step_map::measure()]));
    subject_bindings::pass_on(declaration, subjects)
}

/// The node that passes on the unit at `key`: a child a solve declares to
/// read a unit by its key (solve-on-the-core κ₁ #11846,
/// [`crate::unit_node`]).
pub(crate) fn unit_input(key: &InputKey) -> Declaration {
    Declaration::new(kind_ids::UNIT).bind(UNIT, Binding::Input(key.clone()))
}

/// `declaration` evaluating `unit`, its names read at its declarer.
fn own_unit(declaration: Declaration, unit: &InputKey) -> Declaration {
    declaration
        .bind(UNIT, Binding::Input(unit.clone()))
        .bind(INSTANCE, Binding::Declarer(Vec::new()))
}

/// A parameter its instance's declarer wrote an argument for: the `k` of
/// the braces guard that argument is written under, if any, whether the
/// instance's table declares that name anywhere, and, for an argument
/// written by path, the subs the path passes through below the instance,
/// outermost first (empty for one written by name).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Given {
    pub(crate) parameter: PathName,
    pub(crate) argument_guard: Option<u64>,
    pub(crate) declared: bool,
    pub(crate) through: Vec<PathName>,
}

/// The built-in verdict on its declarer's arguments: bound that instance,
/// and handed, as a constant, `given`, the parameters written an argument
/// for, none at a root, so it never reads the instance's own result to
/// learn them.
pub(crate) fn arguments_verdict(given: &[Given]) -> Declaration {
    let given = given.to_vec();
    let content = content_of(&given);
    Declaration::new(kind_ids::ARGUMENTS_VERDICT)
        .bind(INSTANCE, Binding::Declarer(Vec::new()))
        .bind(GIVEN, Binding::Constant(Input::of(given, content)))
}

/// What a summary is told to read, each a step of its declarer: each
/// constraint, whose verdict it reads; each member that is an instance, a
/// collection or a port, whose summary it reads; every other member; each cell that
/// is no member, a guard cell or a count cell, whose failure only it
/// counts; each forall block, whose summary it reads into its
/// constraints; and each purpose instance, whose summary it reads into its
/// purposes. The verdict on arguments is a fixed child of every
/// instance, which it reads untold, as it reads the list of what each
/// constraint, forall block, other member and cell that is no member made.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct SummaryReads {
    pub(crate) constraints: Vec<Step>,
    pub(crate) instances: Vec<Step>,
    pub(crate) others: Vec<Step>,
    pub(crate) non_member_cells: Vec<Step>,
    pub(crate) blocks: Vec<Step>,
    pub(crate) purposes: Vec<Step>,
    /// Whether it reads the instance's planning node, `solves`: where the
    /// instance writes an unknown or an objective (PRD solve-on-the-core
    /// 5.4).
    pub(crate) solves: bool,
    /// The instance's unknown cells: each member that reads its solve's
    /// decision, its definition's then its braces', then each unknown
    /// written as an argument (PRD solve-on-the-core 5.8, leaf η #11843).
    /// Each is also in `others` or `non_member_cells`, where its failure
    /// and its presence are counted.
    pub(crate) unknowns: Vec<Step>,
}

/// The summary of its declarer: bound that instance, and handed, as a
/// constant, the steps it reads, `reads`, which the instance gives it, so
/// it never reads the instance's own result to learn them.
pub(crate) fn summary(reads: &SummaryReads) -> Declaration {
    Declaration::new(kind_ids::SUMMARY)
        .bind(INSTANCE, Binding::Declarer(Vec::new()))
        .bind(
            READS,
            Binding::Constant(Input::of(reads.clone(), content_of(reads))),
        )
}

/// What an instance's value is handed: its definition, the name of each of
/// its parameters, in table order, and each value handed on through it to a
/// parameter further down (introduced by #13178).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct AsValueReads {
    pub(crate) definition: DefinitionName,
    pub(crate) parameters: Vec<PathName>,
    pub(crate) handed: Vec<HandedOn>,
}

/// A value handed on through an instance by `path`, and whether the
/// argument that holds for it is written under a braces guard, so that it is
/// given only where that guard holds.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct HandedOn {
    pub(crate) path: HandedPath,
    pub(crate) guarded: bool,
}

/// The value of its declarer: bound that instance, and handed, as a
/// constant, what `reads` says it carries.
pub(crate) fn as_value(reads: &AsValueReads) -> Declaration {
    Declaration::new(kind_ids::AS_VALUE)
        .bind(INSTANCE, Binding::Declarer(Vec::new()))
        .bind(
            PARAMETERS,
            Binding::Constant(Input::of(reads.clone(), content_of(reads))),
        )
}

/// A port, declared at `place` by its instance, holding what its body
/// writes, `port`: bound that instance, the definition table and the table
/// of member kinds as a member is, and each subject passed on, which the
/// cells it declares pass on in turn.
pub(crate) fn port(port: &WrittenPort, place: &UnitPlace<'_>) -> Declaration {
    let declaration = holding_a_value(Declaration::new(kind_ids::PORT), place)
        .bind(INSTANCE, Binding::Declarer(Vec::new()))
        .bind(
            PORT,
            Binding::Constant(Input::of(port.clone(), port.content())),
        );
    subject_bindings::pass_on(declaration, place.subjects)
}

/// What its declarer tells a solve: passed the declarer's table,
/// definition, and the arguments and braces it was given, which a root,
/// and a list's element, was not, each as the declarer's declaration at
/// `position` binds it; or the arguments it was made with; and the table of
/// member kinds the declarer declares its members by, from which it records
/// each member's and constraint's formula. It reads nothing evaluated.
pub(crate) fn problem(position: Position) -> Declaration {
    let chosen = |name: &str| Binding::Passed(Ref::binding(at_position(name, position)));
    Declaration::new(kind_ids::PROBLEM)
        .bind(TABLE, chosen(TABLE))
        .bind(DEFINITION, chosen(DEFINITION))
        .bind(ARGUMENTS, chosen(ARGUMENTS))
        .bind(BRACES, chosen(BRACES))
        .bind(
            MADE_ARGUMENTS,
            Binding::Passed(Ref::binding(MADE_ARGUMENTS)),
        )
        .bind(MEMBER_KINDS, Binding::Passed(Ref::binding(MEMBER_KINDS)))
}

/// Whether what `subject` names of the declaring instance is constrained:
/// passed the instance's table and definition, as its problem is at
/// `position`, bound to the instance, whose guard cells it reads, and
/// holding as constants `subject` and `handed`, by which it picks the record
/// of the table.
pub(crate) fn constrained(
    subject: &ReadPlace,
    handed: &HandedIn,
    position: Position,
) -> Declaration {
    let chosen = |name: &str| Binding::Passed(Ref::binding(at_position(name, position)));
    Declaration::new(kind_ids::CONSTRAINED)
        .bind(DECLARER, Binding::Declarer(Vec::new()))
        .bind(TABLE, chosen(TABLE))
        .bind(DEFINITION, chosen(DEFINITION))
        .bind(
            SUBJECT,
            Binding::Constant(Input::of(subject.clone(), content_of(subject))),
        )
        .bind(
            HANDED_IN,
            Binding::Constant(Input::of(handed.clone(), content_of(handed))),
        )
}

/// A list of the values `values` names, below its declarer: bound its
/// declarer, and holding what it lists as a constant.
pub(crate) fn member_values(values: &MemberValues) -> Declaration {
    Declaration::new(kind_ids::MEMBER_VALUES)
        .bind(INSTANCE, Binding::Declarer(Vec::new()))
        .bind(
            LISTED,
            Binding::Constant(Input::of(values.clone(), content_of(values))),
        )
}

/// What a sub instantiates: its definition, the arguments its declarer
/// wrote, with the lines handed down to it, the members it wrote in the
/// sub's braces, if it wrote braces, and where each handed line's bindings
/// come from, in line order.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Instantiation {
    pub(crate) definition: DefinitionName,
    pub(crate) arguments: WrittenArguments,
    pub(crate) braces: Option<WrittenBraces>,
    pub(crate) handed: Vec<LineFrom>,
}

/// What a collection is: its elements' definition, with the arguments its
/// declarer wrote, and how many elements it has.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Collection {
    pub(crate) elements: Instantiation,
    pub(crate) by: CollectionBy,
}

/// How many elements a collection has.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum CollectionBy {
    /// A list: as many as the count cell of the collection of this name
    /// says.
    Count(PathName),
    /// Keyed: one per entry, in source order.
    Keys(Vec<WrittenEntry>),
}

/// What one entry of a keyed collection wrote for its element: the
/// arguments its braces write, and the members they write besides.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct WrittenEntry {
    pub(crate) key: PathKey,
    pub(crate) arguments: WrittenArguments,
    pub(crate) braces: Option<WrittenBraces>,
}

/// A collection, declared by an instance that is a root or not: as a sub of
/// its elements' definition is ([`member`]), binding where its count is, a
/// count cell of its declarer, for a list, or its entries, for a keyed one.
pub(crate) fn collection(collection: &Collection, at_root: bool) -> Declaration {
    let declaration = member(
        kind_ids::COLLECTION,
        std::slice::from_ref(&collection.elements),
        at_root,
    );
    match &collection.by {
        CollectionBy::Count(name) => {
            declaration.bind(COUNT, Binding::Declarer(vec![step_map::count(name)]))
        }
        CollectionBy::Keys(entries) => declaration.bind(
            KEYS,
            Binding::Constant(Input::of(entries.clone(), content_of(entries))),
        ),
    }
}

/// An element of a collection: an instance of `definition`, given what its
/// `entry` wrote, as a sub is given what its declarer wrote; a list's
/// elements have no entry. Its definition table, member table, table of
/// member kinds, writer, tolerance class and declarer's solve are its
/// collection's, passed on; it is no root and is under no guard.
pub(crate) fn element(definition: &DefinitionName, entry: Option<&WrittenEntry>) -> Declaration {
    let passed = |name: &str| Binding::Passed(Ref::binding(name));
    let declaration = Declaration::new(kind_ids::INSTANCE)
        .bind(DEFS, passed(DEFS))
        .bind(MEMBER_KINDS, passed(MEMBER_KINDS))
        .bind(TABLE, passed(TABLE))
        .bind(DEFINITION, definition_constant(definition))
        .bind(WRITER, passed(WRITER))
        .bind(TOLERANCE, passed(TOLERANCE));
    let declaration = given_solves(declaration, passed(DECLARER_SOLVES));
    match entry {
        Some(entry) => written(
            declaration,
            &entry.arguments,
            entry.braces.as_ref(),
            Position::Only,
        ),
        None => declaration,
    }
}

/// `declaration` holding what its instance's declarer wrote for it in the
/// declaration at `position` of its name: the `arguments`, and the
/// `braces` where it wrote braces.
fn written(
    declaration: Declaration,
    arguments: &WrittenArguments,
    braces: Option<&WrittenBraces>,
    position: Position,
) -> Declaration {
    let declaration = declaration.bind(
        at_position(ARGUMENTS, position),
        Binding::Constant(Input::of(arguments.clone(), arguments.content())),
    );
    match braces {
        Some(braces) => declaration.bind(
            at_position(BRACES, position),
            Binding::Constant(Input::of(braces.clone(), braces.content())),
        ),
        None => declaration,
    }
}

/// Where the collection a forall block ranges over is, as core steps.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum CollectionAt {
    /// Below the instance that declares the block.
    Instance(Vec<Step>),
    /// Below that instance's writer.
    Writer(Vec<Step>),
}

impl CollectionAt {
    fn binding(&self) -> Binding {
        match self {
            CollectionAt::Instance(steps) => Binding::Declarer(steps.clone()),
            CollectionAt::Writer(steps) => Binding::Passed(
                steps
                    .iter()
                    .fold(Ref::binding(WRITER), |at, step| at.step(step.clone())),
            ),
        }
    }
}

/// A forall block, declared at `place` by its instance, whose body is the
/// unit `body` names, bound as a constraint is, its own instance and,
/// written in braces, the writer passed on, and as a node that runs a unit
/// is, which its constraints pass on; and the collection it ranges over,
/// at `over`, below its instance or passed through its writer.
pub(crate) fn forall_block(
    body: &ConstraintSource,
    over: &CollectionAt,
    place: &UnitPlace<'_>,
) -> Declaration {
    let declaration = of_source(Declaration::new(kind_ids::FORALL_BLOCK), body);
    running_a_unit(declaration, place).bind(COLLECTION, over.binding())
}

/// The constraint a forall block declares about the element at `element`
/// of its collection: its block's body, its names read at its block's
/// instance and writer, and the block's `subjects`, and its variable the
/// element.
pub(crate) fn element_constraint(element: &Step, subjects: &SubjectNames) -> Declaration {
    block_constraint(element, subjects).bind(
        ELEMENT,
        Binding::Passed(Ref::binding(COLLECTION).step(element.clone())),
    )
}

/// A forall block over the values of the unit at `values`, a range of
/// `Int` or a list, declared at `place` by its instance, whose body is the
/// unit `body` names: bound its body, instance and writer as
/// [`forall_block`] is, and that unit.
pub(crate) fn forall_values(
    body: &ConstraintSource,
    values: &InputKey,
    place: &UnitPlace<'_>,
) -> Declaration {
    let declaration = of_source(Declaration::new(kind_ids::FORALL_VALUES), body);
    running_a_unit(declaration, place).bind(VALUES, Binding::Input(values.clone()))
}

/// The constraint a forall block over values declares about `value`, at
/// `position`: its block's body, its names read at its block's instance,
/// writer and `subjects`, and its variable the value, a constant.
pub(crate) fn value_constraint(
    value: &CellResult,
    position: &Step,
    subjects: &SubjectNames,
) -> Declaration {
    block_constraint(position, subjects).bind(
        ELEMENT,
        Binding::Constant(Input::of(value.clone(), value.content())),
    )
}

/// A constraint a forall block declares at `step`, before its element: the
/// block's body, its measure, instance and writer passed on, and, as a node that runs a
/// unit, the block's definition table, table of member kinds and
/// `subjects`. A block not written in braces binds no writer, so on its
/// constraints the writer names nothing, which a unit written outside
/// braces never reads.
fn block_constraint(step: &Step, subjects: &SubjectNames) -> Declaration {
    let declaration = Declaration::new(kind_ids::CONSTRAINT)
        .bind(UNIT, Binding::Passed(Ref::binding(UNIT)))
        .bind(MEASURE_UNIT, Binding::Passed(Ref::binding(MEASURE_UNIT)))
        .bind(MEASURE_SHAPE, Binding::Passed(Ref::binding(MEASURE_SHAPE)))
        .bind(INSTANCE, Binding::Passed(Ref::binding(INSTANCE)))
        .bind(WRITER, Binding::Passed(Ref::binding(WRITER)));
    running_a_unit(declaration, &UnitPlace::below_a_node(step, subjects))
}

/// Which of a name's declarations its node is: its only one, or the one at
/// a position among several, in table order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Position {
    Only,
    Of(usize),
}

impl Position {
    /// The position of the declaration at `index` of `count` declarations
    /// of one name: its only one where it has one.
    pub(crate) fn among(index: usize, count: usize) -> Position {
        if count == 1 {
            Position::Only
        } else {
            Position::Of(index)
        }
    }

    /// The position of each of `count` declarations of one name, in table
    /// order.
    pub(crate) fn each(count: usize) -> impl Iterator<Item = Position> {
        (0..count).map(move |index| Position::among(index, count))
    }
}

/// The name of the binding `name`, [`HANDED_INSTANCE`] or
/// [`HANDED_WRITER`], for an instance's handed line `line`. Built here alone,
/// and never parsed back.
pub(crate) fn handed_binding(name: &str, line: usize) -> String {
    format!("{name}[{line}]")
}

/// The name of the binding `name` that holds what the declaration at
/// `position` of its node's name gives: `name` itself for its only one,
/// so a node of one declaration binds exactly the names it always has.
/// What differs between a name's declarations is bound once per
/// declaration so: a sub's table, definition, arguments and braces
/// ([`member`]), and a cell's own default ([`defaulting`]). Built here
/// alone, and never parsed back.
pub(crate) fn at_position(name: &str, position: Position) -> String {
    match position {
        Position::Only => name.to_owned(),
        Position::Of(index) => format!("{name}[{index}]"),
    }
}

/// `declaration` under `declarations`, the guard tests of each declaration
/// of its name, in table order, each outermost first, of guard cells of its
/// declarer, which its node reads before anything else to choose its
/// declaration ([`crate::declaration_choice::choose`]; rule E,
/// [`Position`]); unchanged for one declaration under no guard. Every
/// member an instance declares, a guard cell included, goes through here.
pub(crate) fn under_choice(
    declaration: Declaration,
    declarations: &[Vec<GuardTest>],
) -> Declaration {
    if let [only] = declarations
        && only.is_empty()
    {
        return declaration;
    }
    let declarations = declarations.to_vec();
    let content = content_of(&declarations);
    declaration
        .bind(DECLARER, Binding::Declarer(Vec::new()))
        .bind(
            DECLARATIONS,
            Binding::Constant(Input::of(declarations, content)),
        )
}

/// The definition table a root declares at `defs`.
pub(crate) fn definition_table() -> Declaration {
    Declaration::new(kind_ids::DEFINITION_TABLE).bind(NAMES, Binding::Input(definition_names_key()))
}

/// The member table of `definition`, over its snapshot input.
pub(crate) fn member_table(definition: &DefinitionName) -> Declaration {
    Declaration::new(kind_ids::MEMBER_TABLE)
        .bind(TABLE, Binding::Input(member_table_key(definition)))
}

/// A member no kind evaluates, which answers `failure`.
pub(crate) fn unsupplied(failure: &InstanceFailure) -> Declaration {
    let failure = Input::of(failure.clone(), failure.content());
    Declaration::new(kind_ids::UNSUPPLIED).bind(FAILURE, Binding::Constant(failure))
}

/// A member evaluated by `kind`, declared by an instance that is a root or
/// not, instantiating, where it is a sub, as each of `subs` says, one per
/// declaration of its name in table order; none where it is no sub. Under
/// a root, `defs` and the table are places below the root; below one, they
/// are passed on from the declarer, as is the table of member kinds. A
/// sub's writer is its declarer, and so is the solve it is given, whichever
/// declaration is chosen ([`given_solves`]). Each declaration's table, and
/// as constants its definition, arguments and braces, are bound at its
/// position ([`at_position`]); its braces only where it was written with
/// them. A sub handed lines of path arguments binds, per line, the instance
/// its braces are written on and that instance's writer
/// ([`handed_lines`]), once for every declaration, since its lines are the
/// name's.
pub(crate) fn member(kind: KindId, subs: &[Instantiation], at_root: bool) -> Declaration {
    let declaration = Declaration::new(kind)
        .bind(DEFS, definition_table_binding(at_root))
        .bind(MEMBER_KINDS, Binding::Passed(Ref::binding(MEMBER_KINDS)));
    if subs.is_empty() {
        return declaration;
    }
    let declaration = declaration
        .bind(WRITER, Binding::Declarer(Vec::new()))
        .bind(TOLERANCE, declarers_class());
    let declaration = given_solves(declaration, Binding::Declarer(vec![step_map::solves()]));
    let declaration = handed_lines(declaration, &subs[0].handed);
    subs.iter()
        .zip(Position::each(subs.len()))
        .fold(declaration, |declaration, (sub, position)| {
            let Instantiation {
                definition,
                arguments,
                braces,
                handed,
            } = sub;
            debug_assert_eq!(
                handed, &subs[0].handed,
                "a name's declarations are handed its lines alike"
            );
            let declaration = declaration
                .bind(
                    at_position(TABLE, position),
                    table_binding(definition, at_root),
                )
                .bind(
                    at_position(DEFINITION, position),
                    definition_constant(definition),
                );
            written(declaration, arguments, braces.as_ref(), position)
        })
}

/// `declaration`, of a sub handed lines whose bindings come from `lines`,
/// bound per line `j` [`HANDED_INSTANCE`] and [`HANDED_WRITER`]: for the
/// line of its declarer's braces, the declarer and the declarer's writer;
/// for a line its declarer was handed, the declarer's two bindings for that
/// line passed on.
fn handed_lines(declaration: Declaration, lines: &[LineFrom]) -> Declaration {
    lines
        .iter()
        .enumerate()
        .fold(declaration, |declaration, (j, from)| {
            let (instance, writer) = match from {
                LineFrom::DeclarersBraces => (
                    Binding::Declarer(Vec::new()),
                    Binding::Passed(Ref::binding(WRITER)),
                ),
                LineFrom::DeclarersLine(i) => (
                    Binding::Passed(Ref::binding(handed_binding(HANDED_INSTANCE, *i))),
                    Binding::Passed(Ref::binding(handed_binding(HANDED_WRITER, *i))),
                ),
            };
            declaration
                .bind(handed_binding(HANDED_INSTANCE, j), instance)
                .bind(handed_binding(HANDED_WRITER, j), writer)
        })
}

/// The member table of `definition`, as an instance declared by an
/// instance that is a root or not binds it: through the definition table,
/// a place below the root or passed on.
fn table_binding(definition: &DefinitionName, at_root: bool) -> Binding {
    if at_root {
        Binding::Declarer(vec![step_map::defs(), step_map::definition(definition)])
    } else {
        Binding::Passed(Ref::binding(DEFS).step(step_map::definition(definition)))
    }
}

/// What a purpose application instantiates: its purpose, the value
/// arguments its applier wrote, and each subject with the core steps, below
/// the applier, of the place it is bound to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct PurposeInstantiation {
    pub(crate) definition: DefinitionName,
    pub(crate) arguments: WrittenArguments,
    pub(crate) subjects: Vec<(PathName, Vec<Step>)>,
}

/// A purpose instance, declared by its applier, an instance that is a root
/// or not: the instance kind, passed the definition table and the table of
/// member kinds, its table read through that definition table, holding its
/// purpose as its definition and the value arguments its applier wrote as
/// constants; as a sub is, its applier its writer, but given no braces and no
/// solve of its applier's, since nothing below it is in any owner's
/// problem; and each subject bound to its place below the applier, beside
/// the names of the subjects.
pub(crate) fn purpose_instance(purpose: &PurposeInstantiation, at_root: bool) -> Declaration {
    let PurposeInstantiation {
        definition,
        arguments,
        subjects,
    } = purpose;
    let declaration = Declaration::new(kind_ids::INSTANCE)
        .bind(DEFS, definition_table_binding(at_root))
        .bind(MEMBER_KINDS, Binding::Passed(Ref::binding(MEMBER_KINDS)))
        .bind(TABLE, table_binding(definition, at_root))
        .bind(DEFINITION, definition_constant(definition))
        .bind(WRITER, Binding::Declarer(Vec::new()))
        .bind(TOLERANCE, declarers_class())
        .bind(
            ARGUMENTS,
            Binding::Constant(Input::of(arguments.clone(), arguments.content())),
        );
    let names = SubjectNames::new(subjects.iter().map(|(name, _)| name.clone()).collect());
    subjects.iter().fold(
        declaration.bind(
            subject_bindings::SUBJECT_NAMES,
            subject_bindings::names_constant(&names),
        ),
        |declaration, (name, steps)| {
            declaration.bind(
                subject_bindings::binding(name),
                Binding::Declarer(steps.clone()),
            )
        },
    )
}
