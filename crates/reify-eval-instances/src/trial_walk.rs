//! The walk under a trial (PRD solve-on-the-core 5.1; built by β, #11835,
//! from the test solver's walk of instance plan 5.6): what a solve's body
//! reads through the view of one trial, and that trial ([`Trial`]) with
//! its one constructor.
//!
//! A trial supposes only the body's own unknowns ([`OwnUnknown`]), each
//! with the content its cell will hold ([`Supposed::cell_result`], which
//! for a decision is [`Decision::cell_result`], the function the unknown's
//! cell answers with): Leo's ruling of 2026-12-15 (esc-11425-3), contract
//! O18.
//!
//! The walk reads, through the trial, the verdict of each constraint the
//! owner's problem lists, a forall block's per element; the same for each
//! instance below the owner that is present, a sub, a connector or an
//! element of a collection, found through its own problem read through the
//! view; the same for each instance made by a constraint read or by a cell
//! of the instance a verdict is about; and the same for each instance made
//! by a call holding one of the constructor `auto`s a visited instance's
//! problem lists, once the cell holding the call is read. A cell read from
//! outside the owner, through the writer, is not walked, nor is an
//! instance a cell opens, and the owner's summary is never read. Each
//! instance is visited once, however many reads find it.
//!
//! Every read is recorded as a [`Reading`], in the order it was made, and
//! shown to the caller's `stop_at`, which alone decides whether the walk
//! goes on: the walk never stops of itself at a read that fails. A read
//! that gave nothing to read further (absent, failed, or of undetermined
//! presence) is recorded and passed over. The decisions of the unknowns of
//! the instances visited below the owner are read only when asked
//! ([`inner_decisions`]), so a caller that does not ask runs no inner
//! solve for them.
//!
//! INVARIANT: with a `stop_at` that stops at a read the test solver
//! rejects (a read that depended on the trial and is a verdict not
//! satisfied, or failed, or of undetermined presence), the walk makes
//! exactly the reads the test solver's walk made before it moved here, in
//! the same order: the solve body runs the corpus runner counts rest on it.

use std::collections::HashSet;
use std::sync::Arc;

use reify_eval_core::{Cx, Kind, Ref, Step};

use crate::before_trial::{self, OwnProblem, OwnUnknown};
use crate::cause::{Cause, Class};
use crate::cell_result::CellResult;
use crate::constraint_name::{ConstraintName, UnknownName};
use crate::core_seam::{self, Read, Supposition};
use crate::decision::{Decision, Supposed};
use crate::declarations::MadeList;
use crate::elements::Elements;
use crate::forall_block::{BlockElements, ForallBlockKind};
use crate::forall_values::{BlockValues, ForallValuesKind};
use crate::problem::{ChildInstances, ConstraintShape, Problem, UnknownAt};
use crate::step_map;
use crate::verdict::{Verdict, VerdictState};

/// A view a solve's body opened supposing its own unknowns' cells: one
/// trial of the solve. Dropping it closes the view. Its field is this
/// module's alone and [`Trial::supposing`] is its one constructor, so no
/// code, in this crate or outside it, makes a trial that supposes any
/// other place (Leo's ruling of 2026-12-15, esc-11425-3).
pub struct Trial<'a> {
    view: Supposition<'a>,
}

impl<'a> Trial<'a> {
    /// The trial supposing each of the body's own unknowns `own` to hold
    /// what its cell will hold under what is supposed of it: a decision as
    /// its cell reads one, or nothing assigned in this trial. Each cell is
    /// at the unknown's own step below the body's instance.
    ///
    /// # Panics
    ///
    /// If an unknown is supposed twice, naming it; or if a decided value is
    /// undefined, which [`crate::Decided::new`] already refuses.
    // G-allow: a solve's body opens each of its trials with it (reify-eval-solve, #11840)
    pub fn supposing<'p>(
        cx: &'a Cx,
        own: impl IntoIterator<Item = (OwnUnknown<'p>, Supposed)>,
    ) -> Self {
        let mut steps: Vec<Step> = Vec::new();
        let mut cells = Vec::new();
        for (unknown, supposed) in own {
            let step = unknown.step();
            assert!(
                !steps.contains(&step),
                "the unknown {:?} is supposed twice in one trial",
                unknown.name().typed()
            );
            if let Supposed::Decision(Decision::Decided(decided)) = &supposed {
                assert!(
                    !decided.value().is_undef(),
                    "a trial supposes a decided value defined: {:?}",
                    unknown.name().typed()
                );
            }
            cells.push((
                before_trial::below_instance([&step]),
                supposed.cell_result(),
            ));
            steps.push(step);
        }
        Trial {
            view: core_seam::suppose(cx, cells),
        }
    }

    /// What the read at `at` gave through the trial's view, and whether it
    /// depended on what the view supposes.
    pub(crate) async fn read<T: reify_eval_core::Value>(&self, at: &Ref) -> (Read<T>, bool) {
        self.view.read(at).await
    }
}

/// One read the walk made through a trial.
#[derive(Debug, Clone, PartialEq)]
pub enum Reading {
    /// A constraint's verdict.
    Verdict(VerdictSeen),
    /// A read that finds what to read next.
    Structure(StructureSeen),
}

/// What a constraint's verdict was through the trial.
#[derive(Debug, Clone, PartialEq)]
pub struct VerdictSeen {
    pub constraint: ConstraintName,
    pub seen: Seen,
    /// Whether the read depended on what the trial supposes.
    pub depended: bool,
    /// How far it is from holding: none until leaf ε₁ (#11838) builds it.
    pub measure: Option<Measure>,
}

/// What a verdict read gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    Satisfied,
    Violated,
    /// Undetermined, with its own cause, one hop.
    Undetermined {
        class: Class,
        cause: VerdictCause,
    },
    Absent,
    PresenceUndetermined(Class),
    Failed,
}

/// An undetermined verdict's own cause, one hop: what the verdict read
/// that was undefined, relative to the constraint's bindings. It is opaque
/// and shows equality alone, so the core refs and binding names it holds
/// stay this crate's (decision D2). Leaf γ₂ (#11837) follows it through
/// the trial inside this crate, and widens what it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerdictCause(Cause);

/// How far a constraint is from holding: the slot leaf ε₁ (#11838) fills.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Measure {}

/// A read that finds what to read next, and what it gave.
#[derive(Debug, Clone, PartialEq)]
pub struct StructureSeen {
    pub at: Place,
    pub read: Structure,
    pub fate: Fate,
    /// Whether the read depended on what the trial supposes.
    pub depended: bool,
}

/// Where a structure read was made, below the owner; how an instance is
/// laid out stays this crate's, so it shows nothing but equality.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place(Vec<Step>);

/// What a structure read reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Structure {
    /// An instance's problem.
    Problem,
    /// A forall block's elements or values.
    Block,
    /// The list of what a constraint or a cell made.
    MadeList,
    /// The cell holding a call that makes an instance from an `auto`.
    MakerCell,
    /// A collection's elements.
    Elements,
}

/// What a structure read gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    Read,
    Absent,
    PresenceUndetermined(Class),
    Failed,
}

/// What a walk read, and whether its caller stopped it.
#[derive(Debug, Clone)]
pub struct Walked {
    readings: Vec<Reading>,
    stopped: bool,
    /// Each instance visited below the owner, and its problem, in the order
    /// visited.
    visited: Vec<(Vec<Step>, Arc<Problem>)>,
}

impl Walked {
    /// Every read, in the order made.
    // G-allow: a solve's body judges a trial by them (reify-eval-solve, #11840)
    pub fn readings(&self) -> &[Reading] {
        &self.readings
    }

    /// Whether `stop_at` stopped the walk.
    // G-allow: a solve's body judges a trial by it (reify-eval-solve, #11840)
    pub fn stopped(&self) -> bool {
        self.stopped
    }
}

/// An unknown's decision below the owner, read through the trial.
#[derive(Debug, Clone, PartialEq)]
pub struct InnerDecision {
    pub unknown: UnknownName,
    pub read: DecisionSeen,
}

/// What a decision read gave.
#[derive(Debug, Clone, PartialEq)]
pub enum DecisionSeen {
    Decision(Decision),
    Absent,
    PresenceUndetermined(Class),
    Failed,
}

/// The walk of the owner, whose problem is `owner`, and of every instance
/// found below it, through `trial`, until `stop_at` says to stop at a
/// reading it was just shown.
// G-allow: a solve's body judges each trial through it (reify-eval-solve, #11840)
pub async fn walk(
    trial: &Trial<'_>,
    owner: &OwnProblem,
    stop_at: impl FnMut(&Reading) -> bool,
) -> Walked {
    let mut walk = Walk {
        trial,
        stop_at,
        readings: Vec::new(),
        pending: Vec::new(),
        found: HashSet::new(),
        visited: Vec::new(),
    };
    let stopped = walk.all(owner.as_problem()).await.is_err();
    Walked {
        readings: walk.readings,
        stopped,
        visited: walk.visited,
    }
}

/// The decision of each unknown of each instance `walked` visited below
/// the owner, read through `trial` at `<instance>/solves/<unknown step>`,
/// in the order the walk visited them and each problem lists them.
// G-allow: a solve's body tells an inner "none found" from an inner "no value fits" through it (reify-eval-solve, #11840)
pub async fn inner_decisions(trial: &Trial<'_>, walked: &Walked) -> Vec<InnerDecision> {
    let mut decisions = Vec::new();
    for (at, problem) in &walked.visited {
        for unknown in &problem.unknowns {
            let step = unknown.step();
            let decision_at = joined(at, [&step_map::solves(), &step]);
            let read = match trial
                .read::<Decision>(&before_trial::below_instance(&decision_at))
                .await
            {
                (Read::Value(decision), _) => DecisionSeen::Decision((*decision).clone()),
                (Read::Absent, _) => DecisionSeen::Absent,
                (Read::PresenceUndetermined(class), _) => DecisionSeen::PresenceUndetermined(class),
                (Read::Failed, _) => DecisionSeen::Failed,
            };
            decisions.push(InnerDecision {
                unknown: UnknownName::below_owner(joined(at, [&step])),
                read,
            });
        }
    }
    decisions
}

/// The caller stopped the walk.
struct Stopped;

/// One trial's walk: the instances still to visit, every instance found so
/// far, each by its steps below the owner, and what was read.
struct Walk<'t, 'cx, F> {
    trial: &'t Trial<'cx>,
    stop_at: F,
    readings: Vec<Reading>,
    pending: Vec<Vec<Step>>,
    found: HashSet<Vec<Step>>,
    visited: Vec<(Vec<Step>, Arc<Problem>)>,
}

impl<F: FnMut(&Reading) -> bool> Walk<'_, '_, F> {
    /// Records `reading`; `Err` where the caller stops at it.
    fn record(&mut self, reading: Reading) -> Result<(), Stopped> {
        let stop = (self.stop_at)(&reading);
        self.readings.push(reading);
        if stop { Err(Stopped) } else { Ok(()) }
    }

    /// Leaves each of `instances` to visit that no read found before.
    fn found(&mut self, instances: impl IntoIterator<Item = Vec<Step>>) {
        for at in instances {
            if self.found.insert(at.clone()) {
                self.pending.push(at);
            }
        }
    }

    /// The owner, whose problem is `owner`, then every instance found
    /// below it.
    async fn all(&mut self, owner: &Problem) -> Result<(), Stopped> {
        self.instance(&[], owner).await?;
        while let Some(at) = self.pending.pop() {
            let problem_at = joined(&at, [&step_map::problem()]);
            let Some(problem) = self
                .structure::<Problem>(problem_at, Structure::Problem)
                .await?
            else {
                continue;
            };
            self.visited.push((at.clone(), Arc::clone(&problem)));
            self.instance(&at, &problem).await?;
        }
        Ok(())
    }

    /// The constraints of the instance at `at`, whose problem is
    /// `problem`; the instances below it, and those its constraints and
    /// the cells they read made, are left to visit.
    async fn instance(&mut self, at: &[Step], problem: &Problem) -> Result<(), Stopped> {
        for constraint in &problem.constraints {
            let constraint_at = joined(at, [&constraint.at]);
            let verdicts = match constraint.shape {
                ConstraintShape::Verdict => vec![constraint_at],
                ConstraintShape::OverCollection(_) => {
                    match self
                        .structure::<BlockElements>(constraint_at.clone(), Structure::Block)
                        .await?
                    {
                        Some(block) => {
                            block_verdicts(&constraint_at, ForallBlockKind::steps(&block))
                        }
                        None => continue,
                    }
                }
                ConstraintShape::OverValues => {
                    match self
                        .structure::<BlockValues>(constraint_at.clone(), Structure::Block)
                        .await?
                    {
                        Some(block) => {
                            block_verdicts(&constraint_at, ForallValuesKind::steps(&block))
                        }
                        None => continue,
                    }
                }
            };
            for verdict in verdicts {
                self.verdict(at, verdict).await?;
            }
        }
        self.made_by_autos(at, problem).await?;
        self.children(at, problem).await
    }

    /// Leaves to visit each instance made by a call holding one of the
    /// constructor `auto`s the problem of the instance at `at` lists, once
    /// the cell whose unit holds that call is read, as a verdict about it
    /// reads it. A trial that reached the cell only through what it made
    /// left it to run again at a second place (scenario H6).
    async fn made_by_autos(&mut self, at: &[Step], problem: &Problem) -> Result<(), Stopped> {
        let made: Vec<Vec<Step>> = problem
            .unknowns
            .iter()
            .filter_map(|unknown| match &unknown.at {
                UnknownAt::Argument(site) => step_map::made_by(site),
                UnknownAt::Member(_) => None,
            })
            .collect();
        for steps in made {
            let (_, maker) = steps
                .split_last()
                .expect("an instance made is a step below its maker");
            if self
                .structure::<CellResult>(joined(at, maker), Structure::MakerCell)
                .await?
                .is_some()
            {
                self.found([joined(at, &steps)]);
            }
        }
        Ok(())
    }

    /// The verdict at `verdict`, of the instance at `at`; where it gave
    /// one, what it, and the cells of that instance it is about, made are
    /// left to visit.
    async fn verdict(&mut self, at: &[Step], verdict: Vec<Step>) -> Result<(), Stopped> {
        let (read, depended) = self
            .trial
            .read::<Verdict>(&before_trial::below_instance(&verdict))
            .await;
        let (about, seen) = match read {
            Read::Value(read) => (Some(read.about.clone()), seen(&read.state)),
            Read::Absent => (None, Seen::Absent),
            Read::PresenceUndetermined(class) => (None, Seen::PresenceUndetermined(class)),
            Read::Failed => (None, Seen::Failed),
        };
        self.record(Reading::Verdict(VerdictSeen {
            constraint: ConstraintName::below_owner(verdict.clone()),
            seen,
            depended,
            measure: None,
        }))?;
        let Some(about) = about else {
            return Ok(());
        };
        let about = about
            .iter()
            .filter(|about| about.binding_name() == before_trial::INSTANCE)
            .map(|about| joined(at, about.steps()));
        for maker in [verdict].into_iter().chain(about) {
            let list = joined(&maker, [&step_map::made_list()]);
            if let Some(made) = self
                .structure::<MadeList>(list, Structure::MadeList)
                .await?
            {
                self.found(made.0.iter().map(|step| joined(&maker, [step])));
            }
        }
        Ok(())
    }

    /// Leaves each instance the problem of the instance at `at` declares
    /// as a child to visit, a sub, a connector or each element of a
    /// collection, each through its own step.
    async fn children(&mut self, at: &[Step], problem: &Problem) -> Result<(), Stopped> {
        for child in &problem.children {
            let child_at = joined(at, [&child.at]);
            if let ChildInstances::One { .. } = child.instances {
                self.found([child_at]);
                continue;
            }
            if let Some(elements) = self
                .structure::<Elements>(child_at.clone(), Structure::Elements)
                .await?
            {
                self.found(
                    elements
                        .steps()
                        .map(|element| joined(&child_at, [&element])),
                );
            }
        }
        Ok(())
    }

    /// The `T` at `at` below the owner, read through the trial and
    /// recorded as a `read`; none where it gave no value.
    async fn structure<T: reify_eval_core::Value>(
        &mut self,
        at: Vec<Step>,
        read: Structure,
    ) -> Result<Option<Arc<T>>, Stopped> {
        let (got, depended) = self
            .trial
            .read::<T>(&before_trial::below_instance(&at))
            .await;
        let (value, fate) = match got {
            Read::Value(value) => (Some(value), Fate::Read),
            Read::Absent => (None, Fate::Absent),
            Read::PresenceUndetermined(class) => (None, Fate::PresenceUndetermined(class)),
            Read::Failed => (None, Fate::Failed),
        };
        self.record(Reading::Structure(StructureSeen {
            at: Place(at),
            read,
            fate,
            depended,
        }))?;
        Ok(value)
    }
}

/// What a verdict in `state` shows.
fn seen(state: &VerdictState) -> Seen {
    match state {
        VerdictState::Satisfied => Seen::Satisfied,
        VerdictState::Violated => Seen::Violated,
        VerdictState::Undetermined(undefined) => Seen::Undetermined {
            class: undefined.class(),
            cause: VerdictCause(undefined.cause().clone()),
        },
    }
}

fn joined<'a>(at: &'a [Step], then: impl IntoIterator<Item = &'a Step>) -> Vec<Step> {
    at.iter().chain(then).cloned().collect()
}

/// The verdict of each element of the block at `block`, which declares
/// children at `steps`: every one but its summary.
fn block_verdicts(block: &[Step], steps: impl Iterator<Item = Step>) -> Vec<Vec<Step>> {
    steps
        .filter(|step| *step != step_map::summary())
        .map(|step| joined(block, [&step]))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::{InstancePath, PathElement, PathName, PathStep};
    use reify_eval_core::Ref;

    use super::{DecisionSeen, Reading, Seen, VerdictCause, VerdictSeen};
    use crate::before_trial::{self, Presence};
    use crate::cause::{Cause, Class};
    use crate::cell_result::CellResult;
    use crate::constraint_name::UnknownName;
    use crate::decision::Decision;
    use crate::host::{Host, HostAnswer, Loaded, Registration, Settings};
    use crate::member_kinds::MemberKinds;
    use crate::solve_probe::{
        ProbeAnswer, ProbeDecisionKind, ProbeSeen, Probed, WalkProbeKind, decision_for,
    };
    use crate::solve_reason::{Reason, StoppedBy};
    use crate::test_support::{compiled, in_entry, member_step};

    use reify_eval_core::Kind;

    /// A definition with no unknown, so that an instance with a sub of it
    /// lists a child, and the probe walks it under a trial.
    const EMPTY: &str = "structure def E { param p : Int = 1 }\n";

    /// A host with the walk probe at every `solves`, and `source` loaded
    /// with `Asm` its root.
    fn loaded(source: &str) -> (Host, Loaded) {
        let mut host = Host::with_registration(
            Registration::new()
                .kind::<WalkProbeKind>()
                .kind::<ProbeDecisionKind>(),
        );
        let loaded = host.load(
            &compiled(source),
            &MemberKinds::built().with_solves(WalkProbeKind::ID),
            &[in_entry("Asm")],
            &Settings::default(),
        );
        (host, loaded)
    }

    fn path(at: &str) -> InstancePath {
        InstancePath::from_str(at).expect("a test path parses")
    }

    /// What the probe at `Asm/solves` answers over `source`.
    fn probed(source: &str) -> ProbeAnswer {
        let (mut host, loaded) = loaded(source);
        let solves = path("Asm/solves");
        match host.value_at::<ProbeAnswer>(&loaded, &solves) {
            Some(answer) => (*answer).clone(),
            None => panic!(
                "the probe answers at Asm/solves, not {:?}",
                host.answer(&loaded, &solves)
            ),
        }
    }

    /// What the probe saw under its trials over `source`, whose `Asm`
    /// lists a child.
    fn seen(source: &str) -> ProbeSeen {
        match probed(source).probed {
            Probed::Seen(seen) => seen,
            Probed::Decided(decided) => panic!("Asm lists a child, so it walks: {decided:?}"),
        }
    }

    fn member(name: &str) -> PathStep {
        PathStep::Member(PathName::new(name).expect("an identifier"))
    }

    fn named<'a, T>(named: &'a [(UnknownName, T)], unknown: &str) -> &'a T {
        named
            .iter()
            .find(|(name, _)| name.typed() == [member(unknown)])
            .map(|(_, value)| value)
            .unwrap_or_else(|| panic!("{unknown} is named"))
    }

    fn verdicts(readings: &[Reading]) -> Vec<&VerdictSeen> {
        readings
            .iter()
            .filter_map(|reading| match reading {
                Reading::Verdict(verdict) => Some(verdict),
                Reading::Structure(_) => None,
            })
            .collect()
    }

    /// Leo's ruling of 2026-12-15 (esc-11425-3), as behaviour: what a trial
    /// supposes of an own unknown is what its cell holds once its decision
    /// node holds that decision, decided or not.
    #[test]
    fn a_trial_supposes_exactly_what_the_unknown_s_cell_will_hold() {
        let in_trial = seen(&format!(
            "{EMPTY}structure def Asm {{ param n : Int = auto   param none_m : Int = auto   \
             sub e : E }}\n"
        ));
        let (mut host, loaded) =
            loaded("structure def Asm { param n : Int = auto   param none_m : Int = auto }\n");
        for unknown in ["n", "none_m"] {
            let supposed = named(&in_trial.own_cells, unknown);
            let held = host
                .value_at::<CellResult>(&loaded, &path(&format!("Asm.{unknown}")))
                .unwrap_or_else(|| panic!("Asm.{unknown} is a cell"));
            assert_eq!(*supposed, *held, "{unknown}");
            assert_eq!(supposed.content(), held.content(), "{unknown}");
            assert_eq!(*held, decision_for(unknown).cell_result(), "{unknown}");
        }
        assert!(!named(&in_trial.own_cells, "n").value.is_undef());
        assert!(named(&in_trial.own_cells, "none_m").value.is_undef());
    }

    #[test]
    fn an_unknown_supposed_not_assigned_is_undefined_with_that_cause() {
        let seen = seen(&format!(
            "{EMPTY}structure def Asm {{ param unassigned_n : Int = auto   sub e : E   \
             constraint unassigned_n > 0 }}\n"
        ));
        let cell = named(&seen.own_cells, "unassigned_n");
        assert!(cell.value.is_undef());
        let undefined = cell
            .undefined
            .as_ref()
            .expect("an undefined cell has a cause");
        assert_eq!(*undefined.cause(), Cause::NotAssignedInTrial);
        assert_eq!(undefined.class(), Class::Other);
        let [verdict] = verdicts(&seen.readings)[..] else {
            panic!("one verdict: {:?}", seen.readings)
        };
        assert_eq!(verdict.constraint.typed(), [PathStep::Constraint(0)]);
        assert!(verdict.depended, "the verdict reads the supposed cell");
        assert_eq!(
            verdict.seen,
            Seen::Undetermined {
                class: Class::Other,
                cause: VerdictCause(Cause::Read(vec![
                    Ref::binding(before_trial::INSTANCE).step(member_step("unassigned_n"))
                ])),
            }
        );
    }

    /// The trial refuses the second supposition of one unknown, naming it.
    /// The refusal is a panic in the solve's body, which the core answers
    /// as given up, with the panic's message.
    #[test]
    fn an_own_unknown_supposed_twice_in_one_trial_is_refused_naming_it() {
        let (mut host, loaded) = loaded(&format!(
            "{EMPTY}structure def Asm {{ param twice_n : Int = auto   sub e : E }}\n"
        ));
        let answer = host
            .answer(&loaded, &path("Asm/solves"))
            .expect("Asm/solves can be asked");
        let HostAnswer::Pending(given_up) = &answer else {
            panic!("the solve's body is refused, not {answer:?}")
        };
        assert!(given_up.contains("BodyPanicked"), "{given_up}");
        assert!(given_up.contains("twice_n"), "{given_up}");
    }

    #[test]
    fn the_walk_reads_every_verdict_past_one_that_fails() {
        let seen = seen(&format!(
            "{EMPTY}structure def Asm {{ param n : Int = auto   sub e : E   constraint n > n   \
             constraint n == n   constraint n < n }}\n"
        ));
        let read = verdicts(&seen.readings);
        let states: Vec<(Vec<PathStep>, &Seen)> = read
            .iter()
            .map(|verdict| (verdict.constraint.typed(), &verdict.seen))
            .collect();
        assert_eq!(
            states,
            [
                (vec![PathStep::Constraint(0)], &Seen::Violated),
                (vec![PathStep::Constraint(1)], &Seen::Satisfied),
                (vec![PathStep::Constraint(2)], &Seen::Violated),
            ]
        );
        assert!(read.iter().all(|verdict| verdict.measure.is_none()));
        assert!(read.iter().all(|verdict| verdict.depended));
        assert!(!seen.stopped);
        let [Reading::Verdict(first)] = &seen.to_first_violated[..] else {
            panic!(
                "the walk stops at the first violated verdict: {:?}",
                seen.to_first_violated
            )
        };
        assert_eq!(first.constraint.typed(), [PathStep::Constraint(0)]);
        assert!(seen.stopped_at_violated);
    }

    #[test]
    fn the_walk_visits_children_and_each_forall_element() {
        let seen = seen(
            "structure def Vent { param w : Int = 2 }\nstructure def S { param q : Int = 3   \
             constraint q > 1 }\nstructure def Asm { param n : Int = auto   sub s : S   sub \
             vents : List<Vent>   constraint vents.count == 1   forall v in vents : constraint \
             v.w > 1 }\n",
        );
        let named: Vec<Vec<PathStep>> = verdicts(&seen.readings)
            .iter()
            .map(|verdict| verdict.constraint.typed())
            .collect();
        // The count's constraint sets the count and gives no verdict, so
        // the forall block is the owner's first constraint.
        assert_eq!(
            named,
            [
                vec![
                    PathStep::Constraint(0),
                    PathStep::Element(PathElement::Index(0)),
                ],
                vec![member("s"), PathStep::Constraint(0)],
            ]
        );
        assert!(
            verdicts(&seen.readings)
                .iter()
                .all(|verdict| verdict.seen == Seen::Satisfied && !verdict.depended),
            "{:?}",
            seen.readings
        );
    }

    #[test]
    fn inner_decisions_tell_none_found_from_no_value_fits() {
        let seen = seen(
            "structure def A { param none_a : Int = auto }\nstructure def B { param unfit_b : \
             Int = auto }\nstructure def Asm { param n : Int = auto   sub a : A   sub b : B }\n",
        );
        let inner: Vec<(Vec<PathStep>, &DecisionSeen)> = seen
            .inner
            .iter()
            .map(|decision| (decision.unknown.typed(), &decision.read))
            .collect();
        let of = |sub: &str, unknown: &str| {
            inner
                .iter()
                .find(|(name, _)| *name == [member(sub), member(unknown)])
                .map(|(_, read)| *read)
                .unwrap_or_else(|| panic!("{sub}.{unknown} in {inner:?}"))
        };
        assert_eq!(
            *of("a", "none_a"),
            DecisionSeen::Decision(Decision::NotDecided(Reason::NoneFound {
                stopped_by: StoppedBy::NoCandidates,
                tie: Vec::new(),
            }))
        );
        assert_eq!(
            *of("b", "unfit_b"),
            DecisionSeen::Decision(Decision::NotDecided(Reason::NoValueFits {
                turned_down: Vec::new(),
                inner: None,
            }))
        );
        assert_eq!(
            inner.len(),
            2,
            "only the instances below the owner: {inner:?}"
        );
    }

    #[test]
    fn presence_reads_an_unknown_s_guards_before_the_first_trial() {
        let answer = probed(
            "structure def Asm { param flag : Bool = false   param on : Bool   param n : Int = \
             auto   where flag { param hidden : Int = auto }   where on { param maybe : Int = \
             auto } }\n",
        );
        assert_eq!(*named(&answer.presences, "n"), Presence::Own);
        assert_eq!(*named(&answer.presences, "hidden"), Presence::NotOwn);
        let Presence::Undetermined { guard, class } = named(&answer.presences, "maybe") else {
            panic!("an undefined guard: {:?}", answer.presences)
        };
        assert_eq!(*class, Class::Partial, "a root's parameter with no value");
        assert!(
            matches!(guard.typed()[..], [PathStep::Guard(_)]),
            "the guard cell's own step: {guard:?}"
        );
    }
}
