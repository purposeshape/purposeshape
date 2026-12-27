//! What a report node reads of a loop its solve is on (PRD solve-on-the-core
//! 5.8, "The report for a loop"; leaf η #11843): the solve's side of the
//! ring, named below the instance that wrote the arguments through which
//! the loop closes. How an instance is laid out stays this crate's
//! (decision D2), so the report node of the solve crate asks
//! [`loop_side`] and builds its report from the facts alone.
//!
//! The report node reads its solve plainly, so it is off the ring, and each
//! read here is too: none of them can answer "cycle" for the reader itself.
//! A read here answers the core's cycle only where what it reads is on a
//! ring, which is how the reads that close the loop are told apart from
//! those that only read another ring (they answer blocked) or none.
//!
//! 1. Each input the group is given (`OwnProblem::inputs_given_to`), but
//!    the cells of the problem's own unknowns, is read again, one per
//!    request, and kept where it answers the cycle: an argument's cell at
//!    the instance, a handed path's at the parameter it ends at below the
//!    instance, a writer's name at the writer.
//! 2. The writer's problem is read. Where there is none (a root, an
//!    instance made or opened), the side has no place of its own and no
//!    reads.
//! 3. The solve's own instance below the writer is the one child of the
//!    writer's problem whose declarer wrote what the instance's own problem
//!    says it was written (`Problem::written`): the core gives a body no
//!    path, and two subs of one definition differ by what is written for
//!    them alone.
//! 4. From the writer's relation (`ProblemRelation::arguments`): the
//!    outgoing reads, each argument or writer's name written for the own
//!    instance whose input is kept by 1; the incoming reads, each that reads
//!    an unknown of the group, kept where its own cell, read at the writer,
//!    answers the cycle; both in the relation's order. A read is named by
//!    its source text (`reify_eval_source::Argument::text`), a writer's
//!    name by the name. An argument whose source text was not recorded is
//!    named by none, so the report says it has no text rather than naming
//!    a stand-in.

use reify_core::PathStep;
use reify_eval_core::{Cx, Ref, Step};

use crate::affect::{ArgumentRead, ArgumentRelation, Input};
use crate::before_trial::{OwnProblem, ReadFailed, WRITER, below_instance, handed_steps};
use crate::constraint_name::UnknownName;
use crate::core_seam::{self, Read};
use crate::problem::{Problem, ProblemUnknown};
use crate::step_map;

/// A solve's side of a loop, every place below the writer, typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopSide {
    /// The solve's own instance below the writer; none where there is no
    /// writer's problem, or no child of it holds the instance.
    pub own: Option<Vec<PathStep>>,
    /// Each read that closes the loop at this solve, outgoing or incoming,
    /// in the writer's relation's order, so that the two solves of a ring of
    /// two give the same reads in the same order.
    pub reads: Vec<ClosingRead>,
    /// The group's own unknowns, in its order; empty where `own` is none.
    pub unknowns: Vec<Vec<PathStep>>,
}

/// One read that closes a loop: what the writer wrote for one instance
/// that reads unknowns of others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosingRead {
    /// Its source text: an argument as written, or a writer's name; none
    /// for an argument whose source text was not recorded.
    pub text: Option<String>,
    /// The instance it is written for.
    pub of: Vec<PathStep>,
    /// Each instance whose unknowns it reads, the writer's own (`[]`)
    /// included.
    pub leads_to: Vec<Vec<PathStep>>,
    /// Each unknown it reads.
    pub unknowns: Vec<Vec<PathStep>>,
}

/// Whether what one ref, read alone in its request, answered is the core's
/// cycle, a ring of waits, whatever the type of a value there. The report
/// node's own seam reads it: no helper of this crate's seam tells the cycle
/// apart from any other failure.
// G-allow: the report node of reify-eval-solve probes through its own core seam
pub trait CycleProbe: Sync {
    /// Whether what `at`, read alone in its request, answered is the
    /// core's cycle.
    fn cycles_at(&self, cx: &Cx, at: &Ref) -> impl Future<Output = bool> + Send;
}

/// The side of the loop the solve of the group of `unknowns` of `problem`
/// is on, read by a report node whose solve answered "cycle". A read that
/// failed is a [`ReadFailed`], which the caller answers. `probe` tells the
/// core's cycle apart from every other answer, read by the caller's own
/// seam ([`CycleProbe`]).
// G-allow: the report node of reify-eval-solve builds the report for a loop from it
pub async fn loop_side(
    cx: &Cx,
    problem: &OwnProblem,
    unknowns: &[UnknownName],
    probe: &impl CycleProbe,
) -> Result<LoopSide, ReadFailed> {
    let cycling = cycling_inputs(cx, problem, unknowns, probe).await;
    let none = LoopSide {
        own: None,
        reads: Vec::new(),
        unknowns: Vec::new(),
    };
    let at = Ref::binding(WRITER).step(step_map::problem());
    let writer = match core_seam::read_each::<Problem>(cx, std::slice::from_ref(&at))
        .await
        .pop()
        .expect("one read gives one answer")
    {
        Read::Value(writer) => writer,
        Read::Absent => return Ok(none),
        Read::PresenceUndetermined(_) | Read::Failed => return Err(ReadFailed::untyped(at)),
    };
    let Some(own) = problem
        .as_problem()
        .written
        .and_then(|written| writer.child_written(written))
    else {
        return Ok(none);
    };
    let group: Vec<Vec<PathStep>> = unknowns
        .iter()
        .map(|unknown| below(&own, unknown.typed()))
        .collect();
    let mut reads = Vec::new();
    for relation in &writer.relation.arguments {
        let outgoing = written_for(&relation.read) == own.as_slice()
            && cycling.contains(&input_of(&relation.read));
        if outgoing
            || (reads_any(relation, &group)
                && probe.cycles_at(cx, &cell_at_writer(&relation.read)).await)
        {
            reads.push(closing_read(&writer, relation));
        }
    }
    Ok(LoopSide {
        own: Some(own),
        reads,
        unknowns: group,
    })
}

/// Each input given to the group of `unknowns` whose read answers the
/// cycle, read one per request: an argument's cell at the instance, but
/// that of an unknown of the problem, whose cell reads the solve itself; a
/// path handed into the instance at the parameter it ends at below it,
/// which reads the instance's handed line; a writer's name at the writer.
async fn cycling_inputs(
    cx: &Cx,
    problem: &OwnProblem,
    unknowns: &[UnknownName],
    probe: &impl CycleProbe,
) -> Vec<Input> {
    let own: Vec<Step> = problem
        .as_problem()
        .unknowns
        .iter()
        .map(ProblemUnknown::step)
        .collect();
    let mut cycling = Vec::new();
    for input in problem.inputs_given_to(unknowns) {
        let at = match &input {
            Input::Parameter(name) => {
                let step = step_map::member(name);
                if own.contains(&step) {
                    continue;
                }
                below_instance([&step])
            }
            Input::Handed(path) => below_instance(&handed_steps(path)),
            Input::Writer(name) => Ref::binding(WRITER).step(step_map::member(name)),
        };
        if probe.cycles_at(cx, &at).await {
            cycling.push(input);
        }
    }
    cycling
}

/// The instance `read` is written for, below the writer.
fn written_for(read: &ArgumentRead) -> &[PathStep] {
    match read {
        ArgumentRead::Argument { steps, .. } | ArgumentRead::Writer { steps, .. } => steps,
    }
}

/// The input of the instance `read` is written for that it gives.
fn input_of(read: &ArgumentRead) -> Input {
    match read {
        ArgumentRead::Argument { parameter, .. } => Input::Parameter(parameter.clone()),
        ArgumentRead::Writer { name, .. } => Input::Writer(name.clone()),
    }
}

/// The cell `read` gives, at the writer: the argument's cell of the
/// instance it is written for, or the writer's name.
fn cell_at_writer(read: &ArgumentRead) -> Ref {
    match read {
        ArgumentRead::Argument { steps, parameter } => step_map::core_steps(steps)
            .unwrap_or_else(|step| {
                panic!("the second output names an instance below by steps the instance declares: {step:?}")
            })
            .into_iter()
            .chain([step_map::member(parameter)])
            .fold(Ref::binding(WRITER), Ref::step),
        ArgumentRead::Writer { name, .. } => Ref::binding(WRITER).step(step_map::member(name)),
    }
}

/// Whether `relation` reads one of `group`, each typed below the writer.
fn reads_any(relation: &ArgumentRelation, group: &[Vec<PathStep>]) -> bool {
    read_unknowns(relation)
        .iter()
        .any(|unknown| group.contains(unknown))
}

/// Each unknown `relation` reads, typed below the writer: the writer's
/// own, then each below.
fn read_unknowns(relation: &ArgumentRelation) -> Vec<Vec<PathStep>> {
    relation
        .own
        .iter()
        .chain(relation.below.iter().flat_map(|below| &below.unknowns))
        .map(UnknownName::typed)
        .collect()
}

/// `relation` as a read that closes the loop, named by its source text.
fn closing_read(writer: &Problem, relation: &ArgumentRelation) -> ClosingRead {
    let leads_to = (!relation.own.is_empty())
        .then(Vec::new)
        .into_iter()
        .chain(
            relation
                .below
                .iter()
                .filter(|below| !below.unknowns.is_empty())
                .map(|below| below.steps.clone()),
        )
        .collect();
    ClosingRead {
        text: text_of(writer, &relation.read),
        of: written_for(&relation.read).to_vec(),
        leads_to,
        unknowns: read_unknowns(relation),
    }
}

/// The source text of `read`: the first argument written for its parameter
/// (the one the instance takes, decision D19 of
/// docs/prds/solve-on-the-core.md, specification 4.9), as written; a
/// writer's name, the name.
/// None for an argument whose source text was not recorded: its bare
/// parameter is not the read as written.
fn text_of(writer: &Problem, read: &ArgumentRead) -> Option<String> {
    match read {
        ArgumentRead::Argument { steps, parameter } => writer
            .arguments_written_for(steps)
            .and_then(|arguments| {
                arguments
                    .iter()
                    .find(|argument| argument.parameter == *parameter)
            })
            .and_then(|argument| argument.text.as_deref())
            .map(str::to_string),
        ArgumentRead::Writer { name, .. } => Some(name.as_str().to_string()),
    }
}

/// `steps` below the instance at `at`.
fn below(at: &[PathStep], steps: Vec<PathStep>) -> Vec<PathStep> {
    at.iter().cloned().chain(steps).collect()
}
