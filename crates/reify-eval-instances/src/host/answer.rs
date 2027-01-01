//! What the host answers at a typed path, in this crate's own terms: no
//! engine type leaks into these.

use std::any::Any;
use std::collections::BTreeMap;
use std::sync::Arc;

use reify_core::{DefinitionName, PathKey, PathName, PathStep};
use reify_eval_core::{Erased, InputKey, Value};
use reify_eval_source::{Argument, MemberTable, Sense};
use reify_expr::kleene::KBool;

use crate::affect::ProblemRelation;
use crate::bodies::Bodies;
use crate::cause::Class;
use crate::cell_result::CellResult;
use crate::constraint_name::{self, ConstraintName, PlaceName, UnknownName};
use crate::decision::{Decision, Note, SettledBy};
use crate::display_list::{DisplayList, Drawn, Placement};
use crate::elements::Elements;
use crate::export_set::{ExportSet, Exported};
use crate::failure::InstanceFailure;
use crate::forall_block::BlockElements;
use crate::forall_values::BlockValues;
use crate::instance::PresentInstance;
use crate::kernel_slot::CallAnswer;
use crate::measured::Measured;
use crate::objective_line::ObjectiveLine;
use crate::port::PortGroup;
use crate::problem::{
    ChildInstances, GuardAt, OutsideReads, PlacementAuto, Problem, ProblemChild, ProblemUnknown,
    UnknownAt,
};
use crate::rank_record::{PartRanks, RankRecord};
use crate::solve_failure::SolveFailure;
use crate::solve_reason::{Reason, StoppedBy};
use crate::solve_results::{Planning, ReadSource, SolveReport, SolveResult};
use crate::step_map;
use crate::summary_result::{Group, SummaryResult};
use crate::tolerance_class::ToleranceClass;
use crate::trial_verdict::{BestPoint, TrialState, TrialVerdict};
use crate::verdict::{Verdict, VerdictState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostAnswer {
    Absent,
    /// An instance, a collection of instances, a forall block, or a port.
    Present,
    /// A cell's value.
    Value(reify_ir::Value),
    /// A verdict: a constraint's, or the built-in one on arguments.
    Verdict(VerdictAnswer),
    /// An instance's summary.
    Summary(SummaryAnswer),
    /// What an instance tells a solve.
    Problem(ProblemAnswer),
    /// What a solve decided for an unknown.
    Decision(DecisionAnswer),
    /// The groups a planning node found.
    Planning(PlanningAnswer),
    /// What a solve decided for each unknown of its group.
    Solve(SolveAnswer),
    /// A report node's report.
    Report(ReportAnswer),
    /// The names of an instance's members that are bodies, in declaration
    /// order (docs/prds/geometry-on-the-core.md 5.5).
    Bodies(Vec<String>),
    /// An instance's display list: its bodies, then its single subs, each
    /// in declaration order (docs/prds/geometry-on-the-core.md 5.8).
    DisplayList(Vec<DrawnAnswer>),
    /// An instance's export set: its final body unless it is aux, then
    /// each non-aux single sub's set placed by its `at`, in declaration
    /// order (docs/prds/geometry-on-the-core.md 5.8).
    ExportSet(Vec<ExportedAnswer>),
    Failed(AnswerFailure),
    /// No answer follows from the inputs: a failure outside them, as text.
    Pending(String),
    /// A value of a type no answer classifies yet, by its type's name.
    Internal(&'static str),
}

/// One item of an instance's display list (geometry-on-the-core 5.8): a
/// body of the instance, or a single sub with its placement, each with
/// whether it is written `aux`. A drawer hides everything below a hidden
/// sub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DrawnAnswer {
    Body {
        name: String,
        hidden: bool,
    },
    Sub {
        name: String,
        hidden: bool,
        at: PlacementAnswer,
    },
}

/// Where a sub of a display list is placed in its declarer's frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlacementAnswer {
    /// Written with no `at`.
    Unplaced,
    /// The value of its placement cell.
    At(reify_ir::Value),
    /// Its placement is undefined, or whether it is there undetermined, of
    /// this class.
    Undefined(Class),
}

/// One entry of an instance's export set (geometry-on-the-core 5.8): a
/// shape in the instance's frame, or a body whose shape is undefined, or
/// whose presence is undetermined, of this class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportedAnswer {
    Shape(reify_ir::GeometryDescription),
    Undefined(Class),
}

/// Where the gap of an undetermined verdict starts, its cause followed
/// through the final answer (PRD solve-on-the-core 5.3, leaf γ₂ #11837):
/// each place as typed steps below the root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GapAnswer {
    pub starts_at: Vec<Vec<PathStep>>,
}

/// A constraint's measure, read through the final answer (PRD
/// solve-on-the-core 5.6, leaf ε₁ #11838). It answers what its constraint
/// answers where that is absent or failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MeasureAnswer {
    /// The constraint is no combination of numeric comparisons.
    None,
    /// The node gives no constraint's verdict, so has no measure to ask:
    /// an instance, a cell, a summary, a forall block's own path (each of
    /// whose elements is a constraint with its own), or the built-in
    /// verdict on arguments.
    NoVerdict,
    /// Each comparison's difference, its left side less its right, in
    /// written order, and the state its comparisons imply under the
    /// connectives as written.
    Measure {
        differences: Vec<reify_ir::Value>,
        implies: ImpliedState,
    },
    /// The constraint is not there.
    Absent,
    /// Whether the constraint is there is undetermined, of this class.
    PresenceUndetermined(Class),
    Failed(AnswerFailure),
}

/// The state a measure's comparisons imply: the Kleene fold of the
/// language's comparison table over its connectives as written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImpliedState {
    Satisfied,
    Violated,
    Undetermined,
}

/// An objective term's cell, read through the final answer (leaf ε₁
/// #11838).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TermAnswer {
    /// A defined value.
    Value(reify_ir::Value),
    /// Undefined, of this class.
    Undefined(Class),
    /// The term is not there: its objective's guard is false, or the
    /// instance has no such term.
    Absent,
    /// Whether the term is there is undetermined, of this class.
    PresenceUndetermined(Class),
    Failed(AnswerFailure),
}

/// A verdict's state, and when it is undetermined, the class of why. Its
/// refs are not here: an explanation by path is the session layer's
/// (#10551).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerdictAnswer {
    Satisfied,
    Violated,
    Undetermined(Class),
}

/// A summary's counts in each of its four groups; each unknown a solve
/// decided nothing for, in its own right, with its reason; and where each
/// entry counted failed is (PRD solve-on-the-core 5.8, leaf η #11843). What
/// is counted violated or undetermined is not here, for the same reason as
/// a verdict's refs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryAnswer {
    pub constraints: GroupCounts,
    /// Everything at or below a purpose instance.
    pub purposes: GroupCounts,
    /// The built-in verdicts on arguments.
    pub arguments: GroupCounts,
    /// The members that failed.
    pub members: GroupCounts,
    /// Each unknown its solve decided nothing for, outside the counts.
    pub undecided: Vec<UndecidedAnswer>,
    /// Each entry counted failed, in any group, typed below the summary's
    /// instance.
    pub failed: Vec<Vec<PathStep>>,
}

/// An unknown its solve decided nothing for: where it is, typed below the
/// summary's instance; its reason, whose names are typed below the
/// unknown's own instance (`at` without its last step); and the class of
/// its cause, which is the reason's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndecidedAnswer {
    pub at: Vec<PathStep>,
    pub reason: ReasonAnswer,
    pub class: Class,
}

/// What one group of a summary counts, the undetermined by class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupCounts {
    pub violated: u32,
    pub undetermined_partial: u32,
    pub undetermined_other: u32,
    pub failed: u32,
}

/// A summary's counts summed over its groups, the undetermined of both
/// classes together: what a summary expectation states (PRD 5.4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Totals {
    pub violated: u32,
    pub undetermined: u32,
    pub failed: u32,
}

impl SummaryAnswer {
    /// The summary's counts, summed over the groups.
    // G-allow: an expectation's three counts (PRD 5.4); the corpus runner reads it, and the session layer's `check` (#10551) will
    pub fn totals(&self) -> Totals {
        [
            self.constraints,
            self.purposes,
            self.arguments,
            self.members,
        ]
        .iter()
        .fold(Totals::default(), |totals, group| Totals {
            violated: totals.violated + group.violated,
            undetermined: totals.undetermined
                + group.undetermined_partial
                + group.undetermined_other,
            failed: totals.failed + group.failed,
        })
    }
}

/// What an instance tells a solve (PRD 5.6 item 5), each step typed and
/// relative to the instance: its unknowns, constraints and objectives with
/// the guard cells each is under, what its constraints read from outside,
/// and its children as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProblemAnswer {
    pub unknowns: Vec<UnknownAnswer>,
    pub constraints: Vec<ConstraintAnswer>,
    pub objectives: Vec<ObjectiveAnswer>,
    pub outside: OutsideReadsAnswer,
    pub children: Vec<ChildAnswer>,
    /// What its unknowns and inputs can affect, as the problem carries it.
    pub relation: ProblemRelation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownAnswer {
    /// A named unknown's member, or an argument's `auto` site.
    pub at: Vec<PathStep>,
    pub guards: Vec<Vec<PathStep>>,
    /// The guard an `auto` parameter is given under by its declarer.
    pub given_under: Option<Vec<PathStep>>,
    /// How a sub's placement written `at auto` is written; `None` for every
    /// other unknown.
    pub placement: Option<PlacementAuto>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstraintAnswer {
    pub at: Vec<PathStep>,
    pub guards: Vec<Vec<PathStep>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectiveAnswer {
    pub sense: Sense,
    pub guards: Vec<Vec<PathStep>>,
}

/// The parameters whose arguments, and the names of the braces' writer,
/// the instance's constraints can read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutsideReadsAnswer {
    pub arguments: Vec<PathName>,
    pub writer: Vec<PathName>,
}

/// A child of a problem: a sub, a collection, or a typed connect's
/// connector, at its typed steps below the problem's instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildAnswer {
    pub at: Vec<PathStep>,
    pub definition: DefinitionName,
    pub guards: Vec<Vec<PathStep>>,
    pub instances: ChildInstancesAnswer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChildInstancesAnswer {
    One {
        arguments: Vec<Argument>,
        braces: Option<MemberTable>,
    },
    /// A list collection, as many as the count cell at `count` holds.
    Counted {
        count: Vec<PathStep>,
    },
    Keyed(Vec<KeyedChildAnswer>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyedChildAnswer {
    pub key: PathKey,
    pub arguments: Vec<Argument>,
    pub braces: Option<MemberTable>,
}

/// A decision, each name in it typed and relative to the solve's instance
/// (PRD 5.8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecisionAnswer {
    Decided {
        value: reify_ir::Value,
        notes: Vec<Note>,
        settled_by: SettledBy,
    },
    NotDecided(ReasonAnswer),
}

/// A reason, as [`Reason`] gives it, with typed names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReasonAnswer {
    NoValueFits {
        turned_down: Vec<TrialVerdictAnswer>,
        inner: Option<InnerReasonAnswer>,
    },
    NotUnique {
        shown: Box<[reify_ir::Value; 2]>,
    },
    NoneFound {
        stopped_by: StoppedBy,
        tie: Vec<Vec<PathStep>>,
        best: Option<Box<BestPointAnswer>>,
    },
    /// The guard, the class of its cause, and where that cause starts,
    /// each place typed below the solve's instance (below the owner's
    /// writer for a place outside it).
    PresenceUndetermined {
        guard: Vec<PathStep>,
        class: Class,
        cause: Vec<Vec<PathStep>>,
    },
    ObjectivesConflict {
        rank: usize,
        objectives: Vec<ObjectiveLine>,
    },
    /// The term at position `term` of `objective`, its text where it is
    /// its objective's whole expression, and where its cause starts, each
    /// place typed below the solve's instance (below the owner's writer for
    /// a place outside it).
    ObjectiveUndetermined {
        rank: usize,
        objective: ObjectiveLine,
        term: usize,
        text: Option<Arc<str>>,
        cause: Vec<Vec<PathStep>>,
    },
}

/// A constraint's verdict at a trial, as [`TrialVerdict`] gives it, each
/// place typed below the solve's instance (below the owner's writer for a
/// place outside it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrialVerdictAnswer {
    pub constraint: Vec<PathStep>,
    pub state: TrialStateAnswer,
}

/// What a verdict was at a trial, as [`TrialState`] gives it, with typed
/// places.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrialStateAnswer {
    Satisfied,
    Violated,
    Undetermined {
        class: Class,
        starts: Vec<Vec<PathStep>>,
    },
    Absent,
    PresenceUndetermined(Class),
    Failed {
        starts: Vec<Vec<PathStep>>,
    },
}

/// A best point, as [`BestPoint`] gives it: each unknown typed below the
/// solve's instance, with its value, and every verdict at its trial.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BestPointAnswer {
    pub values: Vec<(Vec<PathStep>, reify_ir::Value)>,
    pub verdicts: Vec<TrialVerdictAnswer>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InnerReasonAnswer {
    pub unknown: Vec<PathStep>,
    pub reason: Box<ReasonAnswer>,
}

/// The groups of a planning node, each by its unknowns' typed steps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanningAnswer {
    pub groups: Vec<GroupAnswer>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupAnswer {
    pub unknowns: Vec<Vec<PathStep>>,
}

/// Each unknown of a solve's group, by its typed steps, with its decision;
/// and each part of the group with its ranks (leaf ζ #11842).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolveAnswer {
    pub decisions: Vec<(Vec<PathStep>, DecisionAnswer)>,
    pub parts: Vec<PartRanksAnswer>,
}

/// A part's ranks, as [`PartRanks`] gives them, its unknowns typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartRanksAnswer {
    pub unknowns: Vec<Vec<PathStep>>,
    pub ranks: Vec<RankRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportAnswer {
    pub for_loop: Option<LoopReportAnswer>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopReportAnswer {
    pub solves: Vec<Vec<PathStep>>,
    /// Each closing read's source text; none where it was not recorded.
    pub closing_reads: Vec<Option<String>>,
    pub auto_at: Vec<Vec<PathStep>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnswerFailure {
    Cycle,
    /// A depth or children limit of the snapshot.
    Limit,
    /// What the node read failed.
    Blocked,
    /// This crate's own failure.
    Instance(InstanceFailure),
    /// A solve's own failure, which an unknown of its group shares.
    Solve(SolveFailure),
    /// Whether the node is there is undetermined: a guard it is under is
    /// undefined, of this class.
    PresenceUndetermined(Class),
    /// Two or more declarations of the node's name hold (rule E): their
    /// positions among the name's declarations, in table order.
    AmbiguousDeclaration {
        positions: Vec<u64>,
    },
    /// Any other failure of the core's, as text: a fault, not an outcome a
    /// corpus row expects.
    Fault(String),
}

/// The answer a value gives. A report node's is [`report_answer`]'s, since
/// showing it takes the program's argument texts.
pub(crate) fn of_value(value: &Erased) -> HostAnswer {
    let any: &dyn Any = value;
    if any.is::<PresentInstance>()
        || any.is::<Elements>()
        || any.is::<BlockElements>()
        || any.is::<BlockValues>()
        || any.is::<PortGroup>()
    {
        HostAnswer::Present
    } else if let Some(cell) = any.downcast_ref::<CellResult>() {
        HostAnswer::Value(cell.value.clone())
    } else if let Some(call) = any.downcast_ref::<CallAnswer>() {
        HostAnswer::Value(call.value().clone())
    } else if let Some(class) = any.downcast_ref::<ToleranceClass>() {
        HostAnswer::Value(class.value())
    } else if let Some(bodies) = any.downcast_ref::<Bodies>() {
        HostAnswer::Bodies(
            bodies
                .names()
                .iter()
                .map(|name| name.as_str().to_string())
                .collect(),
        )
    } else if let Some(list) = any.downcast_ref::<DisplayList>() {
        HostAnswer::DisplayList(list.items().iter().map(drawn_answer).collect())
    } else if let Some(set) = any.downcast_ref::<ExportSet>() {
        HostAnswer::ExportSet(
            set.entries()
                .iter()
                .map(|entry| match entry {
                    Exported::Shape(shape) => ExportedAnswer::Shape(shape.clone()),
                    Exported::Undefined(class) => ExportedAnswer::Undefined(*class),
                })
                .collect(),
        )
    } else if let Some(verdict) = any.downcast_ref::<Verdict>() {
        HostAnswer::Verdict(verdict_answer(verdict))
    } else if let Some(summary) = any.downcast_ref::<SummaryResult>() {
        HostAnswer::Summary(summary_answer(summary))
    } else if let Some(problem) = any.downcast_ref::<Problem>() {
        HostAnswer::Problem(problem_answer(problem))
    } else if let Some(decision) = any.downcast_ref::<Decision>() {
        HostAnswer::Decision(decision_answer(decision))
    } else if let Some(planning) = any.downcast_ref::<Planning>() {
        HostAnswer::Planning(PlanningAnswer {
            groups: planning
                .groups
                .iter()
                .map(|group| GroupAnswer {
                    unknowns: group.unknowns.iter().map(UnknownName::typed).collect(),
                })
                .collect(),
        })
    } else if let Some(result) = any.downcast_ref::<SolveResult>() {
        HostAnswer::Solve(SolveAnswer {
            decisions: result
                .decisions
                .iter()
                .map(|(unknown, decision)| (unknown.typed(), decision_answer(decision)))
                .collect(),
            parts: result.parts.iter().map(part_ranks_answer).collect(),
        })
    } else {
        HostAnswer::Internal(<Erased as Value>::type_name(value))
    }
}

/// The answer one item of a display list gives.
fn drawn_answer(drawn: &Drawn) -> DrawnAnswer {
    match drawn {
        Drawn::Body { name, hidden } => DrawnAnswer::Body {
            name: name.as_str().to_string(),
            hidden: *hidden,
        },
        Drawn::Sub { name, hidden, at } => DrawnAnswer::Sub {
            name: name.as_str().to_string(),
            hidden: *hidden,
            at: match at {
                Placement::Unplaced => PlacementAnswer::Unplaced,
                Placement::At(at) => PlacementAnswer::At(at.clone()),
                Placement::Undefined(class) => PlacementAnswer::Undefined(*class),
            },
        },
    }
}

/// The answer a measure gives: each comparison's difference in written
/// order, and the state its comparisons imply.
pub(crate) fn measure_answer(measured: &Measured) -> MeasureAnswer {
    match measured {
        Measured::None => MeasureAnswer::None,
        Measured::Of(tree) => MeasureAnswer::Measure {
            differences: tree
                .comparisons()
                .iter()
                .map(|comparison| comparison.difference())
                .collect(),
            implies: match tree.state() {
                KBool::True => ImpliedState::Satisfied,
                KBool::False => ImpliedState::Violated,
                KBool::Undef => ImpliedState::Undetermined,
            },
        },
    }
}

/// The answer a report gives: each closing read by its source text, which
/// `texts` holds for an argument by the input key of its unit, and a read
/// of the writer by its path. A read whose source is not named, or whose
/// argument has no text in `texts`, is shown as having none. Each text is
/// shown once, where it is first: two arguments written alike are two
/// sources, which the report names apart.
pub(crate) fn report_answer(
    report: &SolveReport,
    texts: &BTreeMap<InputKey, Arc<str>>,
) -> ReportAnswer {
    let shown = |source: &ReadSource| match source {
        ReadSource::Argument(unit) => texts.get(unit).map(|text| text.to_string()),
        ReadSource::Writer(read) => Some(read.text()),
    };
    ReportAnswer {
        for_loop: report.for_loop.as_ref().map(|report| {
            let mut closing_reads = Vec::new();
            for source in &report.closing_reads {
                let text = source.as_ref().and_then(shown);
                if !closing_reads.contains(&text) {
                    closing_reads.push(text);
                }
            }
            LoopReportAnswer {
                solves: report.solves.clone(),
                closing_reads,
                auto_at: report.auto_at.clone(),
            }
        }),
    }
}

/// The answer a part's ranks give.
fn part_ranks_answer(part: &PartRanks) -> PartRanksAnswer {
    PartRanksAnswer {
        unknowns: part.unknowns.iter().map(UnknownName::typed).collect(),
        ranks: part.ranks.clone(),
    }
}

fn decision_answer(decision: &Decision) -> DecisionAnswer {
    match decision {
        Decision::Decided(decided) => DecisionAnswer::Decided {
            value: decided.value().clone(),
            notes: decided.notes().to_vec(),
            settled_by: decided.settled_by().clone(),
        },
        Decision::NotDecided(reason) => DecisionAnswer::NotDecided(reason_answer(reason)),
    }
}

fn reason_answer(reason: &Reason) -> ReasonAnswer {
    match reason {
        Reason::NoValueFits { turned_down, inner } => ReasonAnswer::NoValueFits {
            turned_down: turned_down.iter().map(trial_verdict_answer).collect(),
            inner: inner.as_ref().map(|inner| InnerReasonAnswer {
                unknown: inner.unknown.typed(),
                reason: Box::new(reason_answer(&inner.reason)),
            }),
        },
        Reason::NotUnique { shown } => ReasonAnswer::NotUnique {
            shown: shown.clone(),
        },
        Reason::NoneFound {
            stopped_by,
            tie,
            best,
        } => ReasonAnswer::NoneFound {
            stopped_by: stopped_by.clone(),
            tie: typed_names(tie),
            best: best
                .as_deref()
                .map(|best| Box::new(best_point_answer(best))),
        },
        Reason::PresenceUndetermined {
            guard,
            class,
            cause,
        } => ReasonAnswer::PresenceUndetermined {
            guard: guard.typed(),
            class: *class,
            cause: typed_places(cause),
        },
        Reason::ObjectivesConflict { rank, objectives } => ReasonAnswer::ObjectivesConflict {
            rank: *rank,
            objectives: objectives.clone(),
        },
        Reason::ObjectiveUndetermined {
            rank,
            objective,
            term,
            text,
            cause,
        } => ReasonAnswer::ObjectiveUndetermined {
            rank: *rank,
            objective: objective.clone(),
            term: *term,
            text: text.clone(),
            cause: typed_places(cause),
        },
    }
}

fn typed_names(names: &[ConstraintName]) -> Vec<Vec<PathStep>> {
    names.iter().map(ConstraintName::typed).collect()
}

fn typed_places(places: &[PlaceName]) -> Vec<Vec<PathStep>> {
    places.iter().map(PlaceName::typed).collect()
}

fn trial_verdict_answer(verdict: &TrialVerdict) -> TrialVerdictAnswer {
    TrialVerdictAnswer {
        constraint: verdict.constraint.typed(),
        state: match &verdict.state {
            TrialState::Satisfied => TrialStateAnswer::Satisfied,
            TrialState::Violated => TrialStateAnswer::Violated,
            TrialState::Undetermined { class, starts } => TrialStateAnswer::Undetermined {
                class: *class,
                starts: typed_places(starts),
            },
            TrialState::Absent => TrialStateAnswer::Absent,
            TrialState::PresenceUndetermined(class) => {
                TrialStateAnswer::PresenceUndetermined(*class)
            }
            TrialState::Failed { starts } => TrialStateAnswer::Failed {
                starts: typed_places(starts),
            },
        },
    }
}

fn best_point_answer(best: &BestPoint) -> BestPointAnswer {
    BestPointAnswer {
        values: best
            .values
            .iter()
            .map(|(unknown, value)| (unknown.typed(), value.clone()))
            .collect(),
        verdicts: best.verdicts.iter().map(trial_verdict_answer).collect(),
    }
}

fn verdict_answer(verdict: &Verdict) -> VerdictAnswer {
    match &verdict.state {
        VerdictState::Satisfied => VerdictAnswer::Satisfied,
        VerdictState::Violated => VerdictAnswer::Violated,
        VerdictState::Undetermined(undefined) => VerdictAnswer::Undetermined(undefined.class()),
    }
}

fn summary_answer(summary: &SummaryResult) -> SummaryAnswer {
    let groups = [
        &summary.constraints,
        &summary.purposes,
        &summary.arguments,
        &summary.members,
    ];
    SummaryAnswer {
        constraints: group_counts(&summary.constraints),
        purposes: group_counts(&summary.purposes),
        arguments: group_counts(&summary.arguments),
        members: group_counts(&summary.members),
        undecided: summary
            .undecided
            .iter()
            .map(|undecided| UndecidedAnswer {
                at: constraint_name::typed(undecided.at.steps()),
                reason: reason_answer(&undecided.reason),
                class: undecided.reason.class(),
            })
            .collect(),
        failed: groups
            .iter()
            .flat_map(|group| &group.failed)
            .map(|below| constraint_name::typed(below.steps()))
            .collect(),
    }
}

fn group_counts(group: &Group) -> GroupCounts {
    let count = |n: usize| u32::try_from(n).expect("a summary counts fewer than u32::MAX entries");
    let of_class = |class| {
        count(
            group
                .undetermined
                .iter()
                .filter(|(_, of)| *of == class)
                .count(),
        )
    };
    GroupCounts {
        violated: count(group.violated.len()),
        undetermined_partial: of_class(Class::Partial),
        undetermined_other: of_class(Class::Other),
        failed: count(group.failed.len()),
    }
}

fn problem_answer(problem: &Problem) -> ProblemAnswer {
    ProblemAnswer {
        unknowns: problem.unknowns.iter().map(unknown_answer).collect(),
        constraints: problem
            .constraints
            .iter()
            .map(|constraint| ConstraintAnswer {
                at: step_map::typed(&constraint.at),
                guards: typed_guards(&constraint.guards),
            })
            .collect(),
        objectives: problem
            .objectives
            .iter()
            .map(|objective| ObjectiveAnswer {
                sense: objective.sense,
                guards: typed_guards(&objective.guards),
            })
            .collect(),
        outside: outside_answer(&problem.outside),
        children: problem.children.iter().map(child_answer).collect(),
        relation: problem.relation.clone(),
    }
}

fn unknown_answer(unknown: &ProblemUnknown) -> UnknownAnswer {
    UnknownAnswer {
        at: match &unknown.at {
            UnknownAt::Member(step) => step_map::typed(step),
            UnknownAt::Argument(site) => vec![PathStep::Auto(site.clone())],
        },
        guards: typed_guards(&unknown.guards),
        given_under: unknown.given_under.as_ref().map(typed_guard),
        placement: unknown.placement.clone(),
    }
}

fn outside_answer(outside: &OutsideReads) -> OutsideReadsAnswer {
    OutsideReadsAnswer {
        arguments: outside.arguments.clone(),
        writer: outside.writer.clone(),
    }
}

fn child_answer(child: &ProblemChild) -> ChildAnswer {
    ChildAnswer {
        at: step_map::typed(&child.at),
        definition: child.definition.clone(),
        guards: typed_guards(&child.guards),
        instances: match &child.instances {
            ChildInstances::One { arguments, braces } => ChildInstancesAnswer::One {
                arguments: arguments.clone(),
                braces: braces.clone(),
            },
            ChildInstances::Counted { count } => ChildInstancesAnswer::Counted {
                count: step_map::typed(count),
            },
            ChildInstances::Keyed(entries) => ChildInstancesAnswer::Keyed(
                entries
                    .iter()
                    .map(|entry| KeyedChildAnswer {
                        key: entry.key.clone(),
                        arguments: entry.arguments.clone(),
                        braces: entry.braces.clone(),
                    })
                    .collect(),
            ),
        },
    }
}

fn typed_guards(guards: &[GuardAt]) -> Vec<Vec<PathStep>> {
    guards.iter().map(typed_guard).collect()
}

fn typed_guard(guard: &GuardAt) -> Vec<PathStep> {
    guard.steps.iter().flat_map(step_map::typed).collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use reify_core::{PathName, PathStep};
    use reify_eval_core::{Erased, InputKey};
    use reify_eval_source::{Sense, WriterRead};
    use reify_ir::Value;

    use super::{
        BestPointAnswer, DecisionAnswer, GroupAnswer, HostAnswer, InnerReasonAnswer,
        LoopReportAnswer, PartRanksAnswer, PlanningAnswer, ReasonAnswer, ReportAnswer, SolveAnswer,
        TrialStateAnswer, TrialVerdictAnswer, of_value, report_answer,
    };
    use crate::cause::Class;
    use crate::constraint_name::{ConstraintName, GuardName, Located, PlaceName, UnknownName};
    use crate::decision::{Decided, Decision, Note, SettledBy, Stretch};
    use crate::objective_line::{ObjectiveLine, Writer};
    use crate::rank_record::{PartRanks, RankDid, RankRecord};
    use crate::solve_reason::{Edge, InnerReason, Reason, Side, StoppedBy};
    use crate::solve_results::{Group, LoopReport, Planning, ReadSource, SolveReport, SolveResult};
    use crate::step_map;
    use crate::trial_verdict::{BestPoint, TrialState, TrialVerdict};

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("a test name is a name")
    }

    /// The unknown at the members `names` below the owner.
    fn unknown(names: &[&str]) -> UnknownName {
        UnknownName::below_owner(names.iter().map(|n| step_map::member(&name(n))).collect())
    }

    fn typed(names: &[&str]) -> Vec<PathStep> {
        names.iter().map(|n| PathStep::Member(name(n))).collect()
    }

    /// The line `line` of sense `sense`, written by the instance at the
    /// members `writer` below the owner.
    fn line(writer: &[&str], line: &str, sense: Sense) -> ObjectiveLine {
        ObjectiveLine {
            writer: Writer::Below(typed(writer)),
            line: Arc::from(line),
            sense,
            in_braces_of: None,
        }
    }

    #[test]
    fn a_decision_is_answered_with_its_word_its_value_and_what_it_carries() {
        let by_rank = SettledBy::Objective {
            rank: 1,
            lines: vec![line(&[], "maximize y", Sense::Maximize)],
        };
        let decided = Decision::Decided(Decided::new(
            Value::Int(3),
            vec![Note::StrictBound],
            by_rank.clone(),
        ));
        assert_eq!(
            of_value(&decided as &Erased),
            HostAnswer::Decision(DecisionAnswer::Decided {
                value: Value::Int(3),
                notes: vec![Note::StrictBound],
                settled_by: by_rank,
            })
        );
        let by_default = SettledBy::Default {
            stretch: Box::new(Stretch {
                low: Value::length(0.003),
                high: Value::length(0.012),
            }),
        };
        assert_eq!(
            of_value(&Decision::decided(Value::length(0.0075), by_default.clone()) as &Erased),
            HostAnswer::Decision(DecisionAnswer::Decided {
                value: Value::length(0.0075),
                notes: Vec::new(),
                settled_by: by_default,
            })
        );
        let not_decided = Decision::NotDecided(Reason::NoValueFits {
            turned_down: vec![TrialVerdict {
                constraint: ConstraintName::below_owner(vec![
                    step_map::member(&name("a")),
                    step_map::constraint(1),
                ]),
                state: TrialState::Violated,
            }],
            inner: Some(InnerReason {
                unknown: unknown(&["a", "x"]),
                reason: Box::new(Reason::NoneFound {
                    stopped_by: StoppedBy::NoCandidates,
                    tie: vec![ConstraintName::below_owner(vec![step_map::constraint(0)])],
                    best: None,
                }),
            }),
        });
        assert_eq!(
            of_value(&not_decided as &Erased),
            HostAnswer::Decision(DecisionAnswer::NotDecided(ReasonAnswer::NoValueFits {
                turned_down: vec![TrialVerdictAnswer {
                    constraint: vec![PathStep::Member(name("a")), PathStep::Constraint(1)],
                    state: TrialStateAnswer::Violated,
                }],
                inner: Some(InnerReasonAnswer {
                    unknown: typed(&["a", "x"]),
                    reason: Box::new(ReasonAnswer::NoneFound {
                        stopped_by: StoppedBy::NoCandidates,
                        tie: vec![vec![PathStep::Constraint(0)]],
                        best: None,
                    }),
                }),
            }))
        );
    }

    /// The two reasons a written objective gives (leaf ζ #11842) are
    /// answered with the lines they name, and a cause's places typed.
    #[test]
    fn the_two_reasons_an_objective_gives_are_answered_with_typed_names() {
        let len = line(&["a"], "minimize len", Sense::Minimize);
        let h = line(&["p"], "maximize h", Sense::Maximize);
        let conflict = Decision::NotDecided(Reason::ObjectivesConflict {
            rank: 0,
            objectives: vec![len.clone(), h.clone()],
        });
        assert_eq!(
            of_value(&conflict as &Erased),
            HostAnswer::Decision(DecisionAnswer::NotDecided(
                ReasonAnswer::ObjectivesConflict {
                    rank: 0,
                    objectives: vec![len, h],
                }
            ))
        );
        let load = line(&[], "minimize t * load", Sense::Minimize);
        let undetermined = Decision::NotDecided(Reason::ObjectiveUndetermined {
            rank: 1,
            objective: load.clone(),
            term: 0,
            text: Some(Arc::from("t * load")),
            cause: vec![PlaceName::new(
                vec![
                    step_map::member(&name("w")),
                    step_map::member(&name("load")),
                ],
                Located::Below,
            )],
        });
        assert_eq!(
            of_value(&undetermined as &Erased),
            HostAnswer::Decision(DecisionAnswer::NotDecided(
                ReasonAnswer::ObjectiveUndetermined {
                    rank: 1,
                    objective: load,
                    term: 0,
                    text: Some(Arc::from("t * load")),
                    cause: vec![typed(&["w", "load"])],
                }
            ))
        );
    }

    /// Scenario H1 (PRD 10), at the mapping: each reason a decision names
    /// is answered with everything it carries, every place typed below the
    /// solve's instance, so a decision asked by path says on its own why
    /// (leaf η #11843): a verdict at a trial in each of its states, with
    /// where an undetermined or failed one starts; "none found"'s best
    /// point, its values and its verdicts; and "presence undetermined"'s
    /// guard, its class and where its cause starts.
    #[test]
    fn every_reason_is_answered_with_everything_it_carries_typed_below_the_solve_s_instance() {
        let constraint = |names: &[&str], k: u64| {
            ConstraintName::below_owner(
                names
                    .iter()
                    .map(|n| step_map::member(&name(n)))
                    .chain([step_map::constraint(k)])
                    .collect(),
            )
        };
        let typed_constraint = |names: &[&str], k: u64| {
            typed(names)
                .into_iter()
                .chain([PathStep::Constraint(k)])
                .collect::<Vec<_>>()
        };
        let load = PlaceName::new(vec![step_map::member(&name("load"))], Located::Below);
        let outside = PlaceName::new(vec![step_map::member(&name("k"))], Located::Outside);
        let verdicts = vec![
            TrialVerdict {
                constraint: constraint(&[], 0),
                state: TrialState::Satisfied,
            },
            TrialVerdict {
                constraint: constraint(&["a"], 1),
                state: TrialState::Undetermined {
                    class: Class::Partial,
                    starts: vec![load.clone()],
                },
            },
            TrialVerdict {
                constraint: constraint(&[], 2),
                state: TrialState::Failed {
                    starts: vec![outside],
                },
            },
            TrialVerdict {
                constraint: constraint(&["b"], 0),
                state: TrialState::Absent,
            },
            TrialVerdict {
                constraint: constraint(&["c"], 0),
                state: TrialState::PresenceUndetermined(Class::Other),
            },
        ];
        let answered = vec![
            TrialVerdictAnswer {
                constraint: typed_constraint(&[], 0),
                state: TrialStateAnswer::Satisfied,
            },
            TrialVerdictAnswer {
                constraint: typed_constraint(&["a"], 1),
                state: TrialStateAnswer::Undetermined {
                    class: Class::Partial,
                    starts: vec![typed(&["load"])],
                },
            },
            TrialVerdictAnswer {
                constraint: typed_constraint(&[], 2),
                state: TrialStateAnswer::Failed {
                    starts: vec![typed(&["k"])],
                },
            },
            TrialVerdictAnswer {
                constraint: typed_constraint(&["b"], 0),
                state: TrialStateAnswer::Absent,
            },
            TrialVerdictAnswer {
                constraint: typed_constraint(&["c"], 0),
                state: TrialStateAnswer::PresenceUndetermined(Class::Other),
            },
        ];
        let no_value_fits = Decision::NotDecided(Reason::NoValueFits {
            turned_down: verdicts.clone(),
            inner: None,
        });
        assert_eq!(
            of_value(&no_value_fits as &Erased),
            HostAnswer::Decision(DecisionAnswer::NotDecided(ReasonAnswer::NoValueFits {
                turned_down: answered.clone(),
                inner: None,
            }))
        );

        let none_found = Decision::NotDecided(Reason::NoneFound {
            stopped_by: StoppedBy::RangeEdge {
                edge: Edge::Upper,
                missing_bound: Side::Above,
            },
            tie: Vec::new(),
            best: Some(Box::new(BestPoint {
                values: vec![
                    (unknown(&["t"]), Value::length(10.0)),
                    (unknown(&["a", "n"]), Value::Int(2)),
                ],
                verdicts,
            })),
        });
        assert_eq!(
            of_value(&none_found as &Erased),
            HostAnswer::Decision(DecisionAnswer::NotDecided(ReasonAnswer::NoneFound {
                stopped_by: StoppedBy::RangeEdge {
                    edge: Edge::Upper,
                    missing_bound: Side::Above,
                },
                tie: Vec::new(),
                best: Some(Box::new(BestPointAnswer {
                    values: vec![
                        (typed(&["t"]), Value::length(10.0)),
                        (typed(&["a", "n"]), Value::Int(2)),
                    ],
                    verdicts: answered,
                })),
            }))
        );

        let presence = Decision::NotDecided(Reason::PresenceUndetermined {
            guard: GuardName::below_owner(vec![step_map::member(&name("b")), step_map::guard(0)]),
            class: Class::Partial,
            cause: vec![load],
        });
        assert_eq!(
            of_value(&presence as &Erased),
            HostAnswer::Decision(DecisionAnswer::NotDecided(
                ReasonAnswer::PresenceUndetermined {
                    guard: vec![PathStep::Member(name("b")), PathStep::Guard(0)],
                    class: Class::Partial,
                    cause: vec![typed(&["load"])],
                }
            ))
        );
    }

    #[test]
    fn a_planning_result_is_answered_with_its_groups_unknowns() {
        let planning = Planning {
            groups: vec![
                Group {
                    unknowns: vec![unknown(&["x"]), unknown(&["y"])],
                },
                Group {
                    unknowns: vec![unknown(&["a", "z"])],
                },
            ],
        };
        assert_eq!(
            of_value(&planning as &Erased),
            HostAnswer::Planning(PlanningAnswer {
                groups: vec![
                    GroupAnswer {
                        unknowns: vec![typed(&["x"]), typed(&["y"])],
                    },
                    GroupAnswer {
                        unknowns: vec![typed(&["a", "z"])],
                    },
                ],
            })
        );
    }

    /// A solve's result is answered with each unknown's decision and each
    /// part's ranks (leaf ζ #11842), the part's unknowns typed.
    #[test]
    fn a_solve_s_result_is_answered_with_each_unknown_s_decision_and_each_part_s_ranks() {
        let ranks = vec![RankRecord {
            terms: vec![line(&[], "minimize x", Sense::Minimize)],
            did: RankDid::Narrowed,
        }];
        let result = SolveResult {
            decisions: vec![
                (
                    unknown(&["x"]),
                    Decision::decided(
                        Value::Int(2),
                        SettledBy::Objective {
                            rank: 0,
                            lines: ranks[0].terms.clone(),
                        },
                    ),
                ),
                (
                    unknown(&["y"]),
                    Decision::NotDecided(Reason::NotUnique {
                        shown: Box::new([Value::Int(1), Value::Int(2)]),
                    }),
                ),
            ],
            parts: vec![
                PartRanks {
                    unknowns: vec![unknown(&["x"])],
                    ranks: ranks.clone(),
                },
                PartRanks {
                    unknowns: vec![unknown(&["y"])],
                    ranks: Vec::new(),
                },
            ],
        };
        assert_eq!(
            of_value(&result as &Erased),
            HostAnswer::Solve(SolveAnswer {
                decisions: vec![
                    (
                        typed(&["x"]),
                        DecisionAnswer::Decided {
                            value: Value::Int(2),
                            notes: Vec::new(),
                            settled_by: SettledBy::Objective {
                                rank: 0,
                                lines: ranks[0].terms.clone(),
                            },
                        },
                    ),
                    (
                        typed(&["y"]),
                        DecisionAnswer::NotDecided(ReasonAnswer::NotUnique {
                            shown: Box::new([Value::Int(1), Value::Int(2)]),
                        }),
                    ),
                ],
                parts: vec![
                    PartRanksAnswer {
                        unknowns: vec![typed(&["x"])],
                        ranks,
                    },
                    PartRanksAnswer {
                        unknowns: vec![typed(&["y"])],
                        ranks: Vec::new(),
                    },
                ],
            })
        );
    }

    /// The key of the unit called `unit` in a test.
    fn unit(unit: &str) -> InputKey {
        InputKey::named(unit)
    }

    /// The texts of two arguments written alike and of one written in a
    /// call.
    fn texts() -> BTreeMap<InputKey, Arc<str>> {
        [
            ("a.len", "len = self.b.k"),
            ("b.len", "len: self.a.k"),
            ("c.len", "len = self.b.k"),
        ]
        .map(|(key, text)| (unit(key), Arc::from(text)))
        .into()
    }

    /// The closing reads a report whose loop names `sources` is answered
    /// with, given [`texts`].
    fn shown(sources: Vec<Option<ReadSource>>) -> Vec<Option<String>> {
        let report = SolveReport {
            for_loop: Some(LoopReport {
                solves: Vec::new(),
                closing_reads: sources,
                auto_at: Vec::new(),
            }),
        };
        report_answer(&report, &texts())
            .for_loop
            .expect("the report names a loop")
            .closing_reads
    }

    fn argument(key: &str) -> Option<ReadSource> {
        Some(ReadSource::Argument(unit(key)))
    }

    #[test]
    fn a_report_is_answered_with_its_loop_and_each_read_s_text() {
        let report = SolveReport {
            for_loop: Some(LoopReport {
                solves: vec![typed(&["a"]), typed(&["b"])],
                closing_reads: vec![
                    argument("a.len"),
                    argument("b.len"),
                    Some(ReadSource::Writer(WriterRead::own(name("span")))),
                ],
                auto_at: vec![typed(&["a", "k"]), typed(&["b", "k"])],
            }),
        };
        assert_eq!(
            report_answer(&report, &texts()),
            ReportAnswer {
                for_loop: Some(LoopReportAnswer {
                    solves: vec![typed(&["a"]), typed(&["b"])],
                    closing_reads: vec![
                        Some("len = self.b.k".to_string()),
                        Some("len: self.a.k".to_string()),
                        Some("span".to_string()),
                    ],
                    auto_at: vec![typed(&["a", "k"]), typed(&["b", "k"])],
                }),
            }
        );
        assert_eq!(
            report_answer(&SolveReport { for_loop: None }, &texts()),
            ReportAnswer { for_loop: None }
        );
    }

    /// Two arguments written alike are two units, which the stored report
    /// names apart; their one text is shown once, where the first is.
    #[test]
    fn a_text_two_reads_share_is_shown_once() {
        assert_eq!(
            shown(vec![
                argument("a.len"),
                argument("b.len"),
                argument("c.len")
            ]),
            [
                Some("len = self.b.k".to_string()),
                Some("len: self.a.k".to_string()),
            ]
        );
    }

    /// A read that names no source, and one whose unit has no recorded
    /// text, are shown as having none, never by a stand-in.
    #[test]
    fn a_read_with_no_text_is_shown_as_having_none() {
        assert_eq!(
            shown(vec![argument("a.len"), None]),
            [Some("len = self.b.k".to_string()), None]
        );
        assert_eq!(
            shown(vec![argument("nowhere"), argument("a.len")]),
            [None, Some("len = self.b.k".to_string())]
        );
    }
}
