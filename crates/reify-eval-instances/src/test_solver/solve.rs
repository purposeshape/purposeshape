//! The test solver's solve (decision D8), the kind at an instance's
//! `/solves` where the table of member kinds names it. Its result is a
//! decision for each unknown it settles, each declared at the unknown's own
//! step below it, where the unknown's cell reads it.
//!
//! Its body does every read of its own before it opens a view (O9):
//! - it declares the candidates' node, bound to their snapshot input;
//! - it reads its instance's problem; a failure blocks it;
//! - it reads, in one batch, the cells of the arguments its declarer wrote
//!   that the constraints read, all but those of its own unknowns, and the
//!   names of the scope that wrote its braces that their constraints read,
//!   at its writer; a failure blocks it. So under a trial of its writer's
//!   solve, it takes in what that trial supposes of those names before it
//!   opens a view of its own, and nests inside that view (PRD 5.6);
//! - it reads each unknown's guards, outermost first, stopping at the first
//!   that does not hold, then the guard it is given under, where it is one.
//!
//! An unknown is the instance's own while its guards hold and the guard it
//! is given under, where it is one, does not. Where a guard is undefined,
//! no unknown it lists is decided; where one failed, it is blocked; with no
//! unknown of its own, it decides nothing. Otherwise it tries the
//! candidates of its unknowns' steps ([`trial`]): the first tuple taken
//! decides each unknown; with none taken, none is decided.

use reify_eval_core::{
    Binding, Cx, Declaration, Hash128, Input, Kind, KindId, Produced, Ref, Step,
};

use super::candidates::{self, CANDIDATES, TestCandidates};
use super::trial::{self, below_instance};
use crate::cause::Class;
use crate::content::content_of;
use crate::core_seam::{self, Fate};
use crate::decision::Decision;
use crate::declarations::{DECISION, WRITER};
use crate::guards::{self, GuardReading};
use crate::kind_ids;
use crate::problem::{GuardAt, Problem, ProblemUnknown, UnknownAt};
use crate::solve_reason::Reason;
use crate::step_map;

/// What a solve decided, for each unknown it settles, at the unknown's
/// step, in its problem's order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Decisions(Vec<(Step, Decision)>);

impl Decisions {
    /// `decided`, each decision at its unknown's step.
    #[cfg(test)]
    pub(crate) fn new(decided: Vec<(Step, Decision)>) -> Self {
        Self(decided)
    }

    /// The decision node at `step`, holding the decision made there as a
    /// constant; none where none was made.
    pub(crate) fn declares(&self, step: &Step) -> Option<Declaration> {
        let (_, decision) = self.0.iter().find(|(at, _)| at == step)?;
        Some(Declaration::new(kind_ids::TEST_DECISION).bind(
            DECISION,
            Binding::Constant(Input::of(decision.clone(), decision.content())),
        ))
    }

    /// The step of each decision, in order.
    pub(crate) fn steps(&self) -> impl Iterator<Item = Step> + '_ {
        self.0.iter().map(|(step, _)| step.clone())
    }

    pub(crate) fn size(&self) -> u64 {
        let bytes = std::mem::size_of_val(self) + std::mem::size_of_val(self.0.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

/// Why the test solver decided no value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum NotDecided {
    PresenceUndetermined,
    NoCandidateHeld,
}

impl NotDecided {
    /// The reason of the closed list the test solver gives (PRD 5.8).
    fn reason(self) -> Reason {
        match self {
            NotDecided::PresenceUndetermined => Reason::PresenceUndetermined {
                guard: Vec::new(),
                class: Class::Other,
            },
            NotDecided::NoCandidateHeld => Reason::NoValueFits {
                turned_down: Vec::new(),
                inner: None,
            },
        }
    }
}

pub(crate) struct TestSolveKind;

impl Kind for TestSolveKind {
    type Out = Decisions;
    const ID: KindId = kind_ids::TEST_SOLVE;
    const VERSION: u32 = 2;

    async fn run(cx: &Cx) -> Produced<Decisions> {
        match decided(cx).await {
            Ok(decisions) => core_seam::value(decisions),
            Err(answered) => answered,
        }
    }

    fn content(out: &Decisions) -> Option<Hash128> {
        let contents: Vec<(&Step, Hash128)> = out
            .0
            .iter()
            .map(|(step, decision)| (step, decision.content()))
            .collect();
        Some(content_of(&contents))
    }

    fn declares(out: &Decisions, step: &Step) -> Option<Declaration> {
        out.declares(step)
    }

    fn steps(out: &Decisions) -> impl Iterator<Item = Step> {
        out.steps()
    }

    fn size(out: &Decisions) -> u64 {
        out.size()
    }
}

/// Where an unknown stands for its instance's solve.
enum Presence {
    Own,
    NotOwn,
    Undetermined,
}

async fn decided(cx: &Cx) -> Result<Decisions, Produced<Decisions>> {
    let candidates = core_seam::child_value::<TestCandidates, _>(
        cx,
        step_map::test_candidates(),
        Declaration::new(kind_ids::TEST_CANDIDATES)
            .bind(CANDIDATES, Binding::Input(candidates::input_key())),
    )
    .await?;
    let problem =
        core_seam::need::<Problem, _>(cx, &below_instance([&step_map::problem()])).await?;
    outside_read(cx, &problem).await?;
    let mut own = Vec::new();
    let mut undetermined = false;
    for unknown in &problem.unknowns {
        match presence(cx, unknown).await? {
            Presence::Own => own.push(unknown_step(&unknown.at)),
            Presence::NotOwn => {}
            Presence::Undetermined => undetermined = true,
        }
    }
    if undetermined {
        let listed = problem
            .unknowns
            .iter()
            .map(|unknown| unknown_step(&unknown.at));
        return Ok(none_decided(listed, NotDecided::PresenceUndetermined));
    }
    if own.is_empty() {
        return Ok(Decisions(Vec::new()));
    }
    let tuples = candidates.map_or_else(Vec::new, |candidates| candidates.matching(&own));
    Ok(
        match trial::first_holding(cx, &problem, &own, tuples).await {
            Some(tuple) => Decisions(
                own.into_iter()
                    .zip(tuple.into_iter().map(Decision::decided))
                    .collect(),
            ),
            None => none_decided(own, NotDecided::NoCandidateHeld),
        },
    )
}

fn none_decided(unknowns: impl IntoIterator<Item = Step>, why: NotDecided) -> Decisions {
    let decision = Decision::NotDecided(why.reason());
    Decisions(
        unknowns
            .into_iter()
            .map(|step| (step, decision.clone()))
            .collect(),
    )
}

/// The unknown's step below its instance.
fn unknown_step(at: &UnknownAt) -> Step {
    match at {
        UnknownAt::Member(step) => step.clone(),
        UnknownAt::Argument(site) => step_map::auto(site),
    }
}

/// Reads what the problem's constraints read from outside its instance:
/// the cells of the arguments, but those of its own unknowns, whose cells
/// read this solve, and the names of its braces' writer, at the writer.
/// `Err` blocks the solve where one failed.
async fn outside_read(cx: &Cx, problem: &Problem) -> Result<(), Produced<Decisions>> {
    let unknowns: Vec<Step> = problem
        .unknowns
        .iter()
        .map(|unknown| unknown_step(&unknown.at))
        .collect();
    let arguments = problem
        .outside
        .arguments
        .iter()
        .map(step_map::member)
        .filter(|step| !unknowns.contains(step))
        .map(|step| below_instance([&step]));
    let writer = problem
        .outside
        .writer
        .iter()
        .map(|name| Ref::binding(WRITER).step(step_map::member(name)));
    let at: Vec<Ref> = arguments.chain(writer).collect();
    let fates = core_seam::failures_at(cx, &at).await;
    match at
        .into_iter()
        .zip(fates)
        .find(|(_, fate)| *fate == Fate::Failed)
    {
        Some((failed, _)) => Err(core_seam::blocked_by(failed)),
        None => Ok(()),
    }
}

async fn presence(cx: &Cx, unknown: &ProblemUnknown) -> Result<Presence, Produced<Decisions>> {
    for guard in &unknown.guards {
        match holds(cx, guard).await? {
            Some(true) => {}
            Some(false) => return Ok(Presence::NotOwn),
            None => return Ok(Presence::Undetermined),
        }
    }
    let Some(given_under) = &unknown.given_under else {
        return Ok(Presence::Own);
    };
    Ok(match holds(cx, given_under).await? {
        Some(true) => Presence::NotOwn,
        Some(false) => Presence::Own,
        None => Presence::Undetermined,
    })
}

/// Whether the guard cell at `guard` holds under its condition; none where
/// it is undefined. `Err` blocks the solve where it failed.
///
/// # Panics
///
/// If its last step is no guard cell's, which no problem lists; or as
/// [`guards::test_reading`] says.
async fn holds(cx: &Cx, guard: &GuardAt) -> Result<Option<bool>, Produced<Decisions>> {
    let at = below_instance(&guard.steps);
    match guards::test_reading(&at, &guard.test(), guards::read(cx, &at).await) {
        GuardReading::Holds => Ok(Some(true)),
        GuardReading::DoesNotHold => Ok(Some(false)),
        GuardReading::Undetermined(_) => Ok(None),
        GuardReading::Failed => Err(core_seam::blocked_by(at)),
    }
}
