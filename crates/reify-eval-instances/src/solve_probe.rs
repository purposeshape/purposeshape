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
//! Its decision nodes are its own ([`ProbeDecisionKind`]), not the test
//! solver's, so the seam's tests outlive the test solver, which leaf ε₃
//! (#11841) deletes.

use reify_core::PathStep;
use reify_eval_core::{
    Binding, Cx, Declaration, Hash128, Input, Kind, KindId, Produced, Ref, Step,
};
use reify_ir::Value;

use crate::before_trial::{self, OwnProblem, OwnUnknown, Presence, ReadFailed};
use crate::cell_result::CellResult;
use crate::constraint_name::UnknownName;
use crate::content::content_of;
use crate::core_seam::{self, Read};
use crate::decision::{Decision, Supposed};
use crate::solve_failure::{SolveFailure, UnbuiltSolve};
use crate::solve_reason::{Reason, StoppedBy};
use crate::solve_results::Planning;
use crate::trial_walk::{self, InnerDecision, Reading, Seen, Trial};

/// A solve that is not built yet: it reads nothing and answers that
/// failure.
pub(crate) struct NotBuiltSolveKind;

impl Kind for NotBuiltSolveKind {
    type Out = Planning;
    const ID: KindId = KindId("instances.test.not-built-solve");
    const VERSION: u32 = 1;

    async fn run(_cx: &Cx) -> Produced<Planning> {
        core_seam::solve_failed(
            Self::ID,
            &SolveFailure::NotBuiltYet {
                kind: UnbuiltSolve::Solve,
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
        })
    } else if name.starts_with("unfit") {
        Decision::NotDecided(Reason::NoValueFits {
            turned_down: Vec::new(),
            inner: None,
        })
    } else {
        Decision::decided(Value::Int(DECIDED))
    }
}

/// The member name of `unknown`; empty for one written as an argument.
fn member_name(unknown: &OwnUnknown<'_>) -> String {
    match unknown.name().typed().first() {
        Some(PathStep::Member(name)) => name.as_str().to_owned(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::InstancePath;
    use reify_eval_core::Kind;

    use super::NotBuiltSolveKind;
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
            kind: UnbuiltSolve::Solve,
        }))
    }

    /// The solve's own failure is its unknown's, whichever is asked first,
    /// and names the task that builds the solve.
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
        assert_eq!(failure.task(), Some(11840), "leaf ε₂ builds the solve");
    }

    /// Only the unknown is the solve's: what reads it is blocked by it, and
    /// the summary counts both as failed.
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
            assert_eq!(
                summary.totals(),
                Totals {
                    violated: 0,
                    undetermined: 0,
                    failed: 2,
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
}
