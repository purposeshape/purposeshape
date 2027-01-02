//! What a solve's body reads before its first trial (PRD solve-on-the-core
//! 5.1 and 5.5 step 1; built by β, #11835): its own instance's problem,
//! the cells it is given, and whether each of its unknowns is its own. After
//! its first trial the core refuses a plain read, so these come first.
//!
//! Each function gives facts, never what a body answers: a read that failed
//! is a [`ReadFailed`], which the caller's own `core_seam` turns into its
//! answer (rule 9 of the solve plan, rule 8 of the instance plan): the
//! solve's failure "blocked" naming it ([`ReadFailed::blocked`]) by its typed
//! steps, below the instance or below the instance that wrote it; and for a
//! problem, which no typed step names so, the core's blocked-by at its ref.
//!
//! How an instance is laid out stays this crate's (decision D2). A body
//! holds its problem as an [`OwnProblem`], which only [`problem`] makes,
//! and its unknowns as [`OwnUnknown`]s, which only an `OwnProblem` hands
//! out. So the trial's one constructor, `Trial::supposing`, which takes
//! `OwnUnknown`s, can suppose only the body's own unknowns (Leo's ruling of
//! 2026-12-15, esc-11425-3; contract O18).
//!
//! Every ref these reads and the walk under a trial make is relative to the
//! two bindings of the solve's declaration that [`BINDINGS`] names: its
//! instance and the scope that wrote its braces.

use std::cell::OnceCell;
use std::collections::HashSet;
use std::sync::Arc;

use reify_core::PathStep;
use reify_eval_core::{Cx, Ref, Step};
use reify_eval_source::WriterRead;

use crate::affect::{BelowReach, Input, InputAffects, ProblemRelation, Reach, Reached};
use crate::cause::Class;
use crate::cause_follow::{self, FollowerSeam, Following};
use crate::constraint_name::{ConstraintName, GuardName, Located, PlaceName, UnknownName, typed};
use crate::core_seam::{self, Answered, Fate, Read};
use crate::declarations;
use crate::guards::{self, GuardReading};
use crate::part_reach::CountedVerdicts;
use crate::problem::{GuardAt, GuardedLink, PlacementAuto, Problem, ProblemUnknown, UnknownSort};
use crate::relation_index::RelationIndex;
use crate::relation_steps::{holds as listed_in, step};
use crate::solve_failure::{BlockedAt, SolveFailure};
use crate::step_map;

/// The binding of a solve's declaration that names its own instance.
pub const INSTANCE: &str = declarations::INSTANCE;

/// The binding of a solve's declaration that names the instance that
/// wrote the solve's instance; a read through it answers absent where
/// there is none (a root, a made or an opened instance).
pub const WRITER: &str = declarations::WRITER;

/// The names of the bindings of a solve's declaration that the reads
/// before its first trial and the walk under a trial assume.
pub const BINDINGS: [&str; 2] = [INSTANCE, WRITER];

/// A read before the first trial that failed, or that found nothing where
/// something is always declared: what failed is at [`ReadFailed::at`],
/// relative to the solve's bindings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadFailed {
    at: Ref,
    /// What failed, as the solve's own failure names it; none for a problem.
    named: Option<BlockedAt>,
    /// The verdicts of the braces that read what failed of their writer
    /// ([`OwnProblem::lines_reading`]); none for every other read.
    constraints: Vec<ConstraintName>,
}

impl ReadFailed {
    /// The cell at `steps` below the solve's instance failed.
    pub(crate) fn below(steps: &[Step]) -> Self {
        Self {
            at: below_instance(steps),
            named: Some(BlockedAt::Below(typed(steps))),
            constraints: Vec::new(),
        }
    }

    /// The name at `steps` below the solve's writer failed, read for no
    /// line of the braces in particular.
    pub(crate) fn at_writer(steps: &[Step]) -> Self {
        Self {
            at: steps
                .iter()
                .fold(Ref::binding(WRITER), |at, step| at.step(step.clone())),
            named: Some(BlockedAt::AtWriter(typed(steps))),
            constraints: Vec::new(),
        }
    }

    /// The problem at `at` failed, the instance's own or its writer's: what
    /// an instance tells a solve, and nothing a program writes, so it is
    /// named by its ref alone.
    pub(crate) fn untyped(at: Ref) -> Self {
        Self {
            at,
            named: None,
            constraints: Vec::new(),
        }
    }

    /// The ref of what failed.
    // G-allow: a solve's body turns it into its answer in its own core_seam (reify-eval-solve)
    pub fn at(&self) -> &Ref {
        &self.at
    }

    /// The solve's failure "blocked", naming what failed by its typed steps
    /// (PRD 5.8, decision D10): below the solve's instance, a given
    /// argument's cell or a guard's; below the instance that wrote it, what
    /// the braces read of that instance, with the constraints of the braces
    /// that read it, since each fails where that read does, as one whose
    /// failure blocks the solve under a trial does (#13245). None for a
    /// problem; the body then answers the core's blocked-by at
    /// [`ReadFailed::at`].
    // G-allow: a solve's body answers "blocked" with it (reify-eval-solve)
    pub fn blocked(&self) -> Option<SolveFailure> {
        self.named.clone().map(|by| SolveFailure::Blocked {
            by,
            constraints: self.constraints.iter().map(ConstraintName::typed).collect(),
        })
    }
}

/// The problem of the body's own instance.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnProblem(Arc<Problem>);

impl OwnProblem {
    /// Its unknowns, in its problem's order.
    // G-allow: a solve's body reads its unknowns through it (reify-eval-solve)
    pub fn unknowns(&self) -> impl Iterator<Item = OwnUnknown<'_>> {
        let relation = &self.0.relation;
        self.0
            .unknowns
            .iter()
            .map(move |unknown| OwnUnknown { unknown, relation })
    }

    /// Its unknown named `name`; none where it has no unknown of that name.
    // G-allow: a solve's body finds each unknown of its group and parts by name through it (reify-eval-solve)
    pub fn own(&self, name: &UnknownName) -> Option<OwnUnknown<'_>> {
        self.unknowns().find(|own| own.name() == *name)
    }

    /// What its unknowns and inputs can affect (PRD 5.3): the constraints
    /// that count for each, the terms of its objectives and what reads each
    /// directly, and what its written arguments read.
    pub fn relation(&self) -> &ProblemRelation {
        &self.0.relation
    }

    /// The inputs given to the group of `unknowns` (decision D6;
    /// specification Part 5 point 11, per group), in the relation's order.
    /// An input of the relation is given where one of these holds:
    ///
    /// - It reaches a constraint an unknown of the group reaches, or affects
    ///   a term of an objective one affects, the problem's own or one its
    ///   instance writes in the braces of an instance below.
    /// - An instance below is common to it and the group
    ///   ([`GroupBelow::shares`]) and, for a parameter or a value handed on by
    ///   path, something inside that instance can read it
    ///   ([`InputAffects::read_inside`]).
    /// - It is what a braces constraint counting for no unknown of the problem
    ///   reads of the braces' writer: the problem cannot tell whether an
    ///   unknown reaches that through the writer's cells, and where the source
    ///   cannot tell, it counts (specification 1, "Counts").
    ///
    /// What the first and the last say of a constraint is
    /// [`GroupLines::give`]. The reasons, with the programs that need each
    /// rule, are in PRD 5.3: "As built (#13156)", "As built (#13237)", and
    /// leaf ψ₄'s for a value handed on by path.
    pub(crate) fn inputs_given_to(&self, unknowns: &[UnknownName]) -> Vec<Input> {
        let relation = &self.0.relation;
        let index = RelationIndex::of(relation);
        let in_group: HashSet<&UnknownName> = unknowns.iter().collect();
        let lines = GroupLines::of(self, &in_group);
        let group = GroupBelow::of(self.reaches_of(&in_group), &index);
        let sharing_a_term = self.inputs_sharing_a_term(&in_group);
        let is_given = |given: &InputAffects| {
            let read_there = |below: &BelowReach| match given.input {
                Input::Parameter(_) | Input::Handed(_) => {
                    listed_in(&given.read_inside, &below.steps)
                }
                Input::Writer(_) => true,
            };
            let mut verdicts = given.reach.constraints.iter().inspect(|_| step());
            let mut below = given.reach.below.iter().inspect(|_| step());
            sharing_a_term.contains(&given.input)
                || verdicts.any(|verdict| lines.give(&given.input, verdict))
                || below.any(|below| group.shares(below, &index) && read_there(below))
        };
        relation
            .inputs
            .iter()
            .filter(|given| is_given(given))
            .map(|given| given.input.clone())
            .collect()
    }

    /// The verdicts for which the group of `unknowns` is given `input`, what
    /// the braces read of their writer, in the relation's order: of those that
    /// read it ([`InputAffects::listed_for`]) whose constraint gives the group
    /// it ([`GroupLines::give`]), each that is the group's to name
    /// ([`GroupLines::name`]). So a verdict that counts only for another group
    /// is not one, nor one it reaches only through the group's own solve, nor
    /// is an objective.
    /// None for any other input, whose failed cell is the instance's own and
    /// named alone (PRD 5.8).
    fn lines_reading(&self, input: &Input, unknowns: &[UnknownName]) -> Vec<ConstraintName> {
        let mut inputs = self.0.relation.inputs.iter();
        let given = match input {
            Input::Writer(_) => inputs.find(|given| given.input == *input),
            Input::Parameter(_) | Input::Handed(_) => None,
        };
        let Some(given) = given else {
            return Vec::new();
        };
        let in_group: HashSet<&UnknownName> = unknowns.iter().collect();
        let lines = GroupLines::of(self, &in_group);
        given
            .listed_for
            .iter()
            .inspect(|_| step())
            .filter(|verdict| lines.give(input, verdict) && lines.name(verdict))
            .cloned()
            .collect()
    }

    /// The inputs that can affect a term of an objective of the problem, or
    /// of one its instance writes in the braces of an instance below, that
    /// an unknown of `group` can affect too.
    fn inputs_sharing_a_term(&self, group: &HashSet<&UnknownName>) -> HashSet<&Input> {
        let relation = &self.0.relation;
        relation
            .terms()
            .map(|(_, term)| &term.affected_by)
            .chain(
                relation
                    .instances_below
                    .iter()
                    .flat_map(|below| &below.braces_terms),
            )
            .filter(|affected_by| !affected_by.names_none_of(group))
            .flat_map(|affected_by| &affected_by.inputs)
            .inspect(|_| step())
            .collect()
    }

    /// What each unknown of the problem that is in `group` reaches.
    fn reaches_of<'p>(
        &'p self,
        group: &'p HashSet<&UnknownName>,
    ) -> impl Iterator<Item = &'p Reach> {
        self.0
            .relation
            .unknowns
            .iter()
            .inspect(|_| step())
            .filter(|listed| group.contains(&listed.unknown))
            .map(|listed| &listed.reach)
    }

    /// The constraint links of the group of `unknowns` read before its
    /// first trial (specification 1, "Link"): each of the problem's own
    /// constraints listed under guards, a verdict of which counts for an
    /// unknown of the group, and whose guards no unknown of the group can
    /// affect, as far as the second output records. A link whose guards an
    /// unknown of the group can affect, or whose guards' sources are not
    /// recorded, ties, and is not read. An objective listed under guards is not among
    /// them: `group_links` reads its guards, for the terms it ties.
    pub(crate) fn links_read_before_trial(&self, unknowns: &[UnknownName]) -> Vec<LinkRead> {
        let in_group: HashSet<&UnknownName> = unknowns.iter().collect();
        let counted = counted_by(self.reaches_of(&in_group));
        self.0
            .links
            .iter()
            .filter_map(|link| match &link.link {
                GuardedLink::Constraint(at) => Some((at, link)),
                GuardedLink::Objective(_) => None,
            })
            .filter(|(_, link)| {
                link.affected_by
                    .as_ref()
                    .is_some_and(|affected_by| affected_by.names_none_of(&in_group))
            })
            .map(|(at, link)| LinkRead {
                constraint: ConstraintName::below_owner(vec![at.clone()]),
                guards: link.guards.clone(),
            })
            .filter(|link| counted.any_of(&link.constraint))
            .collect()
    }

    /// The problem itself, as this crate lays it out.
    pub(crate) fn as_problem(&self) -> &Problem {
        &self.0
    }

    /// The problem itself, shared, never copied.
    pub(crate) fn shared(&self) -> Arc<Problem> {
        Arc::clone(&self.0)
    }
}

/// The verdicts by which a group of unknowns is given what they read.
struct GroupLines<'p> {
    relation: &'p ProblemRelation,
    /// Those that count for an unknown of the group.
    for_group: CountedVerdicts<'p>,
    /// Those that count for an unknown of the problem, found where one is
    /// first asked for: only for what is read of the writer.
    for_one: OnceCell<CountedVerdicts<'p>>,
}

impl<'p> GroupLines<'p> {
    fn of(problem: &'p OwnProblem, group: &'p HashSet<&UnknownName>) -> Self {
        GroupLines {
            relation: &problem.0.relation,
            for_group: counted_by(problem.reaches_of(group)),
            for_one: OnceCell::new(),
        }
    }

    /// Whether `verdict`, which `input` reaches, gives the group `input`:
    /// where it counts for an unknown of the group and, for what the braces
    /// read of their writer, where any verdict of its constraint does, or
    /// where none of them counts for any unknown of the problem. A block's
    /// reads of the writer are taken together because the problem cannot tell
    /// whether an unknown reaches one of them through the writer's own cells
    /// (PRD 5.3, "As built (#13237)"). The one home of what a group is given
    /// for a constraint.
    fn give(&self, input: &Input, verdict: &ConstraintName) -> bool {
        match input {
            Input::Parameter(_) | Input::Handed(_) => self.for_group.verdict(verdict),
            Input::Writer(_) => {
                let constraint = verdict.constraint();
                self.for_group.any_of(&constraint) || !self.for_one().any_of(&constraint)
            }
        }
    }

    /// Whether a solve of the group names `verdict`, where something that
    /// [`GroupLines::give`] gives it blocks it: where the verdict itself
    /// counts for an unknown of the group, or for no unknown of the problem.
    /// This decides no read, so it goes by the verdict where `give` goes by
    /// the constraint.
    fn name(&self, verdict: &ConstraintName) -> bool {
        self.for_group.verdict(verdict) || !self.for_one().verdict(verdict)
    }

    fn for_one(&self) -> &CountedVerdicts<'p> {
        self.for_one
            .get_or_init(|| counted_by(self.relation.unknowns.iter().map(|listed| &listed.reach)))
    }
}

/// The instances below that a group of unknowns reaches, by their steps.
struct GroupBelow<'p> {
    /// Those it reaches in any way.
    reached: HashSet<&'p [PathStep]>,
    /// Those it reaches whole ([`Reached::Whole`]).
    whole: HashSet<&'p [PathStep]>,
    /// Those it goes into ([`RelationIndex::goes_into`]).
    gone_into: HashSet<&'p [PathStep]>,
}

impl<'p> GroupBelow<'p> {
    fn of(reaches: impl Iterator<Item = &'p Reach>, index: &RelationIndex<'_>) -> Self {
        let mut group = GroupBelow {
            reached: HashSet::new(),
            whole: HashSet::new(),
            gone_into: HashSet::new(),
        };
        for below in reaches.flat_map(|reach| &reach.below) {
            step();
            let steps = below.steps.as_slice();
            group.reached.insert(steps);
            if below.reached == Reached::Whole {
                group.whole.insert(steps);
            }
            if index.goes_into(below) {
                group.gone_into.insert(steps);
            }
        }
        group
    }

    /// Whether the instance an input reaches as `below` says is common to it
    /// and the group: both reach it and one of them whole
    /// ([`Reached::Whole`]), so the relation lists no line of it to compare;
    /// or both go into it ([`RelationIndex::goes_into`]). Where neither holds,
    /// anything the two share there is a line of the instance's braces, which
    /// is compared as a constraint or a term (PRD 5.3, "As built (#13156)").
    fn shares(&self, below: &BelowReach, index: &RelationIndex<'_>) -> bool {
        let steps = below.steps.as_slice();
        self.whole.contains(steps)
            || (below.reached == Reached::Whole && self.reached.contains(steps))
            || (self.gone_into.contains(steps) && index.goes_into(below))
    }
}

/// The verdicts `reaches` names: those that count for one of them.
fn counted_by<'r>(reaches: impl Iterator<Item = &'r Reach>) -> CountedVerdicts<'r> {
    let listed = reaches.flat_map(|reach| &reach.constraints);
    CountedVerdicts::of(listed.inspect(|_| step()))
}

/// A link of a group read before its first trial: a constraint of the
/// problem's own, below the owner, and the guard cells it is listed under,
/// outermost first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinkRead {
    pub(crate) constraint: ConstraintName,
    pub(crate) guards: Vec<GuardAt>,
}

/// Whether a link read before the first trial is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkPresence {
    /// Every guard holds.
    Present,
    /// A guard does not hold: the link splits its group into parts.
    Absent,
    /// A guard is undefined: the link is taken as present, and ties.
    Undetermined,
}

/// One unknown of the body's own problem. Only [`OwnProblem::unknowns`]
/// hands one out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OwnUnknown<'p> {
    unknown: &'p ProblemUnknown,
    relation: &'p ProblemRelation,
}

impl<'p> OwnUnknown<'p> {
    /// Its step below its instance, which is also its decision node's step
    /// below the instance's `solves`.
    // G-allow: a solve's body finds each unknown's listed candidates by it (reify-eval-solve)
    pub fn step(&self) -> Step {
        self.unknown.step()
    }

    /// Its name below the owner.
    // G-allow: a solve's body names an unknown in its reasons with it (reify-eval-solve)
    pub fn name(&self) -> UnknownName {
        self.unknown.name()
    }

    /// How its `auto` is written, where it is a sub's placement written
    /// `at auto`; `None` for every other unknown.
    // G-allow: leaf φ reads a placement's free mark and parameters (reify-eval-solve, #11860)
    pub fn placement(&self) -> Option<&'p PlacementAuto> {
        self.unknown.placement.as_ref()
    }

    /// What it is solved as, from its declared type: a sub's argument
    /// `auto` by the parameter that receives it, a placement other.
    // G-allow: reify-eval-solve's solve body reads it for its answers (a real unknown that differs across the best) and its part-level not-built kinds (which search would derive the candidates)
    pub fn sort(&self) -> UnknownSort {
        self.unknown.sort
    }

    /// Its declared value type: a named unknown's declared type, an
    /// argument `auto`'s receiving parameter's, a constructor's `auto`'s
    /// too; none for a placement and an unknown declared a structure or
    /// text. The flat problem types its auto by it (solve-on-the-core κ₁
    /// #11846).
    pub(crate) fn value_type(&self) -> Option<&'p reify_core::Type> {
        self.unknown.value_type.as_ref()
    }
}

/// Where an unknown stands for its instance's solve, read before the
/// first trial.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Presence {
    /// Its guards hold, and it is not given under a guard that holds.
    Own,
    /// A guard of it does not hold, or it is given under one that does.
    NotOwn,
    /// The first guard read that was undefined, its class, and where its
    /// cause starts, followed before the first trial as a gap is (leaf η
    /// #11843).
    Undetermined {
        guard: GuardName,
        class: Class,
        cause: Vec<PlaceName>,
    },
    /// A guard failed.
    Failed(ReadFailed),
}

/// The problem of the body's own instance, read at
/// `Ref::binding(INSTANCE)/problem`; failed where it failed, or where it
/// is not there, which a present instance never is.
// G-allow: a solve's body reads its problem through it (reify-eval-solve)
pub async fn problem(cx: &Cx) -> Result<OwnProblem, ReadFailed> {
    let at = below_instance([&step_map::problem()]);
    match core_seam::read_each::<Problem>(cx, std::slice::from_ref(&at))
        .await
        .pop()
        .expect("one read gives one answer")
    {
        Read::Value(problem) => Ok(OwnProblem(problem)),
        Read::Absent | Read::PresenceUndetermined(_) | Read::Failed => Err(ReadFailed::untyped(at)),
    }
}

/// Reads, in one request, what the problem's constraints read from
/// outside its instance: the cells of the arguments its declarer wrote,
/// but those of its own unknowns, whose cells read this solve, and the
/// names of its braces' writer, at the writer. Failed where the first of
/// them failed. So under a trial of its writer's solve, a solve takes in
/// what that trial supposes of those names before it opens a view of its
/// own, and nests inside that view (instance plan 5.6).
// G-allow: the solve seam's read of what a trial is given; its tests read it through the test-only walk probe (solve_probe), and reify-eval-solve reads `given_to`
pub async fn given(cx: &Cx, problem: &OwnProblem) -> Result<(), ReadFailed> {
    let outside = &problem.0.outside;
    let arguments = outside.arguments.iter().cloned().map(Input::Parameter);
    let writer = outside
        .writer
        .iter()
        .map(|name| Input::Writer(WriterRead::own(name.clone())));
    let unknowns: Vec<UnknownName> = problem.unknowns().map(|own| own.name()).collect();
    read_given(cx, problem, &unknowns, arguments.chain(writer).collect()).await
}

/// Where a solve reads what an input gives, before its first trial.
pub(crate) struct GivenRead {
    pub(crate) input: Input,
    pub(crate) at: Ref,
    /// What is read, as a solve blocked by it names it.
    named: BlockedAt,
}

impl GivenRead {
    /// Where `input` is read: a parameter's argument at the parameter's
    /// cell, a value handed on by path at the instance's cell of it,
    /// `/handed[p]`, and what the braces read of their writer at the very cell
    /// the line reads, below the writer: a member's, or the value of an
    /// instance a function takes (`/as-value`). The one place each kind of
    /// input is mapped to where it is read, and to what names it.
    ///
    /// A plain value's cell is there whatever the subs on the path are
    /// ([`crate::handed_cells`]), so a guard on the path the solve's own
    /// unknowns decide does not make the read wait on the solve; it is named
    /// by the typed steps of the parameter the path ends at, since none
    /// names that cell.
    fn of(input: Input) -> Self {
        let (at, named) = match &input {
            Input::Parameter(name) => (
                below_instance([&step_map::member(name)]),
                BlockedAt::Below(vec![PathStep::Member(name.clone())]),
            ),
            Input::Handed(path) => (
                below_instance([&step_map::handed(path)]),
                BlockedAt::Below(
                    path.through()
                        .iter()
                        .chain([path.parameter()])
                        .cloned()
                        .map(PathStep::Member)
                        .collect(),
                ),
            ),
            Input::Writer(read) => {
                let steps = read.cell_steps();
                (cell_at_writer(&steps), BlockedAt::AtWriter(steps))
            }
        };
        Self { input, at, named }
    }

    /// What it answers where the read failed, given to the group of
    /// `unknowns` of `problem`.
    fn failed(self, problem: &OwnProblem, unknowns: &[UnknownName]) -> ReadFailed {
        ReadFailed {
            constraints: problem.lines_reading(&self.input, unknowns),
            at: self.at,
            named: Some(self.named),
        }
    }
}

/// Where a solve reads each of `inputs`, given to unknowns of `problem`,
/// before its first trial, in their order, but those that are the problem's
/// own unknowns, whose cells read the solve itself.
pub(crate) fn given_reads(problem: &OwnProblem, inputs: Vec<Input>) -> Vec<GivenRead> {
    let own: Vec<Step> = problem
        .0
        .unknowns
        .iter()
        .map(ProblemUnknown::step)
        .collect();
    let is_own = |input: &Input| match input {
        Input::Parameter(name) => own.contains(&step_map::member(name)),
        Input::Handed(_) | Input::Writer(_) => false,
    };
    inputs
        .into_iter()
        .filter(|input| !is_own(input))
        .map(GivenRead::of)
        .collect()
}

/// Reads, in one request, what each of `inputs` gives ([`given_reads`]) the
/// group of `unknowns`. Failed where the first of them failed, naming, where
/// it is a read of the writer, the constraints of the braces for which the
/// group is given it ([`OwnProblem::lines_reading`]).
async fn read_given(
    cx: &Cx,
    problem: &OwnProblem,
    unknowns: &[UnknownName],
    inputs: Vec<Input>,
) -> Result<(), ReadFailed> {
    let reads = given_reads(problem, inputs);
    let at: Vec<Ref> = reads.iter().map(|read| read.at.clone()).collect();
    let fates = core_seam::failures_at(cx, &at).await;
    match reads
        .into_iter()
        .zip(fates)
        .find(|(_, fate)| *fate == Fate::Failed)
    {
        Some((read, _)) => Err(read.failed(problem, unknowns)),
        None => Ok(()),
    }
}

/// Reads, in one request, what the group of `unknowns` is given
/// (`OwnProblem::inputs_given_to`), as [`given`] reads what the whole
/// instance is: an argument's cell at the instance, but that of an unknown
/// of the problem; a value handed on by path at the instance's own cell of
/// it, `/handed[p]`, where something the group uses can read it; and a
/// writer's name at the writer. Failed where the first of them failed.
// G-allow: reify-eval-solve's before_first_trial reads what a group is given through it
pub async fn given_to(
    cx: &Cx,
    problem: &OwnProblem,
    unknowns: &[UnknownName],
) -> Result<(), ReadFailed> {
    read_given(cx, problem, unknowns, problem.inputs_given_to(unknowns)).await
}

/// Whether each link of the group of `unknowns` read before its first
/// trial (`OwnProblem::links_read_before_trial`) is there: its guards
/// read outermost first, one per request, as [`presence`] reads an
/// unknown's, stopping at the first that does not hold or is undefined.
/// Failed where a guard failed, naming it: that blocks the solve.
pub(crate) async fn link_presence(
    cx: &Cx,
    problem: &OwnProblem,
    unknowns: &[UnknownName],
) -> Result<Vec<(ConstraintName, LinkPresence)>, ReadFailed> {
    let mut read = Vec::new();
    for link in problem.links_read_before_trial(unknowns) {
        let presence = guards_presence(cx, &link.guards).await?;
        read.push((link.constraint, presence));
    }
    Ok(read)
}

/// Whether a link listed under `guards` is there: its guards read
/// outermost first, one per request, as [`presence`] reads an unknown's,
/// stopping at the first that does not hold (absent) or is undefined
/// (undetermined, so it ties). Failed where a guard failed, naming it:
/// that blocks the solve. The one reading of a link's guards before the
/// first trial, a constraint's or an objective's.
pub(crate) async fn guards_presence(
    cx: &Cx,
    guards: &[GuardAt],
) -> Result<LinkPresence, ReadFailed> {
    for guard in guards {
        match holds(cx, guard).await {
            Held::Holds => {}
            Held::DoesNotHold => return Ok(LinkPresence::Absent),
            Held::Failed(failed) => return Err(failed),
            Held::Undetermined { .. } => return Ok(LinkPresence::Undetermined),
        }
    }
    Ok(LinkPresence::Present)
}

/// Whether `unknown` is the body's own: its guards read outermost first,
/// one per request, stopping at the first that does not hold, then the
/// guard it is given under, where it is one.
///
/// # Panics
///
/// As [`guards::test_reading`] says, on a guard cell that is absent or of
/// the wrong type, which no problem lists.
// G-allow: a solve's body reads its unknowns' presence through it (reify-eval-solve)
pub async fn presence(cx: &Cx, unknown: OwnUnknown<'_>) -> Presence {
    for guard in &unknown.unknown.guards {
        match holds(cx, guard).await {
            Held::Holds => {}
            Held::DoesNotHold => return Presence::NotOwn,
            Held::Undetermined { class, answered } => {
                return undetermined(cx, guard, class, &answered).await;
            }
            Held::Failed(failed) => return Presence::Failed(failed),
        }
    }
    let Some(given_under) = &unknown.unknown.given_under else {
        return Presence::Own;
    };
    match holds(cx, given_under).await {
        Held::Holds => Presence::NotOwn,
        Held::DoesNotHold => Presence::Own,
        Held::Undetermined { class, answered } => {
            undetermined(cx, given_under, class, &answered).await
        }
        Held::Failed(failed) => Presence::Failed(failed),
    }
}

/// What one guard cell says.
enum Held {
    Holds,
    DoesNotHold,
    /// Undefined, of this class, the cell having answered `answered`.
    Undetermined {
        class: Class,
        answered: Answered,
    },
    Failed(ReadFailed),
}

/// What the guard cell at `guard` says under its condition.
async fn holds(cx: &Cx, guard: &GuardAt) -> Held {
    let at = below_instance(&guard.steps);
    let answered = guards::read(cx, &at).await;
    match guards::test_reading(&at, &guard.test(), answered.clone()) {
        GuardReading::Holds => Held::Holds,
        GuardReading::DoesNotHold => Held::DoesNotHold,
        GuardReading::Undetermined(class) => Held::Undetermined { class, answered },
        GuardReading::Failed => Held::Failed(ReadFailed::below(&guard.steps)),
    }
}

/// An unknown's presence where its guard `guard` is undefined, of `class`,
/// its cell having answered `answered`: the guard, and where its cause
/// starts. An undefined cell's cause is followed through the cells and
/// instances below the owner by the rule a gap is followed by
/// (`cause_follow`), with plain reads, since no trial is open yet; a cell
/// of undetermined presence, or undefined with no cause, starts at itself.
async fn undetermined(cx: &Cx, guard: &GuardAt, class: Class, answered: &Answered) -> Presence {
    let cause = match answered {
        Answered::Undefined(undefined) => {
            followed(cx, Following::of_cell(guard.steps.clone(), undefined)).await
        }
        _ => vec![PlaceName::new(guard.steps.clone(), Located::Below)],
    };
    Presence::Undetermined {
        guard: GuardName::below_owner(guard.steps.clone()),
        class,
        cause,
    }
}

/// Where `following`'s cause starts, its reads made plainly, before the
/// first trial, as `Host::gap` makes them of final answers.
async fn followed(cx: &Cx, following: Following) -> Vec<PlaceName> {
    cause_follow::drive(following, &mut Plain(cx)).await.starts
}

/// The follower's reads made plainly below the solve's instance, before
/// the first trial: the reads of one batch in one request.
struct Plain<'c>(&'c Cx);

impl FollowerSeam for Plain<'_> {
    async fn read_each<T: reify_eval_core::Value>(&mut self, at: &[Vec<Step>]) -> Vec<Read<T>> {
        let at: Vec<Ref> = at.iter().map(below_instance).collect();
        core_seam::read_each::<T>(self.0, &at).await
    }
}

/// The ref of the cell at the typed steps `steps` below the solve's writer.
///
/// # Panics
///
/// On a typed step no kind of this crate declares a child at: the second
/// output names a cell of the writer, or of an instance below it, by a
/// member, an element, a connector or a made site, or the value of one of
/// these instances by `/as-value`.
pub(crate) fn cell_at_writer(steps: &[PathStep]) -> Ref {
    step_map::core_steps(steps)
        .unwrap_or_else(|step| {
            panic!("the second output names a cell below the writer by steps it declares: {step:?}")
        })
        .into_iter()
        .fold(Ref::binding(WRITER), Ref::step)
}

/// The ref of the node at `steps` below the solve's instance.
pub(crate) fn below_instance<'a>(steps: impl IntoIterator<Item = &'a Step>) -> Ref {
    steps
        .into_iter()
        .fold(Ref::binding(INSTANCE), |at, step| at.step(step.clone()))
}

#[cfg(test)]
mod tests {
    use reify_core::{PathElement, PathKey, PathName, PathStep};
    use reify_eval_core::{Ref, Step};

    use std::sync::Arc;

    use reify_eval_source::{DefinitionList, HandedPath, WriterRead};

    use super::{GivenRead, INSTANCE, OwnProblem, ReadFailed, WRITER, cell_at_writer, given_reads};
    use crate::affect::{Affectors, Input};
    use crate::constraint_name::{ConstraintName, GuardName, UnknownName};
    use crate::problem::{GuardedLink, UnknownSort};
    use crate::relation_steps::{assert_costs_what_is_listed, taken_by};
    use crate::solve_failure::{BlockedAt, SolveFailure};
    use crate::step_map;
    use crate::test_support::{self, Wide, compiled, member_step, wide_group};

    /// A given argument's cell and a guard's are named by their typed steps
    /// below the instance, so a body of the solve crate can answer
    /// "blocked" naming them without knowing how an instance is laid out.
    #[test]
    fn a_failed_cell_below_the_instance_blocks_the_solve_naming_it() {
        let argument = ReadFailed::below(&[member_step("load")]);
        assert_eq!(
            *argument.at(),
            Ref::binding(INSTANCE).step(member_step("load"))
        );
        assert_eq!(
            argument.blocked(),
            Some(SolveFailure::Blocked {
                by: BlockedAt::Below(vec![PathStep::Member(
                    PathName::new("load").expect("a name")
                )]),
                constraints: Vec::new(),
            })
        );
        let guard = ReadFailed::below(&[member_step("s"), step_map::guard(1)]);
        assert_eq!(
            guard.blocked(),
            Some(SolveFailure::Blocked {
                by: BlockedAt::Below(vec![
                    PathStep::Member(PathName::new("s").expect("a name")),
                    PathStep::Guard(1),
                ]),
                constraints: Vec::new(),
            })
        );
    }

    /// A value handed on by path is read at the instance's own cell of it,
    /// `/handed[leaf.t]`, which no typed step names, so a solve blocked by
    /// it names the parameter the path ends at.
    #[test]
    fn a_failed_handed_value_is_read_at_its_own_cell_and_named_by_its_parameter() {
        let name = |text: &str| PathName::new(text).expect("a name");
        let path = HandedPath::new(vec![name("leaf")], name("t")).expect("a path through a sub");
        let own = root_problem("structure def S { param w : Length = auto }\n", "S");
        let failed = GivenRead::of(Input::Handed(path.clone())).failed(&own, &[]);
        assert_eq!(
            *failed.at(),
            Ref::binding(INSTANCE).step(step_map::handed(&path))
        );
        assert_eq!(
            failed.blocked(),
            Some(SolveFailure::Blocked {
                by: BlockedAt::Below(vec![
                    PathStep::Member(name("leaf")),
                    PathStep::Member(name("t"))
                ]),
                constraints: Vec::new(),
            })
        );
    }

    /// What a line of the braces reads of their writer is named below the
    /// writer, by the steps of the very cell it is read at, so a solve
    /// blocked by it says which instance the steps are below; with the
    /// constraint that reads it. A read of the flat problem outside its owner
    /// is named so too, for no constraint.
    #[test]
    fn a_failed_read_of_the_writer_blocks_the_solve_naming_it_below_the_writer() {
        let definitions = compiled(
            "structure def Leaf { param t : Length = 1mm }\n\
             structure def Plate { let x : Length = auto }\n\
             structure def Asm { sub leaf : Leaf  sub p : Plate { constraint x >= self.leaf.t } \
             }\n",
        );
        let own = written_problem(&definitions, "Plate", "Asm", "p");
        let group = [unknown_named(&own, "x")];
        let [read] = <[GivenRead; 1]>::try_from(given_reads(&own, own.inputs_given_to(&group)))
            .unwrap_or_else(|_| panic!("`x` is given the one read of the writer"));
        let at = Ref::binding(WRITER)
            .step(member_step("leaf"))
            .step(member_step("t"));
        for (failed, constraints) in [
            (
                read.failed(&own, &group),
                vec![vec![PathStep::Braces, PathStep::Constraint(0)]],
            ),
            (
                ReadFailed::at_writer(&[member_step("leaf"), member_step("t")]),
                Vec::new(),
            ),
        ] {
            assert_eq!(*failed.at(), at);
            assert_eq!(
                failed.blocked(),
                Some(SolveFailure::Blocked {
                    by: BlockedAt::AtWriter(vec![
                        PathStep::Member(name("leaf")),
                        PathStep::Member(name("t")),
                    ]),
                    constraints,
                })
            );
        }
    }

    /// An instance's problem is nothing a program writes: the body answers
    /// the core's blocked-by at its ref instead.
    #[test]
    fn a_failed_problem_gives_no_solve_failure() {
        let problem = Ref::binding(INSTANCE).step(step_map::problem());
        let failed = ReadFailed::untyped(problem.clone());
        assert_eq!(failed.blocked(), None);
        assert_eq!(*failed.at(), problem);
    }

    /// A body reads how its placement's `auto` is written from its own
    /// unknown (PRD solve-on-the-core 5.3 item 4), for leaf φ (#11860); an
    /// unknown that is no placement carries no form.
    #[test]
    fn an_own_unknown_says_how_its_placement_s_auto_is_written() {
        let definitions = compiled(
            "structure def Pin { param d : Length = 2mm }\n\
             structure def Holder { sub pin : Pin at auto(seed = 3mm)  let x : Length = auto }\n",
        );
        let own = OwnProblem(Arc::new(test_support::problem_in(
            &definitions,
            "Holder",
            None,
            None,
        )));
        let forms: Vec<Option<(bool, Vec<&str>)>> = own
            .unknowns()
            .map(|unknown| {
                unknown.placement().map(|placement| {
                    let names = placement
                        .parameters
                        .iter()
                        .map(|parameter| parameter.name.as_str())
                        .collect();
                    (placement.free, names)
                })
            })
            .collect();
        assert_eq!(forms, [Some((false, vec!["seed"])), None]);
    }

    /// A body reads the sort of each of its unknowns from its declared type
    /// (a sub's argument `auto` from the parameter that receives it): a
    /// scalar of any dimension is real, an integer, a boolean or an
    /// enumeration discrete, anything else other. It says which search
    /// derives a part's candidates, and whether a tie is the default's.
    #[test]
    fn an_own_unknown_says_its_sort() {
        let definitions = compiled(
            "enum Mode { Fast, Slow }\n\
             structure def Child { param len : Length = 1mm }\n\
             structure def S { param a : Length = auto  let r : Real = auto  param n : Int = \
             auto  param b : Bool = auto  param m : Mode = auto  param s : String = auto  sub \
             c : Child { len = auto } }\n",
        );
        let own = OwnProblem(Arc::new(test_support::problem_in(
            &definitions,
            "S",
            None,
            None,
        )));
        let names = ["a", "r", "n", "b", "m", "s"].map(member_step);
        let sorts: Vec<(Step, UnknownSort)> = own
            .unknowns()
            .map(|unknown| (unknown.step(), unknown.sort()))
            .collect();
        let steps: Vec<&Step> = sorts.iter().map(|(step, _)| step).collect();
        assert_eq!(
            steps[..6],
            names.iter().collect::<Vec<_>>()[..],
            "{sorts:?}"
        );
        let sorts: Vec<UnknownSort> = sorts.into_iter().map(|(_, sort)| sort).collect();
        assert_eq!(
            sorts,
            [
                UnknownSort::Real,
                UnknownSort::Real,
                UnknownSort::Discrete,
                UnknownSort::Discrete,
                UnknownSort::Discrete,
                UnknownSort::Other,
                // `c`'s `len = auto`, received by a `Length` parameter.
                UnknownSort::Real,
            ]
        );
    }

    /// A constructor call's `auto` is sorted by the declared type of the
    /// parameter it fills, as a sub's argument `auto` is: `t : Length`
    /// real, `n : Int` discrete.
    #[test]
    fn a_constructor_auto_s_sort_is_the_type_of_the_parameter_it_fills() {
        let definitions = compiled(
            "structure def Plate { param t : Length   param n : Int }\n\
             structure def S { let d = Plate(t: auto, n: auto) }\n",
        );
        let own = OwnProblem(Arc::new(test_support::problem_in(
            &definitions,
            "S",
            None,
            None,
        )));
        let sorts: Vec<UnknownSort> = own.unknowns().map(|unknown| unknown.sort()).collect();
        assert_eq!(sorts, [UnknownSort::Real, UnknownSort::Discrete]);
    }

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("an identifier")
    }

    /// The problem of the instance of `definition` the sub `sub` of
    /// `declarer` declares, with what `declarer` writes for it.
    fn written_problem(
        definitions: &DefinitionList,
        definition: &str,
        declarer: &str,
        sub: &str,
    ) -> OwnProblem {
        OwnProblem(Arc::new(test_support::written_problem(
            definitions,
            definition,
            declarer,
            sub,
        )))
    }

    /// The problem of a root of `definition`, written in `source`.
    fn root_problem(source: &str, definition: &str) -> OwnProblem {
        OwnProblem(Arc::new(test_support::root_problem(source, definition)))
    }

    /// The name of the unknown of `problem` at the member `member`.
    fn unknown_named(problem: &OwnProblem, member: &str) -> UnknownName {
        problem
            .unknowns()
            .find(|unknown| unknown.step() == member_step(member))
            .unwrap_or_else(|| panic!("{member} is an unknown"))
            .name()
    }

    /// What a group is given is only what its own constraints read
    /// (decision D6; specification Part 5 point 11, per group): an argument
    /// only another group's constraint reads is not given to it, and a
    /// name of the braces' writer that a braces constraint counting for
    /// the group reads is.
    #[test]
    fn a_group_is_given_only_what_its_constraints_read() {
        let definitions = compiled(
            "structure def Plate { param note : Length = 0mm   let x : Length = auto   \
             constraint x == 3mm   let y : Length = auto   constraint y >= note   \
             constraint y <= 9mm }\n\
             structure def Asm { param s : Length = 4mm   sub p : Plate { note = 2mm   \
             constraint y >= self.s } }\n",
        );
        let own = written_problem(&definitions, "Plate", "Asm", "p");
        let x = [unknown_named(&own, "x")];
        let y = [unknown_named(&own, "y")];
        assert_eq!(own.inputs_given_to(&x), Vec::<Input>::new());
        assert_eq!(
            own.inputs_given_to(&y),
            [
                Input::Parameter(name("note")),
                Input::Writer(WriterRead::own(name("s")))
            ]
        );
    }

    /// A leaf with one length, which the entries of a keyed collection are.
    const LEAF: &str = "structure def Leaf { param t : Length = 1mm }\n";

    /// A block over a keyed collection counts verdict by verdict, and a group
    /// is given an argument by the verdict: one that only an entry its
    /// unknowns do not reach is given is not given to it.
    #[test]
    fn a_group_is_not_given_an_argument_only_another_entry_reads() {
        let definitions = compiled(&format!(
            "{LEAF}structure def Mid {{ param p : Length = 1mm   param q : Length = 1mm   \
             let x : Length = auto   \
             sub ys : Keyed<Leaf> {{ \"a\" => {{ t = x }}   \"b\" => {{ t = p }} }}   \
             forall e in self.ys: constraint e.t <= 9mm   constraint x >= q }}\n\
             structure def Top {{ sub m : Mid {{ p = 8mm   q = 7mm }} }}\n"
        ));
        let own = written_problem(&definitions, "Mid", "Top", "m");
        let x = [unknown_named(&own, "x")];
        assert_eq!(own.inputs_given_to(&x), [Input::Parameter(name("q"))]);
    }

    /// What a block in the braces reads of their writer is given by the block:
    /// to each group a verdict of it counts for, and to no other where one
    /// does, though a verdict of it counts for no unknown. By the verdict, that
    /// one would give `o.t`, which `z`'s own answer decides, to `z`'s solve.
    #[test]
    fn a_read_of_the_writer_is_given_to_the_groups_a_verdict_of_its_block_counts_for() {
        let definitions = compiled(&format!(
            "{LEAF}structure def Mid {{ let x : Length = auto   let z : Length = auto   \
             constraint x >= 5mm   constraint z <= 8mm   \
             sub ys : Keyed<Leaf> {{ \"a\" => {{ t = x }}   \"b\" => {{ t = 5mm }} }} }}\n\
             structure def Top {{ sub m : Mid {{ forall e in ys: constraint e.t <= self.o.t }}   \
             sub o : Leaf {{ t = self.m.z }} }}\n"
        ));
        let own = written_problem(&definitions, "Mid", "Top", "m");
        let given_at = |member: &str| -> Vec<Ref> {
            let group = [unknown_named(&own, member)];
            given_reads(&own, own.inputs_given_to(&group))
                .into_iter()
                .map(|read| read.at)
                .collect()
        };
        let o_t = [PathStep::Member(name("o")), PathStep::Member(name("t"))];
        assert_eq!(given_at("x"), [cell_at_writer(&o_t)]);
        assert_eq!(given_at("z"), Vec::<Ref>::new());
    }

    /// What a solve blocked by such a read names is each verdict of the block
    /// that reads it and counts for the solve's group, or for no unknown: not
    /// one that counts for another group alone.
    #[test]
    fn a_read_of_the_writer_that_fails_names_each_verdict_that_is_the_group_s() {
        let definitions = compiled(&format!(
            "{LEAF}structure def Two {{ let x : Length = auto   let z : Length = auto   \
             constraint x >= 5mm   constraint z >= 5mm   \
             sub ys : Keyed<Leaf> {{ \"a\" => {{ t = x }}   \"b\" => {{ t = z }}   \
             \"c\" => {{ t = 5mm }} }} }}\n\
             structure def Top {{ param s : Length = 7mm   \
             sub m : Two {{ forall e in ys: constraint e.t <= self.s }} }}\n"
        ));
        let own = written_problem(&definitions, "Two", "Top", "m");
        let read = Input::Writer(WriterRead::own(name("s")));
        let on = |key: &str| {
            ConstraintName::below_owner(vec![
                step_map::braces_constraint(0),
                step_map::element(&PathElement::Key(PathKey::new(key))),
            ])
        };
        for (member, keys) in [("x", ["a", "c"]), ("z", ["b", "c"])] {
            let group = [unknown_named(&own, member)];
            assert_eq!(own.lines_reading(&read, &group), keys.map(on), "`{member}`");
        }
    }

    /// A name of the braces' writer that a braces constraint counting for
    /// no unknown of the problem reads is given to every group: whether an
    /// unknown reaches it through the writer's own cells is the writer's,
    /// which the problem cannot tell, and where the source cannot tell, it
    /// counts (specification 1, "Counts"; solve-braces/writer-flange-read-
    /// by-braces-constraint-is-cycle).
    #[test]
    fn a_writer_name_a_braces_constraint_of_no_unknown_reads_is_given_to_every_group() {
        let definitions = compiled(
            "structure def Flange { param d : Length   constraint d >= 5mm }\n\
             structure def Motor { param shaft_d : Length = auto   constraint shaft_d >= 4mm   \
             constraint shaft_d <= 4mm   param mount : Flange   let w : Length = auto   \
             constraint w == 1mm }\n\
             structure def Rig { let f = Flange(d: self.m.shaft_d)   \
             sub m : Motor { mount = f   constraint f.d >= 5mm } }\n",
        );
        let own = written_problem(&definitions, "Motor", "Rig", "m");
        for member in ["shaft_d", "w"] {
            let group = [unknown_named(&own, member)];
            let read: Vec<Ref> = given_reads(&own, own.inputs_given_to(&group))
                .into_iter()
                .map(|read| read.at)
                .collect();
            assert!(
                read.contains(&cell_at_writer(&[PathStep::Member(name("f"))])),
                "{member}'s group is given what the line reads of the writer, the value `f`"
            );
        }
    }

    /// What a group is given of its braces' writer is read at the very cell the
    /// line reads: a member of another sub at that member, and a sub that a
    /// function takes at its value, which is there only by what the sub is
    /// given. Reading the sub alone, which says only that it is there, would
    /// take in nothing of an outer trial, and the solve would wait for the
    /// outer one (#13156).
    #[test]
    fn what_a_line_of_the_braces_reads_is_read_at_its_own_cell() {
        let definitions = compiled(
            "structure def Leaf { param t : Length = 1mm }\n\
             fn t_of(leaf : Leaf) -> Length { leaf.t }\n\
             structure def Plate { let x : Length = auto }\n\
             structure def Asm { sub leaf : Leaf   sub p : Plate { constraint x >= self.leaf.t   \
             constraint x >= t_of(self.leaf) } }\n",
        );
        let own = written_problem(&definitions, "Plate", "Asm", "p");
        let group = [unknown_named(&own, "x")];
        let read: Vec<Ref> = given_reads(&own, own.inputs_given_to(&group))
            .into_iter()
            .map(|read| read.at)
            .collect();
        let leaf = Ref::binding(WRITER).step(member_step("leaf"));
        assert_eq!(
            read,
            [
                leaf.clone().step(step_map::as_value()),
                leaf.step(member_step("t")),
            ]
        );
    }

    /// A link whose guard no unknown of the group can affect is read
    /// before the first trial, so an absent one splits the group into
    /// parts; one an unknown of the group can affect ties, and is not
    /// (specification 1, "Link"; solve-nesting/absent-link-splits-unknowns-
    /// into-parts).
    #[test]
    fn a_link_no_unknown_of_the_group_can_affect_is_read_before_the_first_trial() {
        let model = |guard: &str| {
            format!(
                "structure def S {{ param link : Bool = false   let a : Length = auto   let b \
                 : Length = auto   constraint a >= 5mm   constraint a <= 3mm   constraint b == \
                 7mm   constraint a + b <= 100mm where {guard}   minimize a * b where link }}\n"
            )
        };
        let own = root_problem(&model("link"), "S");
        let group = [unknown_named(&own, "a"), unknown_named(&own, "b")];
        let read: Vec<(ConstraintName, Vec<GuardName>)> = own
            .links_read_before_trial(&group)
            .iter()
            .map(|link| {
                let guards = link
                    .guards
                    .iter()
                    .map(|guard| GuardName::below_owner(guard.steps.clone()))
                    .collect();
                (link.constraint.clone(), guards)
            })
            .collect();
        assert_eq!(
            read,
            [(
                ConstraintName::below_owner(vec![step_map::constraint(3)]),
                vec![GuardName::below_owner(vec![step_map::guard(0)])],
            )]
        );
        // The objective is listed under its guard, which nothing of the
        // problem can affect, and is not among the constraint links read.
        let objective = own
            .as_problem()
            .links
            .iter()
            .find(|link| link.link == GuardedLink::Objective(0))
            .expect("the objective is listed under its guard");
        assert_eq!(objective.affected_by, Some(Affectors::default()));
        let tied = root_problem(&model("b > 10mm"), "S");
        let group = [unknown_named(&tied, "a"), unknown_named(&tied, "b")];
        assert!(tied.links_read_before_trial(&group).is_empty());
    }

    /// A block over a keyed collection under a guard no unknown can affect is
    /// one link read first, under its own name, where a verdict of it counts
    /// for the group, however many do; and none for a group no verdict of it
    /// counts for.
    #[test]
    fn a_guarded_block_is_read_once_before_the_first_trial_where_a_verdict_of_it_counts() {
        let own = root_problem(
            &format!(
                "{LEAF}structure def S {{ param link : Bool = false   let a : Length = auto   \
                 let b : Length = auto   let c : Length = auto   constraint c >= 1mm   \
                 sub xs : Keyed<Leaf> {{ \"a\" => {{ t = a }}   \"b\" => {{ t = b }} }}   \
                 where link {{ forall e in self.xs: constraint e.t <= 7mm }} }}\n"
            ),
            "S",
        );
        let [a, b, c] = ["a", "b", "c"].map(|member| unknown_named(&own, member));
        let read = |group: &[UnknownName]| -> Vec<ConstraintName> {
            own.links_read_before_trial(group)
                .into_iter()
                .map(|link| link.constraint)
                .collect()
        };
        let block = ConstraintName::below_owner(vec![step_map::constraint(1)]);
        assert_eq!(read(std::slice::from_ref(&a)), std::slice::from_ref(&block));
        assert_eq!(read(&[a, b]), [block]);
        assert_eq!(read(&[c]), []);
    }

    /// Finding the links a group of M joined unknowns reads first costs what
    /// the relation lists, M squared: what counts for the group is not
    /// searched for each guarded constraint, nor the group for each unknown
    /// a guard's affectors name.
    #[test]
    fn finding_the_links_a_wide_group_reads_first_costs_what_the_relation_lists() {
        for shape in [Wide::Guarded, Wide::AnotherGroupGuarded] {
            assert_costs_what_is_listed(&format!("the links read first in {shape:?}"), |m| {
                let own = OwnProblem(Arc::new(shape.problem(m)));
                let group = wide_group(own.relation());
                taken_by(|| own.links_read_before_trial(&group)).1
            });
        }
    }

    /// Finding what a group of M joined unknowns is given costs what the
    /// relation lists, M squared, and so where the instance is given M
    /// inputs of which the group is given none: neither what counts for the
    /// group nor the terms it affects are searched for each input.
    #[test]
    fn finding_what_a_wide_group_is_given_costs_what_the_relation_lists() {
        assert_costs_what_is_listed("what the group of Given is given", |m| {
            let own = OwnProblem(Arc::new(Wide::Given.problem(m)));
            assert_eq!(own.relation().inputs.len(), m, "the instance is given M");
            let group = wide_group(own.relation());
            let (given, steps) = taken_by(|| own.inputs_given_to(&group));
            assert_eq!(given, Vec::<Input>::new(), "no input meets the group");
            steps
        });
    }
}
