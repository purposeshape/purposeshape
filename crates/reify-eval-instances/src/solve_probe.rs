//! Test-only kinds at `solves` that this crate's unit tests of the solve
//! seam use: each a solve built as a kind of the solve crate would be, so
//! the seam is exercised from a kind's side (PRD solve-on-the-core 5.1).
//!
//! The walk probe reads only through the public seam (`before_trial`,
//! `trial_walk`, `decision`) and this crate's `core_seam`, but for two
//! things a kind of the solve crate cannot do: it tells whether its problem
//! lists children, and it reads its own unknowns' cells through its trial,
//! which is what the tests of the trial's content compare.
//!
//! Its decision nodes are its own ([`ProbeDecisionKind`]), so the seam's
//! tests need no solver's kinds; they outlived the test solver, which leaf
//! ε₃ (#11841) deleted.
//!
//! The gap probe ([`GapProbeKind`], γ₂ #11837) reads only the same seam. It
//! opens one trial per own unknown and candidate, its candidates its own,
//! and walks the part made of that unknown
//! ([`trial_walk::walk_part`]) to the end, but for an unknown named
//! `stopped…`, whose walk it stops at the first verdict read.
//!
//! The term probe ([`TermProbeKind`], ε₁ #11838) reads only the same seam
//! too, but for its instance's cell `total`, read through its trial. It
//! opens two trials of all its own unknowns and walks the part made of
//! them, asked for measures and terms ([`trial_walk::Asks`]).
//!
//! The deciding probe ([`DecidingProbeKind`]) reads what a body reads before
//! its first trial and decides each own unknown by its name, walking
//! nothing, so a test can read what a decided unknown's readers answer in
//! an instance with subs. A sub's placement written `at auto` is one such
//! reader: on the solve crate's kinds its unknown answers "not built yet"
//! naming leaf φ (#11860), so no corpus runner scenario sees it decided.

use reify_core::PathStep;
use reify_eval_core::{
    Binding, Cx, Declaration, Hash128, Input, Kind, KindId, Produced, Ref, Step,
};
use reify_ir::Value;

use crate::before_trial::{self, OwnProblem, OwnUnknown, Presence, ReadFailed};
use crate::cell_result::CellResult;
use crate::constraint_name::{PlaceName, TermValue, UnknownName};
use crate::content::content_of;
use crate::core_seam::{self, Read};
use crate::decision::{Decision, SettledBy, Supposed};
use crate::solve_failure::{SolveFailure, UnbuiltSolve};
use crate::solve_reason::{Reason, StoppedBy};
use crate::solve_results::Planning;
use crate::step_map;
use crate::trial_verdict::TrialVerdict;
use crate::trial_walk::{
    self, Asks, Fate, InnerDecision, Measure, Reading, Seen, Structure, StructureSeen, TermSeen,
    Trial, VerdictSeen, Walked,
};

/// A solve whose kind of problem is not built yet: it reads nothing and
/// answers that failure, for the real search's kind.
pub(crate) struct NotBuiltSolveKind;

impl Kind for NotBuiltSolveKind {
    type Out = Planning;
    const ID: KindId = KindId("instances.test.not-built-solve");
    const VERSION: u32 = 1;

    async fn run(_cx: &Cx) -> Produced<Planning> {
        core_seam::solve_failed(
            Self::ID,
            &SolveFailure::NotBuiltYet {
                kind: UnbuiltSolve::RealSearch,
            },
        )
    }

    fn content(out: &Planning) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &Planning) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.groups.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

/// What the walk probe answers: each of its listed unknowns' presence, by
/// its name, and what it saw under its trials or what it decided.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ProbeAnswer {
    pub(crate) presences: Vec<(UnknownName, Presence)>,
    pub(crate) probed: Probed,
}

/// What the walk probe did with its own unknowns.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Probed {
    /// Its problem lists children: it walked them under its trials.
    Seen(ProbeSeen),
    /// It lists none: it decided each of its own unknowns by its name.
    Decided(ProbeDecisions),
}

/// What the probe decided, each decision at its unknown's step, where a
/// decision node ([`ProbeDecisionKind`]) holds it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ProbeDecisions(Vec<(Step, Decision)>);

impl ProbeDecisions {
    /// The decision node at `step`, holding the decision made there as a
    /// constant; none where none was made.
    fn declares(&self, step: &Step) -> Option<Declaration> {
        let (_, decision) = self.0.iter().find(|(at, _)| at == step)?;
        Some(Declaration::new(ProbeDecisionKind::ID).bind(
            DECISION,
            Binding::Constant(Input::of(decision.clone(), decision.content())),
        ))
    }

    /// The step of each decision, in order.
    fn steps(&self) -> impl Iterator<Item = Step> + '_ {
        self.0.iter().map(|(step, _)| step.clone())
    }
}

/// The binding of a probe's decision node to the decision it holds.
const DECISION: &str = "decision";

/// The probe's decision node: the decision its declaration holds, read
/// where the unknown's cell reads its decision.
pub(crate) struct ProbeDecisionKind;

impl Kind for ProbeDecisionKind {
    type Out = Decision;
    const ID: KindId = KindId("instances.test.probe-decision");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Decision> {
        match core_seam::need::<Decision, _>(cx, &Ref::binding(DECISION)).await {
            Ok(decision) => core_seam::passed_on(decision),
            Err(answered) => answered,
        }
    }

    fn content(out: &Decision) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &Decision) -> u64 {
        u64::try_from(std::mem::size_of_val(out)).unwrap_or(u64::MAX)
    }
}

/// What the walk probe saw under the trial supposing each of its own
/// unknowns as its name says ([`supposed`]).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ProbeSeen {
    /// The walk that reads on to the end.
    pub(crate) readings: Vec<Reading>,
    pub(crate) stopped: bool,
    /// The same walk, stopped at the first verdict read violated.
    pub(crate) to_first_violated: Vec<Reading>,
    pub(crate) stopped_at_violated: bool,
    /// The decisions of the unknowns of every instance the walk visited
    /// below the owner.
    pub(crate) inner: Vec<InnerDecision>,
    /// Each own unknown's cell, read through the trial.
    pub(crate) own_cells: Vec<(UnknownName, CellResult)>,
}

/// The value the probe decides, and supposes, for an unknown whose name
/// asks for no other.
pub(crate) const DECIDED: i64 = 2;

/// A solve that reads what a body reads before its first trial, then,
/// where its problem lists children, walks them under a trial supposing
/// its own unknowns, and otherwise decides each by its name.
pub(crate) struct WalkProbeKind;

impl Kind for WalkProbeKind {
    type Out = ProbeAnswer;
    const ID: KindId = KindId("instances.test.walk-probe");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<ProbeAnswer> {
        match probed(cx).await {
            Ok(answer) => core_seam::value(answer),
            Err(failed) => core_seam::blocked_by(failed.at().clone()),
        }
    }

    fn content(out: &ProbeAnswer) -> Option<Hash128> {
        Some(content_of(&format!("{out:?}")))
    }

    fn declares(out: &ProbeAnswer, step: &Step) -> Option<Declaration> {
        match &out.probed {
            Probed::Decided(decisions) => decisions.declares(step),
            Probed::Seen(_) => None,
        }
    }

    fn steps(out: &ProbeAnswer) -> impl Iterator<Item = Step> {
        let steps: Vec<Step> = match &out.probed {
            Probed::Decided(decisions) => decisions.steps().collect(),
            Probed::Seen(_) => Vec::new(),
        };
        steps.into_iter()
    }

    fn size(out: &ProbeAnswer) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.presences.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

async fn probed(cx: &Cx) -> Result<ProbeAnswer, ReadFailed> {
    let problem = before_trial::problem(cx).await?;
    before_trial::given(cx, &problem).await?;
    let mut presences = Vec::new();
    let mut own = Vec::new();
    for unknown in problem.unknowns() {
        let presence = before_trial::presence(cx, unknown).await;
        if presence == Presence::Own {
            own.push(unknown);
        }
        presences.push((unknown.name(), presence));
    }
    let probed = if problem.as_problem().children.is_empty() {
        Probed::Decided(ProbeDecisions(
            own.iter()
                .map(|unknown| (unknown.step(), decision_for(&member_name(unknown))))
                .collect(),
        ))
    } else {
        Probed::Seen(seen(cx, &problem, &own).await)
    };
    Ok(ProbeAnswer { presences, probed })
}

async fn seen(cx: &Cx, problem: &OwnProblem, own: &[OwnUnknown<'_>]) -> ProbeSeen {
    let (readings, stopped, inner, own_cells) = {
        let trial = Trial::supposing(cx, supposed(own));
        let walked = trial_walk::walk(&trial, problem, |_| false).await;
        let inner = trial_walk::inner_decisions(&trial, &walked).await;
        let mut own_cells = Vec::new();
        for unknown in own {
            let at = Ref::binding(before_trial::INSTANCE).step(unknown.step());
            if let (Read::Value(cell), _) = trial.read::<CellResult>(&at).await {
                own_cells.push((unknown.name(), (*cell).clone()));
            }
        }
        (
            walked.readings().to_vec(),
            walked.stopped(),
            inner,
            own_cells,
        )
    };
    let trial = Trial::supposing(cx, supposed(own));
    let to_first_violated = trial_walk::walk(
        &trial,
        problem,
        |reading| matches!(reading, Reading::Verdict(verdict) if verdict.seen == Seen::Violated),
    )
    .await;
    ProbeSeen {
        readings,
        stopped,
        to_first_violated: to_first_violated.readings().to_vec(),
        stopped_at_violated: to_first_violated.stopped(),
        inner,
        own_cells,
    }
}

/// What the trial supposes of each of `own`, by its name: nothing assigned
/// for one named `unassigned…`, otherwise its decision
/// ([`decision_for`]); one named `twice…` is supposed twice.
fn supposed<'p>(own: &[OwnUnknown<'p>]) -> Vec<(OwnUnknown<'p>, Supposed)> {
    let mut supposed = Vec::new();
    for unknown in own {
        let name = member_name(unknown);
        let content = if name.starts_with("unassigned") {
            Supposed::NotAssigned
        } else {
            Supposed::Decision(decision_for(&name))
        };
        if name.starts_with("twice") {
            supposed.push((*unknown, content.clone()));
        }
        supposed.push((*unknown, content));
    }
    supposed
}

/// The decision for an unknown named `name`: none found for one named
/// `none…`, no value fits for one named `unfit…`, otherwise [`DECIDED`].
pub(crate) fn decision_for(name: &str) -> Decision {
    if name.starts_with("none") {
        Decision::NotDecided(Reason::NoneFound {
            stopped_by: StoppedBy::NoCandidates,
            tie: Vec::new(),
            best: None,
        })
    } else if name.starts_with("unfit") {
        Decision::NotDecided(Reason::NoValueFits {
            turned_down: Vec::new(),
            inner: None,
        })
    } else {
        Decision::decided(Value::Int(DECIDED), SettledBy::Pinned)
    }
}

/// The member name of `unknown`; empty for one written as an argument.
fn member_name(unknown: &OwnUnknown<'_>) -> String {
    match unknown.name().typed().first() {
        Some(PathStep::Member(name)) => name.as_str().to_owned(),
        _ => String::new(),
    }
}

/// What the gap probe answers: each trial it walked, and the decisions it
/// made by name, which its decision nodes hold.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GapProbeAnswer {
    pub(crate) trials: Vec<GapTrial>,
    decisions: ProbeDecisions,
}

/// One trial of the gap probe: the unknown it supposed, typed below its
/// instance, and the candidate it supposed it to be decided at.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GapTrial {
    pub(crate) unknown: Vec<PathStep>,
    pub(crate) candidate: Value,
    /// Whether the walk's `stop_at` stopped it.
    pub(crate) stopped: bool,
    /// Each verdict the walk of that unknown's part read, in order.
    pub(crate) verdicts: Vec<GapVerdict>,
    /// Each structure read the walk of that unknown's part made that gave
    /// no value, in order.
    pub(crate) structures: Vec<GapStructure>,
    /// The decisions of the unknowns of the instances it visited.
    pub(crate) inner: Vec<InnerDecision>,
    /// The places its gaps reached that the relation does not list.
    pub(crate) unlisted: Vec<Vec<PathStep>>,
}

/// A verdict the gap probe's walk read: its constraint, typed below the
/// probe's instance, what it was, and, where undetermined, its gap's first
/// hop and starts, each with whether the part can affect it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GapVerdict {
    pub(crate) constraint: Vec<PathStep>,
    pub(crate) seen: Seen,
    pub(crate) first_hop: Vec<(Vec<PathStep>, bool)>,
    pub(crate) starts: Vec<(Vec<PathStep>, bool)>,
    /// Whether the walk read its measure, which it is never asked to.
    pub(crate) measured: bool,
    /// The verdict as a solve reports it at the trial (leaf η #11843).
    pub(crate) trial_verdict: TrialVerdict,
}

/// A structure read the gap probe's walk made that gave no value: where it
/// was made, typed below the probe's instance, what it read and what it
/// gave, and where that starts, each start with whether the part can affect
/// it: its gap's for undetermined presence, its failure's for a failed
/// read, none for an absent one.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GapStructure {
    pub(crate) at: Vec<PathStep>,
    pub(crate) read: Structure,
    pub(crate) fate: Fate,
    pub(crate) starts: Vec<(Vec<PathStep>, bool)>,
}

/// A solve that reads what a body reads before its first trial, then, for
/// each own unknown and each of its candidates ([`candidates`]), walks the
/// part made of that unknown under a trial supposing it decided there. An
/// unknown named `decided…` it decides by its name instead, opening no
/// trial, so a test can have an inner solve that nests none. The walk of
/// an unknown named `stopped…` stops at its first verdict read, so a test
/// can have a walk that never enters an instance the part reaches.
pub(crate) struct GapProbeKind;

impl Kind for GapProbeKind {
    type Out = GapProbeAnswer;
    const ID: KindId = KindId("instances.test.gap-probe");
    const VERSION: u32 = 3;

    async fn run(cx: &Cx) -> Produced<GapProbeAnswer> {
        match gap_probed(cx).await {
            Ok(Ok(answer)) => core_seam::value(answer),
            Ok(Err(own)) => core_seam::solve_failed(Self::ID, &own),
            Err(failed) => core_seam::blocked_by(failed.at().clone()),
        }
    }

    fn content(out: &GapProbeAnswer) -> Option<Hash128> {
        Some(content_of(&format!("{out:?}")))
    }

    fn declares(out: &GapProbeAnswer, step: &Step) -> Option<Declaration> {
        out.decisions.declares(step)
    }

    fn steps(out: &GapProbeAnswer) -> impl Iterator<Item = Step> {
        out.decisions.steps().collect::<Vec<_>>().into_iter()
    }

    fn size(out: &GapProbeAnswer) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.trials.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

/// The gap probe's answer; a solve's own failure, "not built yet", where
/// its instance has an unknown named `fails…`, so a test can have an inner
/// solve that fails as its own.
async fn gap_probed(cx: &Cx) -> Result<Result<GapProbeAnswer, SolveFailure>, ReadFailed> {
    let problem = before_trial::problem(cx).await?;
    if problem
        .unknowns()
        .any(|unknown| member_name(&unknown).starts_with("fails"))
    {
        return Ok(Err(SolveFailure::NotBuiltYet {
            kind: UnbuiltSolve::DiscreteSearch,
        }));
    }
    before_trial::given(cx, &problem).await?;
    let mut own = Vec::new();
    for unknown in problem.unknowns() {
        if before_trial::presence(cx, unknown).await == Presence::Own {
            own.push(unknown);
        }
    }
    let (decided, walked): (Vec<OwnUnknown<'_>>, Vec<OwnUnknown<'_>>) = own
        .into_iter()
        .partition(|unknown| member_name(unknown).starts_with("decided"));
    let mut trials = Vec::new();
    for unknown in walked {
        for candidate in candidates(&member_name(&unknown)) {
            trials.push(gap_trial(cx, &problem, unknown, candidate).await);
        }
    }
    Ok(Ok(GapProbeAnswer {
        trials,
        decisions: ProbeDecisions(
            decided
                .iter()
                .map(|unknown| (unknown.step(), decision_for(&member_name(unknown))))
                .collect(),
        ),
    }))
}

/// The candidates the gap probe tries for an unknown named `name`: those
/// the corpus entry `gap-cause-followed-through-let` lists for its `n`
/// (1 to 4) and its `t` (4 mm and 5 mm); 5 mm for any other.
fn candidates(name: &str) -> Vec<Value> {
    match name {
        "n" => (1..=4).map(Value::Int).collect(),
        "t" => vec![Value::length(0.004), Value::length(0.005)],
        _ => vec![Value::length(0.005)],
    }
}

/// The trial of the gap probe supposing `unknown` decided at `candidate`,
/// the part made of it walked to the end, or, for an unknown named
/// `stopped…`, to its first verdict read.
async fn gap_trial(
    cx: &Cx,
    problem: &OwnProblem,
    unknown: OwnUnknown<'_>,
    candidate: Value,
) -> GapTrial {
    let supposed = Supposed::Candidate(candidate.clone());
    let trial = Trial::supposing(cx, [(unknown, supposed)]);
    let stops = member_name(&unknown).starts_with("stopped");
    let walked = trial_walk::walk_part(&trial, problem, &[unknown], Asks::NOTHING, |reading| {
        stops && matches!(reading, Reading::Verdict(_))
    })
    .await;
    let inner = trial_walk::inner_decisions(&trial, &walked).await;
    GapTrial {
        unknown: unknown.name().typed(),
        candidate,
        stopped: walked.stopped(),
        verdicts: walked
            .readings()
            .iter()
            .filter_map(|reading| match reading {
                Reading::Verdict(verdict) => Some(gap_verdict(&walked, verdict)),
                Reading::Structure(_) => None,
            })
            .collect(),
        structures: walked
            .readings()
            .iter()
            .filter_map(|reading| match reading {
                Reading::Structure(read) if read.fate != Fate::Read => {
                    Some(gap_structure(&walked, read))
                }
                Reading::Structure(_) | Reading::Verdict(_) => None,
            })
            .collect(),
        inner,
        unlisted: walked.unlisted().iter().map(PlaceName::typed).collect(),
    }
}

/// `verdict` as the gap probe answers it, each place of its gap with
/// whether the part `walked` walked can affect it.
fn gap_verdict(walked: &Walked, verdict: &VerdictSeen) -> GapVerdict {
    let asked = |places: &[PlaceName]| asked(walked, places);
    let (first_hop, starts) = match (&verdict.gap, &verdict.seen) {
        (Some(gap), _) => (asked(gap.first_hop()), asked(gap.starts())),
        (None, Seen::Failed(failed)) => (Vec::new(), asked(failed.starts())),
        (None, _) => (Vec::new(), Vec::new()),
    };
    GapVerdict {
        constraint: verdict.constraint.typed(),
        seen: verdict.seen.clone(),
        first_hop,
        starts,
        measured: verdict.measure.is_some(),
        trial_verdict: TrialVerdict::of(verdict),
    }
}

/// `read`, a structure read that gave no value, as the gap probe answers
/// it, each start with whether the part `walked` walked can affect it.
fn gap_structure(walked: &Walked, read: &StructureSeen) -> GapStructure {
    let starts = match (&read.gap, &read.fate) {
        (Some(gap), _) => asked(walked, gap.starts()),
        (None, Fate::Failed(failed)) => asked(walked, failed.starts()),
        (None, _) => Vec::new(),
    };
    GapStructure {
        at: read.at.typed(),
        read: read.read,
        fate: read.fate.clone(),
        starts,
    }
}

/// Each of `places`, typed, with whether the part `walked` walked can
/// affect it.
fn asked(walked: &Walked, places: &[PlaceName]) -> Vec<(Vec<PathStep>, bool)> {
    places
        .iter()
        .map(|place| (place.typed(), walked.part_can_affect(place)))
        .collect()
}

/// What the term probe answers: each of its two trials, in order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TermProbeAnswer {
    pub(crate) trials: Vec<TermTrial>,
}

/// One trial of the term probe: what its walk, asked for measures and
/// terms, read, and its instance's cell `total` read through the trial.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TermTrial {
    /// Each term the walk read, in order, as the walk saw it.
    pub(crate) terms: Vec<TermSeen>,
    /// For each term, whether the part can affect each start of its gap
    /// ([`Walked::part_can_affect`]); empty for a term with no gap.
    pub(crate) term_affects: Vec<Vec<bool>>,
    /// The part's unknowns, typed below the probe's instance, in order.
    pub(crate) part: Vec<Vec<PathStep>>,
    /// Each verdict the walk read, typed below the probe's instance, with
    /// what it was and its measure.
    pub(crate) verdicts: Vec<(Vec<PathStep>, Seen, Option<Measure>)>,
    /// The cell `total` of the probe's instance, read through the trial.
    pub(crate) total: TermValue,
}

/// A solve (leaf ε₁ #11838) that opens two trials of all its own
/// unknowns, each supposed as [`term_trials`] says by its name, and walks
/// the part made of all of them under each, asked for measures and terms,
/// to the end; then reads its instance's cell `total` through the trial.
pub(crate) struct TermProbeKind;

impl Kind for TermProbeKind {
    type Out = TermProbeAnswer;
    const ID: KindId = KindId("instances.test.term-probe");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<TermProbeAnswer> {
        match term_probed(cx).await {
            Ok(answer) => core_seam::value(answer),
            Err(failed) => core_seam::blocked_by(failed.at().clone()),
        }
    }

    fn content(out: &TermProbeAnswer) -> Option<Hash128> {
        Some(content_of(&format!("{out:?}")))
    }

    fn size(out: &TermProbeAnswer) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.trials.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

/// What the term probe supposes an own unknown named `name` to hold in
/// each of its two trials: `rail` 4 mm, then nothing assigned; `post` 6
/// mm, then 2 mm; any other 5 mm in both.
fn term_trials(name: &str) -> [Supposed; 2] {
    let decided = |millimetres: f64| Supposed::Candidate(Value::length(millimetres / 1000.0));
    match name {
        "rail" => [decided(4.0), Supposed::NotAssigned],
        "post" => [decided(6.0), decided(2.0)],
        _ => [decided(5.0), decided(5.0)],
    }
}

async fn term_probed(cx: &Cx) -> Result<TermProbeAnswer, ReadFailed> {
    let problem = before_trial::problem(cx).await?;
    before_trial::given(cx, &problem).await?;
    let mut own = Vec::new();
    for unknown in problem.unknowns() {
        if before_trial::presence(cx, unknown).await == Presence::Own {
            own.push(unknown);
        }
    }
    let mut trials = Vec::new();
    for index in 0..2 {
        let supposed = own.iter().map(|unknown| {
            let [first, second] = term_trials(&member_name(unknown));
            (*unknown, if index == 0 { first } else { second })
        });
        let trial = Trial::supposing(cx, supposed.collect::<Vec<_>>());
        let asks = Asks {
            measures: true,
            terms: true,
        };
        let walked = trial_walk::walk_part(&trial, &problem, &own, asks, |_| false).await;
        let total = trial
            .read::<CellResult>(&before_trial::below_instance([&step_map::member(
                &reify_core::PathName::new("total").expect("an identifier"),
            )]))
            .await
            .0;
        trials.push(TermTrial {
            terms: walked.terms().to_vec(),
            term_affects: walked
                .terms()
                .iter()
                .map(|seen| {
                    seen.gap
                        .iter()
                        .flat_map(|gap| gap.starts())
                        .map(|start| walked.part_can_affect(start))
                        .collect()
                })
                .collect(),
            part: own.iter().map(|unknown| unknown.name().typed()).collect(),
            verdicts: walked
                .readings()
                .iter()
                .filter_map(|reading| match reading {
                    Reading::Verdict(verdict) => Some((
                        verdict.constraint.typed(),
                        verdict.seen.clone(),
                        verdict.measure.clone(),
                    )),
                    Reading::Structure(_) => None,
                })
                .collect(),
            total: trial_walk::term_value(total),
        });
    }
    Ok(TermProbeAnswer { trials })
}

/// A solve that reads what a body reads before its first trial, then
/// decides each of its own unknowns by its name ([`decision_for`]), whether
/// or not its problem lists children, and walks nothing.
pub(crate) struct DecidingProbeKind;

impl Kind for DecidingProbeKind {
    type Out = ProbeDecisions;
    const ID: KindId = KindId("instances.test.deciding-probe");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<ProbeDecisions> {
        match decided_by_name(cx).await {
            Ok(decisions) => core_seam::value(decisions),
            Err(failed) => core_seam::blocked_by(failed.at().clone()),
        }
    }

    fn content(out: &ProbeDecisions) -> Option<Hash128> {
        Some(content_of(&format!("{out:?}")))
    }

    fn declares(out: &ProbeDecisions, step: &Step) -> Option<Declaration> {
        out.declares(step)
    }

    fn steps(out: &ProbeDecisions) -> impl Iterator<Item = Step> {
        out.steps().collect::<Vec<_>>().into_iter()
    }

    fn size(out: &ProbeDecisions) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.0.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

async fn decided_by_name(cx: &Cx) -> Result<ProbeDecisions, ReadFailed> {
    let problem = before_trial::problem(cx).await?;
    before_trial::given(cx, &problem).await?;
    let mut decisions = Vec::new();
    for unknown in problem.unknowns() {
        if before_trial::presence(cx, unknown).await == Presence::Own {
            decisions.push((unknown.step(), decision_for(&member_name(&unknown))));
        }
    }
    Ok(ProbeDecisions(decisions))
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::InstancePath;
    use reify_eval_core::Kind;
    use reify_ir::Value;

    use super::{DECIDED, DecidingProbeKind, NotBuiltSolveKind, ProbeDecisionKind};
    use crate::host::{AnswerFailure, Host, HostAnswer, Loaded, Registration, Settings, Totals};
    use crate::member_kinds::MemberKinds;
    use crate::solve_failure::{SolveFailure, UnbuiltSolve};
    use crate::test_support::{compiled, in_entry};

    const ASM: &str = "structure def Asm { let x : Length = auto   constraint x == 20mm }\n";

    /// A host with the solve that is not built yet, and `Asm` loaded with
    /// `member_kinds`.
    fn loaded(member_kinds: &MemberKinds) -> (Host, Loaded) {
        let mut host = Host::debugging_with(Registration::new().kind::<NotBuiltSolveKind>());
        let loaded = host.load(
            &compiled(ASM),
            member_kinds,
            &[in_entry("Asm")],
            &Settings::default(),
        );
        (host, loaded)
    }

    fn answer(host: &mut Host, loaded: &Loaded, at: &str) -> HostAnswer {
        let path = InstancePath::from_str(at).expect("a test path parses");
        host.answer(loaded, &path)
            .expect("a test path can be asked")
    }

    fn not_built_yet() -> HostAnswer {
        HostAnswer::Failed(AnswerFailure::Solve(SolveFailure::NotBuiltYet {
            kind: UnbuiltSolve::RealSearch,
        }))
    }

    /// The solve's own failure is its unknown's, whichever is asked first,
    /// and names the task that builds its kind.
    #[test]
    fn an_unknown_answers_its_solve_s_own_failure() {
        let kinds = MemberKinds::built().with_solves(NotBuiltSolveKind::ID);
        for order in [["Asm/solves", "Asm.x"], ["Asm.x", "Asm/solves"]] {
            let (mut host, loaded) = loaded(&kinds);
            for at in order {
                assert_eq!(
                    answer(&mut host, &loaded, at),
                    not_built_yet(),
                    "{at}, asked in the order {order:?}"
                );
            }
            assert!(host.take_reports().is_empty());
        }
        let HostAnswer::Failed(AnswerFailure::Solve(failure)) = not_built_yet() else {
            unreachable!("a solve's failure")
        };
        assert_eq!(failure.task(), Some(11848), "leaf λ builds its kind");
    }

    /// Only the unknown is the solve's: what reads it is blocked by it, and
    /// the summary counts both as failed, and the solve itself, which it
    /// reads since the instance writes an unknown (PRD solve-on-the-core
    /// 5.4).
    #[test]
    fn a_reader_of_that_unknown_is_blocked() {
        let kinds = MemberKinds::built().with_solves(NotBuiltSolveKind::ID);
        for asked in [
            &["Asm/constraint[0]", "Asm/summary"][..],
            &["Asm/summary"][..],
        ] {
            let (mut host, loaded) = loaded(&kinds);
            let answers: Vec<HostAnswer> = asked
                .iter()
                .map(|at| answer(&mut host, &loaded, at))
                .collect();
            if asked.len() == 2 {
                assert_eq!(answers[0], HostAnswer::Failed(AnswerFailure::Blocked));
            }
            let Some(HostAnswer::Summary(summary)) = answers.last() else {
                panic!("the summary answers a summary, asked {asked:?}: {answers:?}");
            };
            // The unknown, its reader and `/solves` (PRD solve-on-the-core 5.4).
            assert_eq!(
                summary.totals(),
                Totals {
                    violated: 0,
                    undetermined: 0,
                    failed: 3,
                },
                "asked {asked:?}"
            );
        }
    }

    /// With no kind at `solves`, the solve's failure is this crate's
    /// no-kind-supplied, which is no solve's own: the unknown is blocked
    /// (scenario S7).
    #[test]
    fn an_unknown_whose_solve_has_no_kind_is_still_blocked() {
        let (mut host, loaded) = loaded(&MemberKinds::built());
        assert_eq!(
            answer(&mut host, &loaded, "Asm.x"),
            HostAnswer::Failed(AnswerFailure::Blocked)
        );
    }

    /// A sub placed `at auto` under a guard that holds.
    const PLACED_AT_AUTO: &str = "structure def Beam { param len : Length = 1mm }\nstructure def \
                                  Asm { param on : Bool = true   sub b : Beam where on at auto }\n";

    /// A sub's placement written `at auto` reads the instance's own unknown
    /// at `/auto[name/at]`, so once a solve decides that unknown the
    /// placement answers the decided value, whichever is asked first. The
    /// corpus runner's `at auto` scenario asserted this on the test solver;
    /// on the solve crate's kinds the unknown answers "not built yet" naming
    /// leaf φ (#11860), so this probe decides it in its place.
    #[test]
    fn a_placement_written_at_auto_answers_its_unknown_s_decision() {
        let kinds = MemberKinds::built().with_solves(DecidingProbeKind::ID);
        let decided = HostAnswer::Value(Value::Int(DECIDED));
        for order in [
            ["Asm/auto[b/at]", "Asm/at[b]"],
            ["Asm/at[b]", "Asm/auto[b/at]"],
        ] {
            let mut host = Host::debugging_with(
                Registration::new()
                    .kind::<DecidingProbeKind>()
                    .kind::<ProbeDecisionKind>(),
            );
            let loaded = host.load(
                &compiled(PLACED_AT_AUTO),
                &kinds,
                &[in_entry("Asm")],
                &Settings::default(),
            );
            for at in order {
                assert_eq!(
                    answer(&mut host, &loaded, at),
                    decided,
                    "{at}, asked in the order {order:?}"
                );
            }
            assert!(host.take_reports().is_empty());
        }
    }
}
