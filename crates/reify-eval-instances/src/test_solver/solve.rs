//! The test solver's solve (decision D8), the kind at an instance's
//! `/solves` where the table of member kinds names it. Its result is a
//! decision for each unknown it settles, each declared at the unknown's own
//! step below it, where the unknown's cell reads it. It is built on the
//! public seam of solve-on-the-core 5.1 (β, #11835), as a solve of the
//! solve crate is.
//!
//! Its body does every read of its own before it opens a view (O9), each
//! through [`before_trial`]:
//! - it declares the candidates' node, bound to their snapshot input;
//! - it reads its instance's problem; a failure blocks it;
//! - it reads what it is given ([`before_trial::given`]); a failure blocks
//!   it. So under a trial of its writer's solve, it takes in what that
//!   trial supposes of those names before it opens a view of its own, and
//!   nests inside that view (PRD 5.6);
//! - it reads each unknown's presence ([`before_trial::presence`]).
//!
//! Where an unknown's presence is undetermined, no unknown it lists is
//! decided: each whose presence is undetermined with the reason "presence
//! undetermined" naming its own undetermined guard; where a guard failed,
//! it is blocked; with no unknown of its own, it decides nothing.
//! Otherwise it tries the candidates of its own unknowns ([`trial`]): the
//! first tuple taken decides each unknown; with none taken, none is
//! decided, each with the reason "no value fits" naming the constraints
//! that turned a tuple down; with no candidate given for them, none is
//! decided, each with "none found", stopped by there being no candidates.
//!
//! Its reasons are approximate where the closed list of PRD
//! solve-on-the-core 5.8 has none that fits. That list has no reason for
//! an unknown whose own presence is determined but which a sibling's
//! undetermined presence leaves undecided. The test solver gives such an
//! unknown the first undetermined guard its problem lists, which is not
//! its own. How the reference answers it is leaf ε₂'s (#11840, the
//! specification's 2.3), and leaf ε₃ (#11841) deletes this solver.

use reify_eval_core::{Binding, Cx, Declaration, Hash128, Input, Kind, KindId, Produced, Step};

use super::candidates::{self, CANDIDATES, TestCandidates};
use super::trial;
use crate::before_trial::{self, OwnUnknown, Presence, ReadFailed};
use crate::content::content_of;
use crate::core_seam;
use crate::decision::Decision;
use crate::declarations::DECISION;
use crate::kind_ids;
use crate::solve_reason::{Reason, StoppedBy};
use crate::step_map;

/// What a solve decided, for each unknown it settles, at the unknown's
/// step, in its problem's order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Decisions(Vec<(Step, Decision)>);

impl Decisions {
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

pub(crate) struct TestSolveKind;

impl Kind for TestSolveKind {
    type Out = Decisions;
    const ID: KindId = kind_ids::TEST_SOLVE;
    const VERSION: u32 = 4;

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

async fn decided(cx: &Cx) -> Result<Decisions, Produced<Decisions>> {
    let candidates = core_seam::child_value::<TestCandidates, _>(
        cx,
        step_map::test_candidates(),
        Declaration::new(kind_ids::TEST_CANDIDATES)
            .bind(CANDIDATES, Binding::Input(candidates::input_key())),
    )
    .await?;
    let problem = before_trial::problem(cx).await.map_err(blocked)?;
    before_trial::given(cx, &problem).await.map_err(blocked)?;
    let mut own: Vec<OwnUnknown<'_>> = Vec::new();
    let mut undetermined: Vec<(Step, Reason)> = Vec::new();
    for unknown in problem.unknowns() {
        match before_trial::presence(cx, unknown).await {
            Presence::Own => own.push(unknown),
            Presence::NotOwn => {}
            Presence::Undetermined { guard, class } => {
                undetermined.push((
                    unknown.step(),
                    Reason::PresenceUndetermined { guard, class },
                ));
            }
            Presence::Failed(failed) => return Err(blocked(failed)),
        }
    }
    if let Some((_, first)) = undetermined.first() {
        let decisions = problem
            .unknowns()
            .map(|unknown| {
                let step = unknown.step();
                let reason = undetermined
                    .iter()
                    .find(|(at, _)| *at == step)
                    .map_or(first, |(_, own)| own);
                (step, Decision::NotDecided(reason.clone()))
            })
            .collect();
        return Ok(Decisions(decisions));
    }
    if own.is_empty() {
        return Ok(Decisions(Vec::new()));
    }
    let steps: Vec<Step> = own.iter().map(OwnUnknown::step).collect();
    let tuples = candidates.map_or_else(Vec::new, |candidates| candidates.matching(&steps));
    if tuples.is_empty() {
        let none = Reason::NoneFound {
            stopped_by: StoppedBy::NoCandidates,
            tie: Vec::new(),
        };
        return Ok(none_decided(steps, &none));
    }
    Ok(
        match trial::first_holding(cx, &problem, &own, tuples).await {
            Ok(tuple) => Decisions(
                steps
                    .into_iter()
                    .zip(tuple.into_iter().map(Decision::decided))
                    .collect(),
            ),
            Err(turned_down) => none_decided(
                steps,
                &Reason::NoValueFits {
                    turned_down,
                    inner: None,
                },
            ),
        },
    )
}

/// What the solve answers where a read before its first trial failed:
/// blocked by it.
fn blocked(failed: ReadFailed) -> Produced<Decisions> {
    core_seam::blocked_by(failed.at().clone())
}

fn none_decided(unknowns: impl IntoIterator<Item = Step>, why: &Reason) -> Decisions {
    let decision = Decision::NotDecided(why.clone());
    Decisions(
        unknowns
            .into_iter()
            .map(|step| (step, decision.clone()))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::{InstancePath, PathStep};

    use crate::cause::Class;
    use crate::host::{DecisionAnswer, Host, HostAnswer, ReasonAnswer, Settings};
    use crate::member_kinds::MemberKinds;
    use crate::solve_reason::StoppedBy;
    use crate::test_support::{compiled, in_entry};

    /// The reason the test solver gives at each of `unknowns` of `Asm`
    /// in `source`, loaded with no candidates.
    fn reasons<const N: usize>(source: &str, unknowns: [&str; N]) -> [ReasonAnswer; N] {
        let mut host = Host::debugging_with_test_solver();
        let loaded = host.load(
            &compiled(source),
            &MemberKinds::built().with_test_solver(),
            &[in_entry("Asm")],
            &Settings::default(),
        );
        unknowns.map(|unknown| {
            let at = InstancePath::from_str(&format!("Asm/solves.{unknown}"))
                .expect("a test path parses");
            match host.answer(&loaded, &at) {
                Ok(HostAnswer::Decision(DecisionAnswer::NotDecided(reason))) => reason,
                other => panic!("{unknown} is not decided: {other:?}"),
            }
        })
    }

    fn presence_undetermined(k: u64) -> ReasonAnswer {
        ReasonAnswer::PresenceUndetermined {
            guard: vec![PathStep::Guard(k)],
            class: Class::Partial,
        }
    }

    /// Each unknown whose presence is undetermined names its own guard; an
    /// unknown whose presence is determined is left undecided with the
    /// first, which the header calls approximate.
    #[test]
    fn an_unknown_of_undetermined_presence_names_its_own_guard() {
        let [n, a, b] = reasons(
            "structure def Asm { param on : Bool   param off : Bool   param n : Int = auto   \
             where on { param a : Int = auto }   where off { param b : Int = auto } }\n",
            ["n", "a", "b"],
        );
        assert_eq!(a, presence_undetermined(0));
        assert_eq!(b, presence_undetermined(1));
        assert_eq!(n, presence_undetermined(0));
    }

    #[test]
    fn with_no_candidate_given_none_is_found() {
        let [n] = reasons(
            "structure def Asm { param n : Int = auto   constraint n > 0 }\n",
            ["n"],
        );
        assert_eq!(
            n,
            ReasonAnswer::NoneFound {
                stopped_by: StoppedBy::NoCandidates,
                tie: Vec::new(),
            }
        );
    }
}
