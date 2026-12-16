//! The openers a case can have, what each tells the host, and the check's
//! own opener kinds. The reading solve is registered under the toy
//! solve's id, and its parts under the solved kinds' ids, in the core
//! under test and in the oracle core alike: a solve-shaped opener that
//! reads every constraint of every candidate through that candidate's view
//! whatever each gives, logs every read as the probe does, and decides as
//! the toy solve decides, by its deciding constraints alone. Its parts take
//! their part of its decision, so its views keep the requirement that a
//! view supposes only places that read its opener. Both the reading solve
//! and the probe-shaped opener under the probe's id take the walk of reads
//! as a type (`reading::WalkOfReads`). The opener that supposes any
//! outcome, under an id of its own, supposes absent or a failure as well
//! as an int, as its plan says, and logs as the probe does.

use std::marker::PhantomData;

use reify_eval_core::{
    Answer, Builder, Core, Cx, Erased, Failure, Hash128, Input, Kind, KindId, Outcome, Produced,
    Ref, Store, Substitution,
};

use crate::constant::with_constants;
use crate::probe::{Log, Probe, Saw, Sight};
use crate::sequences::design::ModelPath;
use crate::sequences::edited_snapshot::fresh_core;
use crate::sequences::edited_trials::sight;
use crate::toy::{self, Contented, Problem, Register, SolvedPart};

use super::oracle::Surrounding;
use super::problem::Candidate;
use super::reading::{OneViewAtATime, Views, ViewsHeldTogether, WalkOfReads, read_through_each};
use super::template::OpenerDeclared;

/// What a solve decided.
#[derive(Debug, Clone, PartialEq)]
pub enum Decision {
    /// The candidate at index `candidate` of the problem, of `parts`.
    At {
        candidate: usize,
        parts: Vec<toy::Part>,
    },
    NoCandidateHolds,
}

impl Decision {
    /// The index of the candidate decided, none where no candidate holds.
    pub fn candidate(&self) -> Option<usize> {
        match self {
            Decision::At { candidate, .. } => Some(*candidate),
            Decision::NoCandidateHolds => None,
        }
    }
}

/// A reading solve's value: its decision, and its log of every read of
/// every trial.
#[derive(Debug, Clone, PartialEq)]
pub struct Decided {
    pub decision: Decision,
    pub log: Log,
}

/// Whether a constraint that gave `sight` holds, as `toy::holds` reads
/// one: absent, or an int of zero or more.
pub fn holds(sight: &Sight) -> bool {
    match sight {
        Sight::Int(value) => *value >= 0,
        Sight::Absent => true,
        Sight::Failed(_) | Sight::Log(_) => false,
    }
}

/// How a reading solve decides, from whether each candidate's deciding
/// constraints all held, in the order of the candidates.
pub trait Rule: 'static {
    fn decided(held: &[bool]) -> Option<usize>;
}

/// The first candidate whose deciding constraints all held.
pub struct FirstThatHolds;

impl Rule for FirstThatHolds {
    fn decided(held: &[bool]) -> Option<usize> {
        held.iter().position(|held| *held)
    }
}

/// Reads the problem at "problem" and the int at "deciding": absent or a
/// failure of either is its answer. Then reads every constraint of every
/// candidate through that candidate's view, walked as `W` walks them, and
/// decides by `R` from the constraints whose index has its bit set in
/// "deciding". Its value is its decision and its log; it is not hashed by
/// value.
pub struct ReadingSolve<R, W>(PhantomData<fn() -> (R, W)>);

impl<R: Rule, W: WalkOfReads> Kind for ReadingSolve<R, W> {
    type Out = Decided;
    const ID: KindId = toy::Solve::ID;
    const VERSION: u32 = toy::Solve::VERSION;

    async fn run(cx: &Cx) -> Produced<Decided> {
        let problem = match cx.read::<Problem>(&Ref::binding("problem")).await {
            Outcome::Value(problem) => problem,
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        let deciding = match cx.read::<i64>(&Ref::binding("deciding")).await {
            Outcome::Value(deciding) => *deciding,
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        let log = W::logged(cx, &problem).await;
        let held: Vec<bool> = log.0.iter().map(|row| held(row, deciding)).collect();
        let decision = match R::decided(&held) {
            Some(candidate) => Decision::At {
                candidate,
                parts: problem.candidates[candidate].clone(),
            },
            None => Decision::NoCandidateHolds,
        };
        Produced::Deterministic(Outcome::of(Decided { decision, log }))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Whether every read of `row` whose index has its bit set in `deciding`
/// holds.
fn held(row: &[Saw], deciding: i64) -> bool {
    let decides = |read: usize| {
        let bit = u32::try_from(read)
            .ok()
            .and_then(|read| deciding.checked_shr(read));
        bit.is_some_and(|bits| bits & 1 == 1)
    };
    let reads = row.iter().enumerate();
    reads
        .filter(|(read, _)| decides(*read))
        .all(|(_, saw)| holds(&saw.sight))
}

/// Reads the reading solve's value at "solve": absent is its answer, and a
/// failure, or a decision that no candidate holds, makes it blocked by the
/// solve. Then reads the i64 at "part" and answers that part of the
/// decision as `T`, as `toy::Solved<T>` answers its part of a solution:
/// past the end it is absent, and a part of the other type is a wrong type
/// naming both. Hashed by value, as `toy::Solved<T>` is.
pub struct ReadingSolved<T>(PhantomData<fn() -> T>);

impl<T: SolvedPart> Kind for ReadingSolved<T> {
    type Out = T;
    const ID: KindId = T::SOLVED;
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<T> {
        let solve = Ref::binding("solve");
        let parts = match cx.read::<Decided>(&solve).await {
            Outcome::Value(decided) => match &decided.decision {
                Decision::At { parts, .. } => parts.clone(),
                Decision::NoCandidateHolds => return blocked_by(solve),
            },
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(_) => return blocked_by(solve),
        };
        let index = match cx.read::<i64>(&Ref::binding("part")).await {
            Outcome::Value(index) => *index,
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        Produced::Deterministic(toy::part_as(&parts, index))
    }

    fn content(out: &T) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

fn blocked_by<T>(solve: Ref) -> Produced<T> {
    Produced::Deterministic(Outcome::Failure(Failure::BlockedBy { at: solve }))
}

/// The probe, but for the walk of its reads, which is `W`'s: reads the
/// problem at "problem", whose absent or failure is its answer, and logs
/// every read of every candidate as `W` walks them.
pub struct ProbeWalking<W>(PhantomData<fn() -> W>);

impl<W: WalkOfReads> Kind for ProbeWalking<W> {
    type Out = Log;
    const ID: KindId = Probe::ID;
    const VERSION: u32 = Probe::VERSION;

    async fn run(cx: &Cx) -> Produced<Log> {
        match cx.read::<Problem>(&Ref::binding("problem")).await {
            Outcome::Value(problem) => {
                Produced::Deterministic(Outcome::of(W::logged(cx, &problem).await))
            }
            Outcome::Absent => Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(failure) => Produced::Deterministic(Outcome::Failure(failure)),
        }
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The id of the opener that supposes any outcome at its one unknown.
pub const SUPPOSING_ANY: KindId = KindId("trial_truth.supposing_any");

/// The code of the failure that opener supposes, which says its unknown is
/// unassigned.
pub const UNASSIGNED: &str = "unassigned";

/// What the opener that supposes any outcome supposes at its unknown in
/// one trial.
#[derive(Debug, Clone, PartialEq)]
pub enum Supposed {
    Absent,
    /// The failure `UNASSIGNED` of its kind.
    Unassigned,
    Int(i64),
}

impl Supposed {
    pub fn failure() -> Failure {
        Failure::OfKind {
            kind: SUPPOSING_ANY,
            code: UNASSIGNED,
        }
    }

    /// The outcome a view supposes for it.
    pub fn outcome(&self) -> Outcome<Input> {
        match self {
            Supposed::Absent => Outcome::Absent,
            Supposed::Unassigned => Outcome::Failure(Supposed::failure()),
            Supposed::Int(value) => Outcome::of(toy::input_of(*value)),
        }
    }

    pub fn in_words(&self) -> String {
        match self {
            Supposed::Absent => "absent".to_owned(),
            Supposed::Unassigned => format!("the failure {:?}", Supposed::failure()),
            Supposed::Int(value) => value.to_string(),
        }
    }
}

/// What the opener that supposes any outcome reads before its first view:
/// what it supposes in each trial, in order, and how many constraints it
/// reads in each.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub trials: Vec<Supposed>,
    pub constraints: u64,
}

impl Contented for Plan {
    fn content(&self) -> Hash128 {
        let mut bytes = self.constraints.to_le_bytes().to_vec();
        for supposed in &self.trials {
            match supposed {
                Supposed::Absent => bytes.push(b'a'),
                Supposed::Unassigned => bytes.push(b'u'),
                Supposed::Int(value) => bytes.extend([&b"i"[..], &value.to_le_bytes()].concat()),
            }
        }
        Hash128::of_bytes(&bytes)
    }
}

/// What the opener that supposes any outcome makes of what its plan
/// supposes.
pub trait Supposing: 'static {
    fn outcome(supposed: &Supposed) -> Outcome<Input>;
}

/// What the plan supposes, as it is.
pub struct AsPlanned;

impl Supposing for AsPlanned {
    fn outcome(supposed: &Supposed) -> Outcome<Input> {
        supposed.outcome()
    }
}

/// Reads its plan at "plan": absent or a failure is its answer. Then, for
/// each trial of the plan in order, opens a view supposing its unknown "u0"
/// to hold what `S` makes of what the plan supposes there, reads every
/// constraint "c0", "c1", … through it as the probe does, and closes it
/// before the next opens. Its value is its log of those reads.
pub struct SupposingAny<S>(PhantomData<fn() -> S>);

impl<S: Supposing> Kind for SupposingAny<S> {
    type Out = Log;
    const ID: KindId = SUPPOSING_ANY;
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Log> {
        let plan = match cx.read::<Plan>(&Ref::binding("plan")).await {
            Outcome::Value(plan) => plan,
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        let mut log = Vec::new();
        for supposed in &plan.trials {
            let unknown = (Ref::binding("u0"), S::outcome(supposed));
            let view = cx.suppose(Substitution::of([unknown]));
            let Log(rows) = read_through_each(&[view], plan.constraints).await;
            log.extend(rows);
        }
        Produced::Deterministic(Outcome::of(Log(log)))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

impl<S: Supposing> SupposingAny<S> {
    /// A core under test with every toy kind, the probe and this kind: in
    /// the debug mode, on an ungated toy kernel and an empty store.
    pub fn core() -> Core {
        let builder = toy::with_every_kind()
            .kind::<Probe>()
            .and_then(|builder| builder.kind::<Self>());
        let builder = builder.expect("the kinds' ids are distinct");
        let builder = builder.debug_mode().on_store(Store::default());
        toy::ungated(builder, &toy::Watch::default())
    }
}

/// How the reading solve and its two parts are registered in a core of a
/// solve family: each honest, or a wrong kind in one's place.
#[derive(Clone, Copy)]
pub struct ReadingKinds {
    pub solve: Register,
    pub int_part: Register,
    pub flag_part: Register,
}

impl ReadingKinds {
    /// Every kind honest, the solve walking its reads as `views` says.
    pub fn honest(views: Views) -> ReadingKinds {
        let solve: Register = match views {
            Views::OneAtATime => Builder::kind::<ReadingSolve<FirstThatHolds, OneViewAtATime>>,
            Views::HeldTogether => Builder::kind::<ReadingSolve<FirstThatHolds, ViewsHeldTogether>>,
        };
        ReadingKinds {
            solve,
            int_part: Builder::kind::<ReadingSolved<i64>>,
            flag_part: Builder::kind::<ReadingSolved<bool>>,
        }
    }

    /// Every toy kind but the toy solve and its parts, these kinds in
    /// their places, and the probe.
    fn builder(self) -> Builder {
        let replaced = [toy::Solve::ID, i64::SOLVED, bool::SOLVED];
        let toys = toy::TOY_KINDS
            .iter()
            .filter(|(id, _)| !replaced.contains(id));
        let toys = toys.map(|(_, register)| *register);
        let probe: Register = Builder::kind::<Probe>;
        let ours = [self.solve, self.int_part, self.flag_part, probe];
        let registered = toys
            .chain(ours)
            .try_fold(Builder::new(), |builder, register| register(builder));
        registered.expect("the kinds' ids are distinct")
    }

    /// A core under test with these kinds: in the debug mode, on an
    /// ungated toy kernel and an empty store.
    pub fn core(self) -> Core {
        let builder = self.builder().debug_mode().on_store(Store::default());
        toy::ungated(builder, &toy::Watch::default())
    }
}

/// The oracle core of a family under the reading solve: its kinds, the
/// probe and the constant kinds, on an ungated toy kernel and an empty
/// store.
fn reading_oracle_core() -> Core {
    let builder = with_constants(ReadingKinds::honest(Views::OneAtATime).builder());
    toy::ungated(builder, &toy::Watch::default())
}

/// What an opener told the host: its log of every read of every trial,
/// where it keeps one, and its decision, where it decides.
pub struct Opened {
    pub log: Option<Log>,
    pub decision: Option<Decision>,
}

/// The kind registered as the opener in the core under test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Opener {
    /// The probe (`crate::probe`): every read of every trial, logged.
    Probe,
    /// The reading solve: every read of every trial, logged, and decided
    /// by the deciding reads.
    ReadingSolve,
    /// The toy solve (`toy::Solve`), whose constraints are the deciding
    /// reads and nothing else; no log.
    ToySolve,
}

/// A core of every honest toy kind with `P` in the probe's place, in the
/// debug mode, on an ungated toy kernel and an empty store: as
/// `sequences::session::core_with_probe` builds it but for its re-runs of
/// determinism claims, which no check here reads.
pub fn probe_core<P: Kind<Out = Log>>() -> Core {
    toy::ungated(
        toy::with_every_kind()
            .kind::<P>()
            .expect("the probe's id is not a toy kind's")
            .debug_mode()
            .on_store(Store::default()),
        &toy::Watch::default(),
    )
}

impl Opener {
    /// The core under test: every honest kind, the opener walking its
    /// reads as `views` says, in the debug mode, on an ungated toy kernel
    /// and an empty store.
    ///
    /// # Panics
    ///
    /// For the toy solve with views held together: its kind holds one view
    /// at a time.
    pub fn core(self, views: Views) -> Core {
        match (self, views) {
            (Opener::Probe | Opener::ToySolve, Views::OneAtATime) => probe_core::<Probe>(),
            (Opener::Probe, Views::HeldTogether) => probe_core::<ProbeWalking<ViewsHeldTogether>>(),
            (Opener::ReadingSolve, views) => ReadingKinds::honest(views).core(),
            (Opener::ToySolve, Views::HeldTogether) => {
                panic!("the toy solve holds one view at a time")
            }
        }
    }

    /// Whether its kind can hold its views together: the toy solve holds
    /// one at a time.
    pub fn holds_views_together(self) -> bool {
        match self {
            Opener::Probe | Opener::ReadingSolve => true,
            Opener::ToySolve => false,
        }
    }

    /// The id the opener's kind is registered under, whose body runs the
    /// routes count.
    pub fn kind(self) -> KindId {
        match self {
            Opener::Probe => Probe::ID,
            Opener::ReadingSolve | Opener::ToySolve => toy::Solve::ID,
        }
    }

    /// The builder of the oracle core: a fresh core on an empty store, with
    /// the same kinds under the toy ids as the core under test.
    pub fn oracle_core(self) -> fn() -> Core {
        match self {
            Opener::Probe | Opener::ToySolve => fresh_core,
            Opener::ReadingSolve => reading_oracle_core,
        }
    }

    pub fn in_words(self) -> &'static str {
        match self {
            Opener::Probe => "the probe",
            Opener::ReadingSolve => {
                "the reading solve, which reads every constraint of every candidate and \
                 decides by its deciding constraints"
            }
            Opener::ToySolve => "the toy solve, whose constraints are what decides",
        }
    }

    /// How the reference declares the opener to interpret the trials: the
    /// reading solve as a probe over the same bindings, whose trials read
    /// every constraint, as the reading solve does.
    pub fn declared_for_the_reference(self) -> OpenerDeclared {
        match self {
            Opener::ReadingSolve => OpenerDeclared::AsAProbe,
            Opener::Probe | Opener::ToySolve => OpenerDeclared::AsItsKind,
        }
    }

    /// The reads the opener's constraints name, in the family's order: the
    /// family's `reads`, or for the toy solve the `deciding` ones.
    pub fn reads<'a>(self, reads: &'a [ModelPath], deciding: &'a [ModelPath]) -> &'a [ModelPath] {
        match self {
            Opener::Probe | Opener::ReadingSolve => reads,
            Opener::ToySolve => deciding,
        }
    }

    /// What the answers on the snapshot itself depend on, beside the
    /// filling, where the opener supposes `unknowns` to be `candidates`
    /// and `deciding` decides: a solve's parts take its decision.
    pub fn surrounding(
        self,
        unknowns: Vec<ModelPath>,
        candidates: &[Candidate],
        deciding: &[ModelPath],
    ) -> Surrounding {
        match self {
            Opener::Probe => Surrounding::TheFilling,
            Opener::ReadingSolve | Opener::ToySolve => Surrounding::TheDecision {
                unknowns,
                candidates: candidates.to_vec(),
                deciding: deciding.to_vec(),
            },
        }
    }

    /// What the opener `told` over `candidates`, or, where it is not of the
    /// opener's shape, its sight.
    pub fn told(self, told: &Outcome<Erased>, candidates: &[Candidate]) -> Result<Opened, Sight> {
        let not_its_answer = || sight(Answer::Final(told.clone()));
        match self {
            Opener::Probe => match told.clone().downcast::<Log>() {
                Outcome::Value(log) => Ok(Opened {
                    log: Some(Log::clone(&log)),
                    decision: None,
                }),
                _ => Err(not_its_answer()),
            },
            Opener::ReadingSolve => match told.clone().downcast::<Decided>() {
                Outcome::Value(decided) => Ok(Opened {
                    log: Some(decided.log.clone()),
                    decision: Some(decided.decision.clone()),
                }),
                _ => Err(not_its_answer()),
            },
            Opener::ToySolve => {
                let decision = toy_decision(told, candidates).ok_or_else(not_its_answer)?;
                Ok(Opened {
                    log: None,
                    decision: Some(decision),
                })
            }
        }
    }
}

/// The toy solve's answer `told` over `candidates` as a decision: a
/// solution is the first candidate of its parts.
fn toy_decision(told: &Outcome<Erased>, candidates: &[Candidate]) -> Option<Decision> {
    match told.clone().downcast::<toy::Solution>() {
        Outcome::Value(solution) => {
            let parts = || solution.0.iter().copied();
            let of_parts =
                |candidate: &Candidate| candidate.iter().map(|part| part.to_core()).eq(parts());
            let candidate = candidates.iter().position(of_parts)?;
            Some(Decision::At {
                candidate,
                parts: solution.0.clone(),
            })
        }
        Outcome::Failure(Failure::OfKind { kind, code })
            if kind == toy::Solve::ID && code == toy::NO_CANDIDATE_HOLDS =>
        {
            Some(Decision::NoCandidateHolds)
        }
        _ => None,
    }
}
