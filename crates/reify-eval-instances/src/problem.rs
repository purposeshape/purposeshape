//! What an instance tells a solve, from source alone (PRD 5.6 item 5):
//! its unknowns with the guards each is present under, the `auto`
//! parameters its declarer gives under a guard, its constraints (those
//! written in its braces included) with what each gives, one verdict or a
//! forall block's per element, its objectives, what its constraints
//! can read from outside, and its children as data. Every step is the core
//! step below the problem's own instance, so a problem holds no path
//! (contract 5.4).

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use reify_core::{AutoSite, DefinitionName, PathElement, PathKey, PathName, PathStep, Type};
use reify_eval_core::{Hash128, InputKey, Step};
use reify_eval_source::{Argument, BranchCondition, DeclaredType, MemberTable, Sense, WrittenAuto};

use crate::affect::{Affectors, ProblemRelation};
use crate::constraint_name::UnknownName;
use crate::content::{content_of, hash_arguments, hash_table};
use crate::declarations::CollectionAt;
use crate::formulas::Formulas;
use crate::guards::GuardTest;
use crate::step_map;
use crate::table_site::TableSite;
use crate::unit_key;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub(crate) struct Problem {
    pub(crate) unknowns: Vec<ProblemUnknown>,
    pub(crate) constraints: Vec<ProblemConstraint>,
    pub(crate) objectives: Vec<ProblemObjective>,
    pub(crate) outside: OutsideReads,
    pub(crate) children: Vec<ProblemChild>,
    /// Each parameter given a call-form argument, in the order given: its
    /// cell reads its unit's names at the instance's writer, which is where
    /// a cause it gives is followed (`crate::cause_follow`).
    pub(crate) read_at_writer: Vec<PathName>,
    /// Each parameter handed an argument down by path
    /// ([`crate::handed_arguments`]): its cell reads its unit's names at the
    /// instance its line's braces are written on, `up` writers above its
    /// instance, and `self` at that instance's writer, which is where a
    /// cause it gives is followed (`crate::cause_follow`).
    pub(crate) read_handed: Vec<HandedRead>,
    /// What its unknowns and inputs can affect, for the arguments and braces
    /// its instance was given (PRD solve-on-the-core 5.3).
    pub(crate) relation: ProblemRelation,
    /// The content of what its instance's declarer wrote for it, its
    /// arguments and its braces, and of whose units they name, as
    /// [`written_content`] gives it; none where it wrote nothing, for a root
    /// or an instance made with arguments. A loop's report finds its solve's
    /// own instance among its writer's children by it, since the core gives
    /// a body no path (leaf η #11843, [`crate::loop_side`]).
    pub(crate) written: Option<Hash128>,
    /// Each of its own constraints and objectives listed under a guard,
    /// with the unknowns and inputs that can affect its guards: what a
    /// solve reads before its first trial to split a group by its absent
    /// links ([`crate::group_links::read`]).
    pub(crate) links: Vec<LinkGuards>,
    /// How its instance computes each member and each constraint: the unit
    /// each runs and where its names are read, or why it runs none (PRD
    /// solve-on-the-core 15 point 7), which the flat problem reads.
    pub(crate) formulas: Formulas,
}

/// A parameter handed an argument down by path: how many writers above its
/// instance the argument's braces were written, and whether the argument
/// is guarded, so its cell reads the argument through bindings of their own
/// and its own default at its own instance.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct HandedRead {
    pub(crate) parameter: PathName,
    pub(crate) up: u32,
    pub(crate) guarded: bool,
}

/// A constraint or an objective of the problem's own listed under guards,
/// and the unknowns and inputs of the problem that can affect any of those
/// guards.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct LinkGuards {
    /// What is listed under the guards.
    pub(crate) link: GuardedLink,
    /// Its guards, outermost first.
    pub(crate) guards: Vec<GuardAt>,
    /// The unknowns and inputs that can affect a guard of it, the unknowns
    /// in the problem's order; `None` where the second output records
    /// nothing of one of them, so that whatever might affect it is not
    /// known.
    pub(crate) affected_by: Option<Affectors>,
}

/// What a problem lists under guards that can tie its unknowns: a
/// constraint of its own, or an objective, each of whose terms is a link.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum GuardedLink {
    /// The constraint at this step below the instance.
    Constraint(Step),
    /// The objective at this position of the problem's objectives, which
    /// its relation lists at the same position.
    Objective(usize),
}

impl Problem {
    pub(crate) fn content(&self) -> Hash128 {
        content_of(self)
    }

    /// The typed steps of the one instance its children declare whose
    /// declarer wrote what `written` is the content of
    /// ([`written_content`]): a sub, a connector or a keyed collection's
    /// entry; none where no child, or more than one place, holds one.
    /// Children written alike are told apart by the units they name, and
    /// those whose units have one number by the definition that writes
    /// them; where they name no unit, an `auto` alone say, they are not told
    /// apart. A list collection's elements are written nothing of their own,
    /// so none is found among them.
    pub(crate) fn child_written(&self, written: Hash128) -> Option<Vec<PathStep>> {
        let mut found: Vec<Vec<PathStep>> = Vec::new();
        for child in &self.children {
            let at = step_map::typed(&child.at);
            let held: Vec<Vec<PathStep>> = match &child.instances {
                ChildInstances::One { arguments, braces } => {
                    (written_content(&child.writer, arguments, braces.as_ref()) == written)
                        .then(|| at.clone())
                        .into_iter()
                        .collect()
                }
                ChildInstances::Counted { .. } => Vec::new(),
                ChildInstances::Keyed(entries) => entries
                    .iter()
                    .filter(|entry| {
                        written_content(&child.writer, &entry.arguments, entry.braces.as_ref())
                            == written
                    })
                    .map(|entry| keyed_entry(&at, &entry.key))
                    .collect(),
            };
            for steps in held {
                if !found.contains(&steps) {
                    found.push(steps);
                }
            }
        }
        match found.as_slice() {
            [one] => Some(one.clone()),
            _ => None,
        }
    }

    /// The input key of the unit that is the first argument written for
    /// `parameter` of the instance at `steps` below, a sub, a connector or a
    /// keyed entry: the one the instance takes (decision D19 of
    /// docs/prds/solve-on-the-core.md, specification 4.9). None where that
    /// argument has no unit, as one written `auto` has none, where none is
    /// written for the parameter, and where no child declares an instance
    /// there with arguments of its own.
    pub(crate) fn argument_unit(
        &self,
        steps: &[PathStep],
        parameter: &PathName,
    ) -> Option<InputKey> {
        let (writer, arguments) = self.children.iter().find_map(|child| {
            let at = step_map::typed(&child.at);
            let arguments = match &child.instances {
                ChildInstances::One { arguments, .. } => {
                    (at.as_slice() == steps).then_some(arguments)
                }
                ChildInstances::Counted { .. } => None,
                ChildInstances::Keyed(entries) => entries
                    .iter()
                    .find(|entry| keyed_entry(&at, &entry.key).as_slice() == steps)
                    .map(|entry| &entry.arguments),
            };
            Some((&child.writer, arguments?))
        })?;
        let first = arguments
            .iter()
            .find(|argument| argument.parameter == *parameter)?;
        Some(unit_key::of(writer, first.unit?))
    }
}

/// The typed steps of the entry `key` of the keyed collection at `at`.
fn keyed_entry(at: &[PathStep], key: &PathKey) -> Vec<PathStep> {
    at.iter()
        .cloned()
        .chain([PathStep::Element(PathElement::Key(key.clone()))])
        .collect()
}

/// The content of what `writer` wrote for one instance, its `arguments` and
/// its braces' table, hashed as a child's are ([`ChildInstances`]), so that
/// an instance's own [`Problem::written`] equals its declarer's child's
/// (leaf η #11843).
///
/// `writer` is covered where anything written can name a unit: a unit's
/// number means nothing without its definition, and a problem's children
/// come from two, its own and the writer of its braces' connectors, whose
/// units can have one number. Where nothing can, an `auto` alone say, it is
/// left out, so subs two definitions write alike have one problem and share
/// its planning node and solve.
pub(crate) fn written_content(
    writer: &DefinitionName,
    arguments: &[Argument],
    braces: Option<&MemberTable>,
) -> Hash128 {
    struct Written<'w> {
        units_of: Option<&'w DefinitionName>,
        arguments: &'w [Argument],
        braces: Option<&'w MemberTable>,
    }
    impl Hash for Written<'_> {
        fn hash<H: Hasher>(&self, state: &mut H) {
            self.units_of.hash(state);
            hash_written(self.arguments, self.braces, state);
        }
    }
    content_of(&Written {
        units_of: can_name_a_unit(arguments, braces).then_some(writer),
        arguments,
        braces,
    })
}

/// Whether what is written can name a unit: an argument that is one, or is
/// written under a guard that is; or a member of the braces, at any depth,
/// each of which is taken to.
fn can_name_a_unit(arguments: &[Argument], braces: Option<&MemberTable>) -> bool {
    arguments.iter().any(|argument| {
        argument.unit.is_some() || argument.guard.is_some_and(|guard| guard.unit.is_some())
    }) || braces.is_some_and(|table| !table.is_empty())
}

/// A guard cell, by the core steps from the problem's instance down to it,
/// one step for the instance's own, more for one its child holds; and the
/// condition under which it holds.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct GuardAt {
    pub(crate) steps: Vec<Step>,
    pub(crate) condition: BranchCondition,
}

impl GuardAt {
    /// The instance's own guard cell at `step`, holding where it is true.
    pub(crate) fn own(step: Step) -> Self {
        Self::holding(vec![step])
    }

    /// The guard cell at `steps`, holding where it is true.
    pub(crate) fn holding(steps: Vec<Step>) -> Self {
        Self {
            steps,
            condition: BranchCondition::GuardTrue,
        }
    }

    /// The instance's own guard cell `test` reads, holding as it says.
    pub(crate) fn tested(test: GuardTest) -> Self {
        Self {
            steps: vec![test.guard],
            condition: test.condition,
        }
    }

    /// The test this guard is: its cell's step, the last of `steps`, read
    /// under its condition.
    ///
    /// # Panics
    ///
    /// If it has no step: a guard cell is a step or more below its
    /// instance.
    pub(crate) fn test(&self) -> GuardTest {
        GuardTest {
            guard: self
                .steps
                .last()
                .expect("a guard cell is a step or more below its instance")
                .clone(),
            condition: self.condition.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ProblemUnknown {
    pub(crate) at: UnknownAt,
    /// The guard cells it is present under, outermost first.
    pub(crate) guards: Vec<GuardAt>,
    /// For an `auto` parameter its declarer gives under a guard, that
    /// guard: the unknown is the instance's only while it is false.
    pub(crate) given_under: Option<GuardAt>,
    /// For a sub's placement written `at auto`, how that `auto` is written;
    /// `None` for every other unknown.
    pub(crate) placement: Option<PlacementAuto>,
    /// Its declared value type: a named unknown's declared value type, an
    /// argument `auto`'s (a sub's or a constructor call's) receiving
    /// parameter's type; `None` for a placement and an unknown declared
    /// otherwise. What a flat problem types it as.
    pub(crate) value_type: Option<Type>,
    /// What it is solved as, from its declared value type
    /// ([`UnknownSort::of_value_type`]).
    pub(crate) sort: UnknownSort,
}

/// What an unknown is solved as, from its declared type (PRD
/// solve-on-the-core 5.5): it says which search derives the candidates of a
/// part none are listed for, and whether the best candidates differing in
/// it is the default's to choose (leaf ζ, #11842).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnknownSort {
    /// A scalar of any dimension, `Real` included.
    Real,
    /// An integer, a boolean or an enumeration.
    Discrete,
    /// Anything else: text, a structure, a collection, and a sub's
    /// placement.
    Other,
}

impl UnknownSort {
    /// The sort of an unknown declared of type `ty`.
    pub(crate) fn of(ty: &Type) -> Self {
        match ty {
            Type::Scalar { .. } => UnknownSort::Real,
            Type::Int | Type::Bool | Type::Enum(_) => UnknownSort::Discrete,
            _ => UnknownSort::Other,
        }
    }

    /// The sort of an unknown whose declared value type is `value_type`:
    /// by that type, other where it has none. The one rule: every unknown's
    /// sort is computed from the value type it records.
    pub(crate) fn of_value_type(value_type: Option<&Type>) -> Self {
        value_type.map_or(UnknownSort::Other, UnknownSort::of)
    }
}

/// The declared value type of an unknown declared as `declared`: a value's
/// type, none for anything else.
pub(crate) fn declared_value_type(declared: &DeclaredType) -> Option<&Type> {
    match declared {
        DeclaredType::Value(ty) => Some(ty),
        _ => None,
    }
}

/// How a placement's `auto` is written (PRD solve-on-the-core 5.3 item 4):
/// whether `auto(free)`, and each `name = expr` parameter of `auto(..)`.
/// Leaf φ (#11860) alone reads it. Only a placement's unknown carries one: a
/// value written `auto(free)` is refused (leaf ψ₁), and a type argument's
/// `auto` is the compiler's.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PlacementAuto {
    /// Whether it is written `auto(free)`.
    pub free: bool,
    /// Each parameter, in written order.
    pub parameters: Vec<PlacementParameter>,
}

/// One `name = expr` parameter of a placement's `auto(..)`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PlacementParameter {
    pub name: PathName,
    /// The key of its expression's unit, a unit of the text that wrote the
    /// placement; `None` where no unit is built, at or below an alternative.
    pub unit: Option<InputKey>,
}

impl PlacementAuto {
    /// How `form`, a placement written in the table at `site`, is written.
    pub(crate) fn of(form: &WrittenAuto, site: TableSite<'_>) -> Self {
        Self {
            free: form.free,
            parameters: form
                .parameters
                .iter()
                .map(|parameter| PlacementParameter {
                    name: parameter.name.clone(),
                    unit: parameter.unit.map(|unit| site.unit(unit)),
                })
                .collect(),
        }
    }
}

impl ProblemUnknown {
    /// Its step below its instance: its cell's, and its decision node's
    /// below the instance's `solves`.
    pub(crate) fn step(&self) -> Step {
        match &self.at {
            UnknownAt::Member(step) => step.clone(),
            UnknownAt::Argument(site) => step_map::auto(site),
        }
    }

    /// Its name below its own instance.
    pub(crate) fn name(&self) -> UnknownName {
        UnknownName::below_owner(vec![self.step()])
    }
}

/// Where an unknown is written.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum UnknownAt {
    /// A named unknown, the member at this step.
    Member(Step),
    /// An `auto` written as an argument, the cell at `/auto[site]` of the
    /// instance that wrote it.
    Argument(AutoSite),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ProblemConstraint {
    pub(crate) at: Step,
    pub(crate) guards: Vec<GuardAt>,
    pub(crate) shape: ConstraintShape,
}

/// What a constraint gives: one verdict, or, for a forall block, one
/// verdict per element of what it ranges over, each a constraint at that
/// element's step below the block.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum ConstraintShape {
    Verdict,
    /// A forall block over a collection: the one at these steps below the
    /// instance or its writer, where a kind declares every step of it.
    OverCollection(Option<CollectionAt>),
    /// A forall block over a range, a list or a set of values.
    OverValues,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ProblemObjective {
    pub(crate) sense: Sense,
    /// The line as written: the sense's word and the expression's text.
    pub(crate) line: Arc<str>,
    /// The expression's source text alone, as the second output recorded
    /// it in the line (`reify_eval_source::objective_text`).
    pub(crate) text: Arc<str>,
    /// Whether the instance's declarer wrote it in the instance's braces,
    /// so that its writer is the declarer.
    pub(crate) in_braces: bool,
    /// The key of the objective's expression: of the definition's own
    /// units, or of the writer's for one written in braces.
    pub(crate) unit: InputKey,
    pub(crate) guards: Vec<GuardAt>,
}

/// What the instance's constraints can read from outside it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub(crate) struct OutsideReads {
    /// The parameters whose arguments, as its declarer wrote them, they
    /// can read, in written order.
    pub(crate) arguments: Vec<PathName>,
    /// The names of the scope that wrote its braces they can read.
    pub(crate) writer: Vec<PathName>,
}

/// A sub, a collection or a typed connect's connector the instance
/// declares, as written: nothing of it is evaluated.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ProblemChild {
    /// The child's step below the instance: a member's, or a connector's
    /// `/connect[k]`.
    pub(crate) at: Step,
    /// The definition it is an instance of.
    pub(crate) definition: DefinitionName,
    /// The definition whose text writes it, whose units its arguments' unit
    /// ids are: the instance's own, or, for a connector written in the
    /// instance's braces, the braces' writer.
    pub(crate) writer: DefinitionName,
    pub(crate) guards: Vec<GuardAt>,
    pub(crate) instances: ChildInstances,
}

/// The instances a child declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ChildInstances {
    /// A single sub or a connector, with what its declarer writes for it.
    One {
        arguments: Vec<Argument>,
        braces: Option<MemberTable>,
    },
    /// A list collection, as many as its count cell holds.
    Counted { count: Step },
    /// A keyed collection, one per entry.
    Keyed(Vec<KeyedChild>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyedChild {
    pub(crate) key: PathKey,
    pub(crate) arguments: Vec<Argument>,
    pub(crate) braces: Option<MemberTable>,
}

impl Hash for ChildInstances {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            ChildInstances::One { arguments, braces } => {
                state.write_u8(0);
                hash_written(arguments, braces.as_ref(), state);
            }
            ChildInstances::Counted { count } => {
                state.write_u8(1);
                count.hash(state);
            }
            ChildInstances::Keyed(entries) => {
                state.write_u8(2);
                state.write_usize(entries.len());
                for entry in entries {
                    entry.key.hash(state);
                    hash_written(&entry.arguments, entry.braces.as_ref(), state);
                }
            }
        }
    }
}

/// What a declarer writes for one instance: its arguments, then whether it
/// wrote braces and their table.
fn hash_written<H: Hasher>(arguments: &[Argument], braces: Option<&MemberTable>, state: &mut H) {
    hash_arguments(arguments, state);
    match braces {
        None => state.write_u8(0),
        Some(table) => {
            state.write_u8(1);
            hash_table(table, state);
        }
    }
}
